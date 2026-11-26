//! Unknown effect/trigger call detection.

use tpd_hir::Context as HirContext;

use crate::code::Code;
use crate::diagnostic::Diagnostic;
use crate::text;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct UnknownCalls;

impl Check for UnknownCalls {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        for call in &context.resolved.unknown_calls {
            if context.options.allow_unknown.contains(&call.name) {
                continue;
            }
            let (code, label) = match call.context {
                HirContext::Effect => (Code::UnknownEffect, "effect"),
                HirContext::Trigger => (Code::UnknownTrigger, "trigger"),
                HirContext::Data => continue,
            };
            if call.context == HirContext::Effect
                && context.relative(call.site).starts_with("common/aces/")
                && context.schema.modifiers.contains_key(call.name.as_str())
            {
                continue;
            }
            let mut diagnostic =
                Diagnostic::warning(code, format!("unknown {label} `{}`", call.name), call.site);
            if let Some((type_name, candidate)) =
                text::project_symbol_suggestion(context.index, call.name.as_str())
            {
                diagnostic.message.push_str(&format!(
                    "; did you mean {type_name} `{candidate}`? (identifier case differs)"
                ));
                diagnostic = diagnostic.with_suggestion(candidate, true);
            } else if let Some(candidate) =
                text::nearest_schema_name(context.schema, call.name.as_str())
            {
                diagnostic
                    .message
                    .push_str(&format!("; did you mean `{candidate}`?"));
                diagnostic = diagnostic.with_suggestion(candidate, false);
            }
            diagnostics.push(diagnostic);
        }
    }
}
