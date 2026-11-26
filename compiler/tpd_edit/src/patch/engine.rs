use tpd_span::Name;
use tpd_syntax::{AstNode, Block, SourceFile, Statement, SyntaxKind, parse_pdx};

use crate::error::EditError;

use super::spec::{Patch, PatchOp};

pub(super) fn apply_one(source: &SourceFile, patch: &Patch) -> Result<(String, bool), EditError> {
    let target = resolve_target(source, &patch.path, patch.id.as_deref())?;
    let value_text = patch.value.clone().unwrap_or_default();
    match patch.op {
        PatchOp::Remove => {
            let (start, end) = content_range(&target);
            let text = splice(source, &[(start, end, String::new())]);
            Ok((text, !value_text.is_empty() || start != end))
        }
        PatchOp::Replace => {
            let replacement = render_replacement(&target, &value_text)?;
            let (start, end) = content_range(&target);
            let text = splice(source, &[(start, end, replacement)]);
            Ok((text, true))
        }
        PatchOp::Merge | PatchOp::Extend => {
            let Some(target_block) = target.block() else {
                return Err(EditError::NotABlock {
                    path: patch.path.join("/"),
                });
            };
            let patch_statements = parse_patch_block(&value_text)?;
            let existing: Vec<String> = target_block
                .statements()
                .filter_map(|statement| statement.key_token())
                .map(|token| token.text().to_owned())
                .collect();
            let mut insert = String::new();
            let mut changed = false;
            for statement in &patch_statements {
                let key = statement
                    .key_token()
                    .map_or_else(String::new, |token| token.text().to_owned());
                if patch.op == PatchOp::Merge && existing.iter().any(|existing| existing == &key) {
                    continue;
                }
                let indent = statement_depth(&target).saturating_add(1);
                rendered_statement(statement, indent, &mut insert);
                changed = true;
            }
            if !changed {
                return Ok((source.syntax().text().to_string(), false));
            }
            let insert_at = insertion_point(&target_block);
            let text = splice(source, &[(insert_at, insert_at, insert)]);
            Ok((text, true))
        }
    }
}

fn resolve_target(
    source: &SourceFile,
    path: &[String],
    id: Option<&str>,
) -> Result<Statement, EditError> {
    let mut candidates: Vec<Statement> = source.statements().collect();
    let mut first_segment = true;
    for segment in path {
        if first_segment {
            candidates.retain(|candidate| {
                candidate
                    .key_token()
                    .is_some_and(|token| token.text() == segment.as_str())
            });
            first_segment = false;
        } else {
            let mut next = Vec::new();
            for candidate in &candidates {
                if let Some(block) = candidate.block() {
                    for child in block.statements() {
                        if child
                            .key_token()
                            .is_some_and(|token| token.text() == segment.as_str())
                        {
                            next.push(child);
                        }
                    }
                }
            }
            candidates = next;
        }
        if candidates.is_empty() {
            return Err(EditError::PathNotFound {
                path: path.join("/"),
            });
        }
    }
    if candidates.is_empty() {
        return Err(EditError::PathNotFound {
            path: path.join("/"),
        });
    }
    if candidates.len() > 1 {
        if let Some(id) = id {
            candidates.retain(|candidate| {
                candidate
                    .block()
                    .and_then(|block| field_atom(&block, "id"))
                    .is_some_and(|value| value.as_str() == id)
            });
        }
        if candidates.len() != 1 {
            return Err(EditError::AmbiguousPath {
                path: path.join("/"),
                candidates: candidates.len(),
            });
        }
    }
    candidates.pop().ok_or_else(|| EditError::PathNotFound {
        path: path.join("/"),
    })
}

fn field_atom(block: &Block, key: &str) -> Option<Name> {
    block
        .statements()
        .find(|statement| {
            statement
                .key_token()
                .is_some_and(|token| token.text() == key)
        })
        .and_then(|statement| statement.value())
        .map(|value| tpd_hir_clean(&value.text()))
        .filter(|value| !value.is_empty())
}

fn tpd_hir_clean(raw: &str) -> Name {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    Name::new(unquoted.trim())
}

fn parse_patch_block(value_text: &str) -> Result<Vec<Statement>, EditError> {
    let document = if value_text.trim_start().starts_with('{') {
        format!("patch_root = {value_text}")
    } else {
        format!("patch_root = {{ {value_text} }}")
    };
    let parse = parse_pdx(document.as_bytes());
    if !parse.errors().is_empty() {
        return Err(EditError::InvalidValue {
            value: value_text.trim().to_owned(),
        });
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Err(EditError::InvalidValue {
            value: value_text.trim().to_owned(),
        });
    };
    let Some(root) = source.statements().next() else {
        return Err(EditError::InvalidValue {
            value: value_text.trim().to_owned(),
        });
    };
    let Some(block) = root.block() else {
        return Err(EditError::InvalidValue {
            value: value_text.trim().to_owned(),
        });
    };
    Ok(block.statements().collect())
}

fn render_replacement(target: &Statement, value_text: &str) -> Result<String, EditError> {
    let key = target
        .key_token()
        .map_or_else(String::new, |token| token.text().to_owned());
    let operator = target
        .operator_token()
        .map_or_else(|| "=".to_owned(), |token| token.text().to_owned());
    let trimmed = value_text.trim();
    if trimmed.starts_with('{') {
        let statements = parse_patch_block(value_text)?;
        let indent = "\t".repeat(statement_depth(target));
        let mut out = format!("{key} {operator} {{\n");
        let child_indent = "\t".repeat(statement_depth(target).saturating_add(1));
        for statement in &statements {
            out.push_str(&child_indent);
            let mut rendered = String::new();
            render_statement_body(statement, &mut rendered);
            out.push_str(rendered.trim_end());
            out.push('\n');
        }
        out.push_str(&indent);
        out.push('}');
        Ok(out)
    } else {
        Ok(format!("{key} {operator} {trimmed}"))
    }
}

fn rendered_statement(statement: &Statement, indent: usize, out: &mut String) {
    out.push('\n');
    out.push_str(&"\t".repeat(indent));
    render_statement_body_at(statement, indent, out);
}

fn render_statement_body(statement: &Statement, out: &mut String) {
    render_statement_body_at(statement, 0, out);
}

fn render_statement_body_at(statement: &Statement, indent: usize, out: &mut String) {
    let key = statement
        .key_token()
        .map_or_else(String::new, |token| token.text().to_owned());
    let operator = statement
        .operator_token()
        .map_or_else(|| "=".to_owned(), |token| token.text().to_owned());
    out.push_str(&format!("{key} {operator}"));
    if let Some(block) = statement.block() {
        out.push_str(" {\n");
        for child in block.statements() {
            out.push_str(&"\t".repeat(indent.saturating_add(1)));
            render_statement_body_at(&child, indent.saturating_add(1), out);
        }
        out.push_str(&"\t".repeat(indent));
        out.push_str("}\n");
    } else if let Some(value) = statement.value() {
        out.push(' ');
        out.push_str(value.text().trim());
        out.push('\n');
    }
}

fn statement_depth(statement: &Statement) -> usize {
    statement
        .syntax()
        .ancestors()
        .filter(|node| node.kind() == SyntaxKind::Block)
        .count()
}

fn insertion_point(block: &Block) -> usize {
    let mut last_whitespace =
        (u32::from(block.syntax().text_range().start()) as usize).saturating_add(1);
    for element in block.syntax().children_with_tokens() {
        let Some(token) = element.into_token() else {
            continue;
        };
        if token.kind() == SyntaxKind::RBrace {
            break;
        }
        if token.kind() == SyntaxKind::Whitespace {
            last_whitespace = u32::from(token.text_range().start()) as usize;
        }
    }
    last_whitespace
}

fn content_range(statement: &Statement) -> (usize, usize) {
    let start = statement.key_token().map_or_else(
        || u32::from(statement.syntax().text_range().start()) as usize,
        |token| u32::from(token.text_range().start()) as usize,
    );
    let end = statement.block().map_or_else(
        || {
            statement.value().map_or_else(
                || u32::from(statement.syntax().text_range().end()) as usize,
                |value| u32::from(value.syntax().text_range().end()) as usize,
            )
        },
        |block| u32::from(block.syntax().text_range().end()) as usize,
    );
    (start, end)
}

fn splice(source: &SourceFile, edits: &[(usize, usize, String)]) -> String {
    let mut text = source.syntax().text().to_string();
    let mut edits: Vec<&(usize, usize, String)> = edits.iter().collect();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
    for (start, end, replacement) in edits {
        let start = (*start).min(text.len());
        let end = (*end).min(text.len());
        if start <= end {
            text.replace_range(start..end, replacement);
        }
    }
    text
}

/// Simple glob matcher supporting `*`, `**` and `?` over `/`-separated paths.
#[must_use]
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let path: Vec<char> = path.chars().collect();
    glob_match_inner(&pattern, &path)
}

fn glob_match_inner(pattern: &[char], path: &[char]) -> bool {
    if pattern.is_empty() {
        return path.is_empty();
    }
    match pattern[0] {
        '*' => {
            if pattern.get(1) == Some(&'*') {
                let rest = &pattern[2..];
                (0..=path.len()).any(|skip| glob_match_inner(rest, &path[skip..]))
            } else {
                let rest = &pattern[1..];
                (0..=path.len()).any(|skip| {
                    !path[..skip].contains(&'/') && glob_match_inner(rest, &path[skip..])
                })
            }
        }
        '?' => !path.is_empty() && path[0] != '/' && glob_match_inner(&pattern[1..], &path[1..]),
        literal => {
            !path.is_empty() && path[0] == literal && glob_match_inner(&pattern[1..], &path[1..])
        }
    }
}
