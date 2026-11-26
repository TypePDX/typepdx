//! Effect/trigger call collection: unknown calls, statistics and dispatch to the
//! scope/shape/reference checks.

use std::collections::HashSet;

use tpd_config::RuleShape;
use tpd_hir::{CallKind, Context as HirContext, HirStatement, Operator, is_scope_keyword};
use tpd_span::{FileSpan, Name, Span};

use crate::data::DATA_KEYS;
use crate::shape;

use super::Walker;

impl Walker<'_> {
    pub(super) fn collect_calls(
        &mut self,
        statement: &HirStatement,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        span: Span,
    ) {
        if matches!(statement.context, HirContext::Effect | HirContext::Trigger)
            && statement.call == CallKind::Unknown
            && is_identifier(statement.key.as_str())
            && !DATA_KEYS.contains(&statement.key.as_str())
            && !is_scope_construct(statement.key.as_str())
            && !is_comparison(statement)
            && !self.is_known_symbol(statement.key.as_str())
            && allowed.is_none_or(|allowed| !allowed.contains(statement.key.as_str()))
            && !in_unknown
        {
            self.collector.push_unknown(
                &statement.key,
                statement.context,
                FileSpan::new(self.file, span),
            );
        }

        if matches!(statement.context, HirContext::Effect | HirContext::Trigger)
            && matches!(statement.call, CallKind::Effect | CallKind::Trigger)
        {
            let lookup = statement
                .schema_key
                .as_deref()
                .unwrap_or(statement.key.as_str());
            match statement.call {
                CallKind::Effect => {
                    self.collector.resolved.stats.effect_calls =
                        self.collector.resolved.stats.effect_calls.saturating_add(1);
                }
                CallKind::Trigger => {
                    self.collector.resolved.stats.trigger_calls = self
                        .collector
                        .resolved
                        .stats
                        .trigger_calls
                        .saturating_add(1);
                }
                _ => {}
            }
            *self
                .collector
                .resolved
                .function_counts
                .entry(statement.key.clone())
                .or_insert(0) += 1;
            self.check_scope(statement, lookup, span);
            self.check_shape(statement, lookup, span);
            self.collect_shape_references(statement, lookup);
        } else if matches!(
            statement.call,
            CallKind::ScriptedEffect | CallKind::ScriptedTrigger
        ) {
            self.collector.resolved.stats.scripted_calls = self
                .collector
                .resolved
                .stats
                .scripted_calls
                .saturating_add(1);
            if !self.is_scripted_definition(statement) {
                self.collector
                    .resolved
                    .called_scripted
                    .insert(statement.key.clone());
            }
        }
    }

    /// Collects the block keys a call's argument shape allows.
    pub(super) fn allowed_keys(&self, statement: &HirStatement) -> Option<HashSet<Name>> {
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let shapes: Vec<&RuleShape> = match statement.call {
            CallKind::Effect => self
                .schema
                .effects
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| &overload.rhs)
                .collect(),
            CallKind::Trigger => self
                .schema
                .triggers
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| &overload.rhs)
                .collect(),
            _ => Vec::new(),
        };
        let mut keys = HashSet::new();
        for shape in shapes {
            shape::collect_shape_keys(shape, &mut keys);
        }
        (!keys.is_empty()).then_some(keys)
    }

    fn is_known_symbol(&self, name: &str) -> bool {
        self.index
            .symbols
            .values()
            .any(|definitions| definitions.contains_key(name))
    }

    fn is_scripted_definition(&self, statement: &HirStatement) -> bool {
        let start = statement.span.start();
        for type_name in ["scripted_effect", "scripted_trigger"] {
            let Some(definitions) = self.index.symbols_of(type_name) else {
                continue;
            };
            let Some(locations) = definitions.get(statement.key.as_str()) else {
                continue;
            };
            if locations.iter().any(|location| {
                location.site.file == self.file && location.site.span.start() == start
            }) {
                return true;
            }
        }
        false
    }
}

fn is_identifier(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | ':' | '-')
        })
}

fn is_scope_construct(name: &str) -> bool {
    if is_scope_keyword(name)
        || name.starts_with("scope:")
        || name.starts_with("sp:")
        || name.contains('$')
        || name.starts_with("var:")
        || name.starts_with("temp_var:")
        || name.starts_with("global.")
        || name.starts_with("local.")
        || name.starts_with("mio:")
    {
        return true;
    }
    if name.len() == 3 && name.chars().all(|character| character.is_ascii_uppercase()) {
        return true;
    }
    let first = name.split('.').next().unwrap_or(name);
    first != name
        && (is_scope_keyword(first)
            || (first.len() == 3
                && first
                    .chars()
                    .all(|character| character.is_ascii_uppercase()))
            || first == "global"
            || first == "local"
            || first.starts_with("var:"))
}

fn is_comparison(statement: &HirStatement) -> bool {
    statement.operator.is_some_and(Operator::is_comparison)
}
