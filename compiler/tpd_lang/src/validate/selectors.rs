use tpd_diag::Diagnostic;
use tpd_index::ContentDb;
use tpd_span::Name;

use crate::compile::{RuntimeSelector, Symbols};

/// Validates runtime variant guards against declared game rules.
pub(crate) fn validate_selectors(
    selectors: &[RuntimeSelector],
    symbols: &Symbols,
    index: &ContentDb,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for selector in selectors {
        for guard in &selector.guards {
            let crate::ast::Guard::GameRule { rule, .. } = guard else {
                continue;
            };
            let declared = symbols.game_rule.contains(rule)
                || index
                    .symbols_of("game_rule")
                    .is_some_and(|rules| rules.contains_key(rule.as_str()));
            if !declared {
                diagnostics.push(Diagnostic::uncoded_error_at(
                    format!(
                        "variant `{}` references undeclared game rule `{rule}`",
                        selector.variant
                    ),
                    path,
                    tpd_span::Span::empty(0),
                ));
            }
        }
    }
}
