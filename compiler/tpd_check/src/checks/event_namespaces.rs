//! Event namespace declaration checks.

use std::collections::{BTreeMap, HashSet};

use tpd_index::SymbolLoc;
use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct EventNamespaces;

impl Check for EventNamespaces {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let Some(events) = context.index.symbols_of("event") else {
            return;
        };
        let declared: HashSet<String> = context
            .index
            .symbols_of("event_namespace")
            .map(|namespaces| {
                namespaces
                    .keys()
                    .map(|namespace| namespace.as_str().to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default();
        let mut missing: BTreeMap<Name, (usize, SymbolLoc)> = BTreeMap::new();
        for (event_id, locations) in events {
            let Some((namespace, _)) = event_id.as_str().rsplit_once('.') else {
                if let Some(location) = locations.first() {
                    diagnostics.push(Diagnostic::warning(
                        Code::UndeclaredEventNamespace,
                        format!("event id `{event_id}` has no namespace prefix"),
                        location.site,
                    ));
                }
                continue;
            };
            if declared.contains(&namespace.to_ascii_lowercase()) {
                continue;
            }
            let Some(location) = locations.first().cloned() else {
                continue;
            };
            missing
                .entry(Name::new(namespace))
                .and_modify(|(count, _)| *count = count.saturating_add(1))
                .or_insert((1, location));
        }
        for (namespace, (count, location)) in missing {
            diagnostics.push(Diagnostic::warning(
                Code::UndeclaredEventNamespace,
                format!(
                    "event namespace `{namespace}` is not declared by any `add_namespace = {namespace}` ({count} event(s))"
                ),
                location.site,
            ));
        }
    }
}
