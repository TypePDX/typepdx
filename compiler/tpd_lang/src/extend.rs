//! `extend` patches over existing project content.
//!
//! Extend operations edit fields inside an already-loaded definition. The target file is
//! read from the overlay-resolved project, patched in memory and emitted at the same
//! relative path so the mod overlay replaces the original.

use std::collections::BTreeMap;

use tpd_index::ContentDb;
use tpd_project::Project;
use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, Block, SourceFile, Statement, parse_pdx};

use crate::ast::{Extend, ExtendOp};
use crate::body::{self, Body, BodyItem};
use crate::compile::{CompileError, GeneratedFile, Resolver, copy_reference};
use tpd_diag::{Code, Diagnostic};

/// Applies every `extend` declaration and returns overlay files at their original paths.
pub(crate) fn apply_extends(
    project: &Project,
    schema: &tpd_config::Schema,
    index: &ContentDb,
    extends: &[Extend],
    resolver: &Resolver<'_>,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<GeneratedFile>, CompileError> {
    let mut outputs: BTreeMap<Name, String> = BTreeMap::new();
    for extend in extends {
        let Some((relative, target_start)) = resolve_target_file(project, schema, index, extend)
        else {
            diagnostics.push(Diagnostic::uncoded_error_at(
                format!(
                    "cannot extend `{}` `{}`: target is not defined in the project",
                    extend.kind, extend.target
                ),
                path,
                extend.span,
            ));
            continue;
        };
        let working = match outputs.get(&relative) {
            Some(text) => text.clone(),
            None => read_project_file(project, &relative)?,
        };
        let mut working = working;
        for operation in &extend.ops {
            let fields = match operation {
                ExtendOp::Merge(body) | ExtendOp::Replace(body) => {
                    if body.block().is_none() {
                        // Resolve first so reference diagnostics keep their source order.
                        let _ = resolver.resolve_body(body, path, extend.span, diagnostics);
                        diagnostics.push(Diagnostic::uncoded_error_at(
                            format!(
                                "extend of `{}` `{}`: operation body is not valid PDX ({})",
                                extend.kind,
                                extend.target,
                                body.text()
                            ),
                            path,
                            extend.span,
                        ));
                        continue;
                    }
                    let mut fields = Vec::new();
                    let mut stack = Vec::new();
                    resolved_fields(
                        body,
                        resolver,
                        path,
                        extend.span,
                        diagnostics,
                        &mut stack,
                        &mut fields,
                    );
                    Some(fields)
                }
                ExtendOp::Remove(_) => None,
            };
            match edit_definition(&working, extend, operation, fields, target_start) {
                Ok(updated) => working = updated,
                Err(message) => {
                    diagnostics.push(Diagnostic::uncoded_error_at(message, path, extend.span))
                }
            }
        }
        let parse = parse_pdx(working.as_bytes());
        if !parse.errors().is_empty() {
            diagnostics.push(Diagnostic::uncoded_error_at(
                format!(
                    "extend of `{}` `{}` produced invalid PDX in `{relative}`",
                    extend.kind, extend.target
                ),
                path,
                extend.span,
            ));
            continue;
        }
        outputs.insert(relative, working);
    }
    Ok(outputs
        .into_iter()
        .map(|(relative, contents)| {
            GeneratedFile::new("extend", relative.as_str().to_owned(), contents)
        })
        .collect())
}

/// Extracts the field statements of one `extend` operation body, resolving references and
/// expanding bare `@copy(...)` snippets without parsing the body again.
fn resolved_fields(
    body: &Body,
    resolver: &Resolver<'_>,
    path: &Name,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
    stack: &mut Vec<Name>,
    fields: &mut Vec<(Name, String)>,
) {
    for item in body.items() {
        match item {
            BodyItem::Statement {
                key, start, end, ..
            } => {
                let raw = &body.text()[*start..*end];
                let resolved = resolver.resolve_fragment(raw, path, span, diagnostics);
                fields.push((Name::new(key.as_str()), resolved.trim().to_owned()));
            }
            BodyItem::Fragment { start, end } => {
                let raw = &body.text()[*start..*end];
                if let Some(target) = copy_reference(raw) {
                    if stack.contains(&target) {
                        diagnostics.push(Diagnostic::error_at(
                            Code::UnknownCopy,
                            format!("copy cycle involving `{target}`"),
                            path,
                            span,
                        ));
                        continue;
                    }
                    if let Some(copy_body) = resolver.copy_body(&target) {
                        stack.push(target);
                        resolved_fields(
                            copy_body,
                            resolver,
                            path,
                            span,
                            diagnostics,
                            stack,
                            fields,
                        );
                        stack.pop();
                        continue;
                    }
                }
                let _ = resolver.resolve_fragment(raw, path, span, diagnostics);
            }
        }
    }
}

fn read_project_file(project: &Project, relative: &Name) -> Result<String, CompileError> {
    let Some(file) = project
        .overlay
        .effective_files()
        .iter()
        .find(|file| file.relative == *relative)
    else {
        return Ok(String::new());
    };
    let bytes = std::fs::read(&file.path).map_err(|source| CompileError::Io {
        path: file.path.clone(),
        source,
    })?;
    Ok(tpd_span::SourceText::decode(&bytes).text().to_owned())
}

fn resolve_target_file(
    project: &Project,
    schema: &tpd_config::Schema,
    index: &ContentDb,
    extend: &Extend,
) -> Option<(Name, u32)> {
    let index_type = match extend.kind.as_str() {
        "focus" => "focus",
        "focus_tree" => "focus_tree",
        "idea" => "idea",
        "country_event" | "news_event" => "event",
        "character" => "character",
        "technology" => "technology",
        "decision" => "decision",
        other => schema
            .types
            .keys()
            .find(|type_name| {
                type_name.as_str() == other
                    || other.contains(type_name.as_str())
                    || type_name.as_str().contains(other)
            })
            .map_or(other, |type_name| type_name.as_str()),
    };
    let locations = index.symbols_of(index_type)?.get(extend.target.as_str())?;
    locations.first().and_then(|location| {
        project
            .files()
            .get(location.site.file)
            .map(|file| (file.relative.clone(), location.site.span.start()))
    })
}

fn edit_definition(
    text: &str,
    extend: &Extend,
    operation: &ExtendOp,
    fields: Option<Vec<(Name, String)>>,
    target_start: u32,
) -> Result<String, String> {
    let parse = parse_pdx(text.as_bytes());
    if !parse.errors().is_empty() {
        return Err(format!(
            "extend target `{}` is not valid PDX",
            extend.target
        ));
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Err(format!(
            "extend target `{}` is not valid PDX",
            extend.target
        ));
    };
    let Some(target) = find_target(&source, extend, target_start) else {
        return Err(format!(
            "extend target `{}` `{}` not found in its file",
            extend.kind, extend.target
        ));
    };
    let Some(block) = target.block() else {
        return Err(format!("extend target `{}` has no block", extend.target));
    };
    let inner_close = block_inner_close(&block)?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    match operation {
        ExtendOp::Remove(keys) => {
            for key in keys {
                for statement in block.statements() {
                    let matches = statement
                        .key_token()
                        .is_some_and(|token| token.text() == key.as_str());
                    if matches {
                        let range = statement.syntax().text_range();
                        edits.push((
                            u32::from(range.start()) as usize,
                            u32::from(range.end()) as usize,
                            String::new(),
                        ));
                    }
                }
            }
        }
        ExtendOp::Merge(_) | ExtendOp::Replace(_) => {
            let Some(fields) = fields else {
                return Ok(text.to_owned());
            };
            let existing: Vec<(Name, usize, usize)> = block
                .statements()
                .filter_map(|statement| {
                    let key = statement.key_token()?;
                    let range = statement.syntax().text_range();
                    Some((
                        Name::new(key.text()),
                        u32::from(range.start()) as usize,
                        u32::from(range.end()) as usize,
                    ))
                })
                .collect();
            let mut appended: Vec<String> = Vec::new();
            for (key, raw) in fields {
                if let Some((_, start, end)) =
                    existing.iter().find(|(existing, _, _)| *existing == key)
                {
                    if matches!(operation, ExtendOp::Replace(_)) {
                        edits.push((*start, *end, raw));
                    }
                } else {
                    appended.push(raw);
                }
            }
            if !appended.is_empty() {
                edits.push((inner_close, inner_close, appended.join("\n")));
            }
        }
    }

    Ok(splice(text, edits))
}

fn find_target(source: &SourceFile, extend: &Extend, target_start: u32) -> Option<Statement> {
    fn walk(
        statements: impl Iterator<Item = Statement>,
        extend: &Extend,
        target_start: u32,
    ) -> Option<Statement> {
        let mut statements: Vec<Statement> = statements.collect();
        while let Some(statement) = statements.pop() {
            let start = u32::from(statement.syntax().text_range().start());
            if start == target_start || matches_target(&statement, extend) {
                return Some(statement);
            }
            if let Some(block) = statement.block()
                && let Some(found) = walk(block.statements(), extend, target_start)
            {
                return Some(found);
            }
        }
        None
    }
    walk(source.statements(), extend, target_start)
}

fn matches_target(statement: &Statement, extend: &Extend) -> bool {
    let Some(key) = statement.key_token() else {
        return false;
    };
    let key = key.text();
    let field = |name: &str| {
        statement
            .block()
            .and_then(|block| {
                block
                    .statements()
                    .find(|child| child.key_is(name))
                    .and_then(|child| child.value())
            })
            .map(body::atom_name)
    };
    match extend.kind.as_str() {
        "focus" => key == "focus" && field("id").as_ref() == Some(&extend.target),
        "focus_tree" => key == "focus_tree" && field("id").as_ref() == Some(&extend.target),
        "idea" => key == extend.target.as_str(),
        "country_event" | "news_event" => {
            key == extend.kind.as_str() && field("id").as_ref() == Some(&extend.target)
        }
        "character" | "technology" | "decision" => {
            key == extend.kind.as_str() && field("id").as_ref() == Some(&extend.target)
        }
        _ => false,
    }
}

fn block_inner_close(block: &Block) -> Result<usize, String> {
    let mut close = None;
    for element in block.syntax().children_with_tokens() {
        let Some(token) = element.into_token() else {
            continue;
        };
        if token.kind() == tpd_syntax::SyntaxKind::RBrace {
            close = Some(u32::from(token.text_range().start()) as usize);
        }
    }
    close.ok_or_else(|| "extend target block has no closing brace".to_owned())
}

fn splice(text: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    let mut updated = text.to_owned();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
    for (start, end, replacement) in edits {
        let start = start.min(updated.len());
        let end = end.min(updated.len());
        if start <= end {
            updated.replace_range(start..end, &replacement);
        }
    }
    format_if_valid(&updated)
}

fn format_if_valid(text: &str) -> String {
    let parse = parse_pdx(text.as_bytes());
    if !parse.errors().is_empty() {
        return text.to_owned();
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return text.to_owned();
    };
    tpd_syntax::format_source(&source)
}
