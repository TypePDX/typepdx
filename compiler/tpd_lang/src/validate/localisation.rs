use std::collections::BTreeMap;

use tpd_diag::{Code, Diagnostic};
use tpd_span::Name;

use crate::ast::LocDef;

/// Validates duplicate localisation keys per language.
pub(crate) fn validate_loc_duplicates(
    locs: &[LocDef],
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: BTreeMap<(Name, Name), tpd_span::Span> = BTreeMap::new();
    for loc in locs {
        for (key, _) in &loc.entries {
            let entry = (loc.language.clone(), key.clone());
            if let Some(first) = seen.get(&entry) {
                diagnostics.push(Diagnostic::error_at(
                    Code::DuplicateLocKey,
                    format!(
                        "loc `{}`: duplicate key `{key}` (first defined at byte {})",
                        loc.language,
                        first.start()
                    ),
                    path,
                    first_or(loc.span, *first),
                ));
            } else {
                seen.insert(entry, loc.span);
            }
        }
    }
}

fn first_or(fallback: tpd_span::Span, first: tpd_span::Span) -> tpd_span::Span {
    if first.is_empty() { fallback } else { first }
}
