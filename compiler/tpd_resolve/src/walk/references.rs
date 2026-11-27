//! Data-level and shape-derived reference collection.

use tpd_config::RuleShape;
use tpd_hir::{CallKind, Context as HirContext, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use crate::data::{is_gfx_field, is_localisation_field};
use crate::shape;
use crate::types::RefKind;

use super::Walker;

impl Walker<'_> {
    pub(super) fn collect_shape_references(&mut self, statement: &HirStatement, lookup: &str) {
        let schema = self.schema;
        let index = self.index;
        let shapes: Vec<RuleShape> = match statement.call {
            CallKind::Effect => schema
                .effects
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| overload.rhs.clone())
                .collect(),
            CallKind::Trigger => schema
                .triggers
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| overload.rhs.clone())
                .collect(),
            _ => Vec::new(),
        };
        if shapes.is_empty() {
            return;
        }
        for shape in &shapes {
            shape::collect_shape_references(
                index,
                schema,
                shape,
                self.hir.arena(),
                statement,
                &mut |kind, target, span| {
                    self.collector.push_ref(
                        kind,
                        target,
                        &self.guard,
                        FileSpan::new(self.file, span),
                    );
                },
            );
        }
    }

    pub(super) fn collect_data_references(&mut self, statement: &HirStatement) {
        // Data references are collected in the data context only; effect/trigger blocks
        // carry their references through call shapes (and their own data fields are
        // lowered as data where the type rule says so).
        // Definition bodies are content records: their loc/gfx fields are data even
        // when the enclosing block runs as effects (a focus reward's tooltip key).
        if statement.context != HirContext::Data && !statement.definition_field {
            return;
        }
        // Definition fields carry data references (`title`, `desc`, focus prerequisites,
        // tooltip keys) in every context: a focus's `completion_reward` is an effect block
        // but its `tooltip`/loc fields still reference localisation. Each field name is
        // matched explicitly below, so no context gate is needed here.

        if statement.key == "relative_position_id"
            && statement.focus_context
            && let HirValue::Atom(target) = &statement.value
        {
            self.push_type_ref("focus", target.name().clone(), target.span());
        }

        if matches!(
            statement.key.as_str(),
            "prerequisite" | "mutually_exclusive"
        ) && statement.focus_context
            && let Some(block) = statement.block_id()
        {
            let arena = self.hir.arena();
            for (_, child) in arena.statements(block) {
                if (child.key == "focus" || child.key == "shared_focus")
                    && let HirValue::Atom(target) = &child.value
                {
                    self.push_type_ref("focus", target.name().clone(), target.span());
                }
            }
        }

        let key = statement.key.as_str().to_ascii_lowercase();
        if !(self.relative.as_str().starts_with("common/")
            || self.relative.as_str().starts_with("events/")
            || self.relative.as_str().starts_with("history/"))
        {
            return;
        }
        let HirValue::Atom(value) = &statement.value else {
            return;
        };
        // A quoted value is a display string, not a script identifier; loc keys and sprite
        // names are always written as bare atoms.
        if value.is_quoted() {
            return;
        }
        let target = value.name().clone();
        let span = value.span();
        if is_localisation_field(&key, self.relative.as_str())
            && !target.is_empty()
            && !target.contains(' ')
            && !target.contains('$')
            && !target.contains('[')
            && !target.contains(']')
        {
            self.push_ref(RefKind::Localisation, target, span);
        } else if is_gfx_field(&key)
            && target.as_str().starts_with("GFX_")
            && !target.contains('$')
            && !target.contains('[')
            && !target.contains(']')
        {
            self.push_ref(RefKind::Gfx, target, span);
        }
    }

    fn push_type_ref(&mut self, type_name: &str, target: Name, span: Span) {
        if !self.index.symbols.contains_key(type_name) {
            return;
        }
        self.push_ref(RefKind::Type(Name::new(type_name)), target, span);
    }

    fn push_ref(&mut self, kind: RefKind, target: Name, span: Span) {
        let condition = self.guard.clone();
        self.collector
            .push_ref(kind, target, &condition, FileSpan::new(self.file, span));
    }
}
