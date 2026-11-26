//! In-file suppression comments.
//!
//! A file may suppress diagnostic codes with comments:
//!
//! - `# typepdx: allow(CODE, ...)` — the whole file;
//! - `# typepdx: allow-next(CODE, ...)` — the next non-blank, non-comment line;
//! - `# typepdx: ignore(CODE, ...)` / `# typepdx: allow-line(CODE, ...)` — the same line.
//!
//! The directive prefix can also be `// typepdx:` for `.tpd`-style sources. Diagnostic
//! offsets are normalized past leading trivia so that a statement preceded by comments or
//! whitespace still matches its line.

use std::collections::{HashMap, HashSet};

use tpd_project::Project;
use tpd_span::{FileId, LineIndex};

use crate::{Code, Diagnostic};

/// Which codes are suppressed in one file.
#[derive(Debug, Clone)]
struct FileSuppressions {
    file_allow: HashSet<Code>,
    next_line: HashMap<usize, HashSet<Code>>,
    inline: HashMap<usize, HashSet<Code>>,
    line_index: LineIndex,
    source: Vec<u8>,
}

impl Default for FileSuppressions {
    fn default() -> Self {
        Self {
            file_allow: HashSet::new(),
            next_line: HashMap::new(),
            inline: HashMap::new(),
            line_index: LineIndex::new(""),
            source: Vec::new(),
        }
    }
}

/// Removes suppressed diagnostics.
pub(crate) fn apply(project: &Project, diagnostics: &mut Vec<Diagnostic>) {
    let mut cache: HashMap<FileId, FileSuppressions> = HashMap::new();

    diagnostics.retain(|diagnostic| {
        let (Some(file), Some(code)) = (diagnostic.file(), diagnostic.code) else {
            return true;
        };
        let suppressions = cache.entry(file).or_insert_with(|| {
            project
                .files()
                .get(file)
                .and_then(|entry| std::fs::read(&entry.path).ok())
                .map_or_else(FileSuppressions::default, |bytes| {
                    parse(&String::from_utf8_lossy(&bytes))
                })
        });
        if suppressions.file_allow.contains(&code) {
            return false;
        }
        let start = usize::try_from(diagnostic.span().start()).unwrap_or(usize::MAX);
        let offset = skip_leading_trivia(&suppressions.source, start);
        let line = suppressions.line_index.line_column(offset).line as usize;
        let line = line.saturating_sub(1);
        if suppressions
            .inline
            .get(&line)
            .is_some_and(|codes| codes.contains(&code))
        {
            return false;
        }
        !suppressions
            .next_line
            .get(&line)
            .is_some_and(|codes| codes.contains(&code))
    });
}

fn parse(text: &str) -> FileSuppressions {
    let lines: Vec<&str> = text.lines().collect();
    let mut suppressions = FileSuppressions {
        line_index: LineIndex::new(text),
        source: text.as_bytes().to_vec(),
        ..FileSuppressions::default()
    };
    for (index, line) in lines.iter().enumerate() {
        let Some(marker) = line.find("# typepdx:").or_else(|| line.find("// typepdx:")) else {
            continue;
        };
        let marker_len = if line[marker..].starts_with('#') {
            "# typepdx:".len()
        } else {
            "// typepdx:".len()
        };
        let directive = line[marker + marker_len..].trim();
        if let Some(rest) = directive.strip_prefix("allow(") {
            suppressions.file_allow.extend(parse_codes(rest));
        } else if let Some(rest) = directive.strip_prefix("allow-next(") {
            let mut target = index.saturating_add(1);
            while target < lines.len() {
                let trimmed = lines[target].trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with("//") {
                    break;
                }
                target = target.saturating_add(1);
            }
            suppressions
                .next_line
                .entry(target)
                .or_default()
                .extend(parse_codes(rest));
        } else if let Some(rest) = directive
            .strip_prefix("ignore(")
            .or_else(|| directive.strip_prefix("allow-line("))
        {
            suppressions
                .inline
                .entry(index)
                .or_default()
                .extend(parse_codes(rest));
        }
    }
    suppressions
}

fn parse_codes(rest: &str) -> HashSet<Code> {
    rest.split(')')
        .next()
        .unwrap_or("")
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .filter_map(Code::from_label)
        .collect()
}

fn skip_leading_trivia(source: &[u8], start: usize) -> u32 {
    let mut index = start.min(source.len());
    loop {
        while index < source.len() && source[index].is_ascii_whitespace() {
            index = index.saturating_add(1);
        }
        if index + 1 < source.len() && source[index] == b'/' && source[index + 1] == b'/' {
            while index < source.len() && source[index] != b'\n' {
                index = index.saturating_add(1);
            }
            continue;
        }
        if index < source.len() && source[index] == b'#' {
            while index < source.len() && source[index] != b'\n' {
                index = index.saturating_add(1);
            }
            continue;
        }
        return u32::try_from(index).unwrap_or(u32::MAX);
    }
}
