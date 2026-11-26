//! Localisation language coverage checks.

use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

/// Reports non-English languages that are missing keys present in English.
#[derive(Debug, Clone, Copy)]
pub(super) struct LocalisationCoverage;

impl Check for LocalisationCoverage {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let Some(english) = context.index.symbols_of("localisation") else {
            return;
        };
        let mut languages: Vec<(&Name, &std::collections::BTreeSet<Name>)> = context
            .index
            .localisation_languages
            .iter()
            .filter(|(language, _)| !language.as_str().eq_ignore_ascii_case("english"))
            .collect();
        languages.sort_by(|left, right| left.0.as_str().cmp(right.0.as_str()));
        for (language, keys) in languages {
            let missing: Vec<&Name> = english.keys().filter(|key| !keys.contains(*key)).collect();
            if missing.is_empty() {
                continue;
            }
            let Some(location) = context.index.localisation_files.get(language) else {
                continue;
            };
            let example = missing
                .first()
                .map_or_else(String::new, |key| format!(" (e.g. `{key}`)"));
            diagnostics.push(Diagnostic::warning(
                Code::LocalisationCoverage,
                format!(
                    "language `{language}` is missing {} English localisation key(s){example}",
                    missing.len()
                ),
                location.site,
            ));
        }
    }
}
