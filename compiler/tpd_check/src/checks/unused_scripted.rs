//! Unused scripted effect/trigger checks.

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct UnusedScripted;

impl Check for UnusedScripted {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        if context.options.analysis_dead_code
            && let Ok(graph) =
                tpd_resolve::build_call_graph(context.project, context.schema, context.index)
        {
            for node in &graph.nodes {
                if !context.is_mod(node.site.file) || !graph.dead.contains(&node.name) {
                    continue;
                }
                diagnostics.push(Diagnostic::warning(
                    Code::UnusedScripted,
                    format!(
                        "{} `{}` is transitively unreachable from any entry point",
                        scripted_label(node.kind),
                        node.name
                    ),
                    node.site,
                ));
            }
            return;
        }
        for (type_name, label) in [
            ("scripted_effect", "scripted effect"),
            ("scripted_trigger", "scripted trigger"),
        ] {
            let Some(definitions) = context.index.symbols_of(type_name) else {
                continue;
            };
            for (name, locations) in definitions {
                if context.resolved.called_scripted.contains(name) || name.as_str().contains('$') {
                    continue;
                }
                let Some(location) = locations.first() else {
                    continue;
                };
                if !context.is_mod(location.site.file) {
                    continue;
                }
                diagnostics.push(Diagnostic::warning(
                    Code::UnusedScripted,
                    format!("{label} `{name}` is defined but never called"),
                    location.site,
                ));
            }
        }
    }
}

fn scripted_label(kind: tpd_resolve::CallableKind) -> &'static str {
    match kind {
        tpd_resolve::CallableKind::ScriptedEffect => "scripted effect",
        tpd_resolve::CallableKind::ScriptedTrigger => "scripted trigger",
    }
}
