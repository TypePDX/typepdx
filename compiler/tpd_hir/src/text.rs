//! Cleaning of atom values.

use tpd_span::Name;

/// Cleans an atom value: trims whitespace, drops PDX comments and removes one pair of
/// surrounding double quotes.
///
/// The syntax layer keeps raw values verbatim, including comments attached inside a value.
/// The HIR only needs the script value, so it normalizes atoms once here.
#[must_use]
pub fn clean_atom(raw: &str) -> Name {
    let trimmed = raw.trim();
    let candidate = if trimmed.starts_with('"') {
        trimmed
    } else if trimmed.contains('\n') || trimmed.starts_with('#') {
        first_content_line(trimmed)
    } else {
        trimmed.split('#').next().unwrap_or("").trim()
    };
    let unquoted = candidate
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(candidate);
    Name::new(unquoted.trim())
}

fn first_content_line(text: &str) -> &str {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let content = trimmed.split('#').next().unwrap_or("").trim();
        if !content.is_empty() {
            return content;
        }
    }
    ""
}
