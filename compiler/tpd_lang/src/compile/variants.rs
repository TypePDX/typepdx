use tpd_diag::Diagnostic;
use tpd_span::{Name, Span};

use crate::ast::{Guard, Item};

use super::CompileOptions;

/// A `slice`/`variant` runtime dispatch case.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct RuntimeSelector {
    /// `on_actions` hook.
    pub hook: Name,
    /// Variant name.
    pub variant: Name,
    /// Guards selecting the case.
    pub guards: Vec<Guard>,
    /// Focus trees loaded by the case.
    pub trees: Vec<Name>,
    /// True for the fallback case.
    pub is_default: bool,
}

pub(super) fn tree_names(items: &[Item]) -> Vec<Name> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::FocusTree(tree) => Some(tree.name.clone()),
            _ => None,
        })
        .collect()
}

pub(super) fn slice_matches(
    case_guards: &[Guard],
    options: &CompileOptions,
    variant: &Name,
    span: Span,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    for guard in case_guards {
        match guard {
            Guard::GameRule { rule, option } => match options.worlds.get(rule) {
                Some(selected) if selected == option => {}
                Some(_) => return false,
                None => {
                    diagnostics.push(Diagnostic::uncoded_error_at(
                        format!(
                            "slice `{variant}` needs a world assignment for game rule `{rule}` (use `--world {rule}=<option>`)"
                        ),
                        path,
                        span,
                    ));
                    return false;
                }
            },
            Guard::Dlc { name } => {
                if !options.dlcs.contains(name) {
                    return false;
                }
            }
        }
    }
    true
}
