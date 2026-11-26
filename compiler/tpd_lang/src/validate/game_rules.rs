use tpd_diag::Diagnostic;
use tpd_index::ContentDb;
use tpd_span::Name;

use crate::ast::GameRule;

/// Validates game rule declarations.
pub(crate) fn validate_game_rules(
    rules: &[GameRule],
    index: &ContentDb,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for rule in rules {
        if let Some(existing) = index.symbols_of("game_rule")
            && existing.contains_key(rule.name.as_str())
        {
            diagnostics.push(Diagnostic::uncoded_error_at(
                format!("game rule `{}` already exists in the project", rule.name),
                path,
                rule.span,
            ));
        }
        if rule.options.is_empty() && rule.default.is_none() {
            diagnostics.push(Diagnostic::uncoded_warning_at(
                format!("game rule `{}` has no options or default", rule.name),
                path,
                rule.span,
            ));
        }
    }
}
