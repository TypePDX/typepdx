//! Per-key argument roles and scope annotations read from CWTools call signatures.
//!
//! A call's block is not uniformly an effect or trigger block: the signature says which
//! argument keys carry effects, which carry triggers and which are plain data. Some fields
//! also declare `## push_scope`/`## replace_scope`; lowering applies the push scope to the
//! field's block (replace bindings stay in the schema for consumers that model them).

use std::collections::{HashMap, HashSet};

use tpd_config::{FieldScope, RuleShape};
use tpd_span::Name;

use crate::context::Context;
use crate::keywords::{is_trigger_field, is_weight_container};

/// Argument roles and field scope annotations of one effect/trigger call block.
#[derive(Clone, Debug)]
pub struct BlockShapeInfo {
    /// Context implied by each argument key.
    pub(crate) roles: HashMap<Name, Context>,
    /// Scope behaviour of each field's block (`## push_scope`/`## replace_scope`).
    pub(crate) scopes: HashMap<Name, FieldScope>,
    /// Context for keys without an explicit role.
    pub(crate) default_context: Context,
}

pub(crate) fn collect_block_info(shape: &RuleShape, info: &mut BlockShapeInfo) {
    match shape {
        RuleShape::Atom(rule) => {
            info.default_context = if rule.as_str().contains("effect_clause") {
                Context::Effect
            } else if rule.as_str().contains("trigger_clause") {
                Context::Trigger
            } else {
                Context::Data
            };
        }
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_block_info(variant, info);
            }
        }
        RuleShape::Block(block) => {
            let mut any_role = false;
            for field in &block.fields {
                if let Some(role) = role_of_shape(&field.rhs) {
                    any_role = true;
                    info.roles.entry(field.key.clone()).or_insert(role);
                }
                if !field.scope.is_empty() {
                    info.scopes
                        .entry(field.key.clone())
                        .or_insert_with(|| field.scope.clone());
                }
                if field.key.as_str().starts_with('<') {
                    info.default_context = Context::Data;
                }
            }
            // A signature block with no effect/trigger arguments is a data record
            // (e.g. `check_variable`, `set_politics`, `set_technology`).
            if !block.fields.is_empty() && !any_role {
                info.default_context = Context::Data;
            }
        }
    }
}

fn role_of_shape(shape: &RuleShape) -> Option<Context> {
    match shape {
        RuleShape::Atom(rule) => {
            let text = rule.as_str();
            if text.contains("alias_name[effect")
                || text.contains("alias_match_left[effect")
                || text.contains("effect_clause")
            {
                Some(Context::Effect)
            } else if text.contains("alias_name[trigger")
                || text.contains("alias_match_left[trigger")
                || text.contains("trigger_clause")
            {
                Some(Context::Trigger)
            } else {
                None
            }
        }
        RuleShape::Union(variants) => variants.iter().find_map(role_of_shape),
        RuleShape::Block(block) => block
            .fields
            .iter()
            .find_map(|field| role_of_shape(&field.rhs))
            .or_else(|| block.items.iter().find_map(role_of_shape)),
    }
}

/// Scope annotations of a definition body and of the blocks nested in it.
///
/// Built from a content type's rule + subtype fragments. Lowering uses it only for scope
/// information: CWTools annotates definition fields with `## push_scope`/`## replace_scope`
/// (a character's `visible` runs in character scope, a decision's `available` in country
/// scope) and those annotations must apply to the definition body, which has no call
/// signature to carry them.
#[derive(Clone, Debug, Default)]
pub struct ScopeShape {
    fields: HashMap<String, FieldScope>,
    /// Keys whose declarations disagree; conflicting annotations are not applied.
    ///
    /// A type's subtypes can declare the same key with different `replace_scope` values
    /// (`target_trigger` is country-targeted in one subtype and state-targeted in another).
    /// Without matching the definition to its subtype, applying either annotation would be a
    /// guess, so the key keeps the inherited scope instead.
    conflicts: HashSet<String>,
    /// Context implied by each field's block, when the rule declares effect/trigger text.
    contexts: HashMap<String, Context>,
    children: HashMap<String, ScopeShape>,
}

impl ScopeShape {
    /// Shape of one rule body, keyed by lowercased field name.
    #[must_use]
    pub fn from_rule(shape: &RuleShape) -> Self {
        let mut scope_shape = Self::default();
        scope_shape.add_rule(shape);
        scope_shape
    }

    /// Shape with annotations only on fields the keyword tables classify as trigger blocks.
    ///
    /// Effect blocks inside a definition body still lack their content-type context (a
    /// focus's `completion_reward` runs effects, an operation's `outcome_execute` runs in the
    /// operation scope), so enabling their annotations before that model exists would report
    /// content against a partially built context. Trigger fields (`available`, `visible`,
    /// `trigger`, `limit`, ...) already have their engine context, so their annotations apply.
    #[must_use]
    pub fn from_trigger_fields(shape: &RuleShape) -> Self {
        let mut scope_shape = Self::default();
        scope_shape.add_trigger_rule(shape);
        scope_shape
    }

    /// True when the rule declares no scope annotation anywhere in its body.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.contexts.is_empty() && self.children.is_empty()
    }

    /// Scope annotation of one direct field, if any.
    pub(crate) fn field(&self, key: &str) -> Option<&FieldScope> {
        self.fields.get(key)
    }

    /// Shape of one direct field's block, when it contains scope annotations.
    pub(crate) fn child(&self, key: &str) -> Option<&ScopeShape> {
        self.children.get(key)
    }

    /// Context a field block runs in, when the type rule declares one.
    pub(crate) fn context(&self, key: &str) -> Option<Context> {
        self.contexts.get(key).copied()
    }

    /// Merges another shape (a subtype fragment) into this one.
    pub fn merge(&mut self, other: Self) {
        for (key, scope) in other.fields {
            match self.fields.get(&key) {
                None => {
                    if !self.conflicts.contains(&key) {
                        self.fields.insert(key, scope);
                    }
                }
                Some(existing) if existing == &scope => {}
                Some(_) => {
                    self.fields.remove(&key);
                    self.conflicts.insert(key);
                }
            }
        }
        for key in other.conflicts {
            self.fields.remove(&key);
            self.conflicts.insert(key);
        }
        for (key, context) in other.contexts {
            self.contexts.entry(key).or_insert(context);
        }
        for (key, child) in other.children {
            self.children.entry(key).or_default().merge(child);
        }
    }

    fn add_rule(&mut self, shape: &RuleShape) {
        match shape {
            RuleShape::Atom(_) => {}
            RuleShape::Union(variants) => {
                for variant in variants {
                    self.add_rule(variant);
                }
            }
            RuleShape::Block(block) => {
                for field in &block.fields {
                    self.add_field(field);
                }
                for item in &block.items {
                    self.add_rule(item);
                }
            }
        }
    }

    fn add_field(&mut self, field: &tpd_config::RuleField) {
        let key = field.key.as_str().to_ascii_lowercase();
        if !field.scope.is_empty() {
            match self.fields.get(&key) {
                None => {
                    if !self.conflicts.contains(&key) {
                        self.fields.insert(key.clone(), field.scope.clone());
                    }
                }
                Some(existing) if existing == &field.scope => {}
                Some(_) => {
                    self.fields.remove(&key);
                    self.conflicts.insert(key.clone());
                }
            }
        }
        if let Some(context) = direct_role(&field.rhs) {
            self.contexts.entry(key.clone()).or_insert(context);
        }
        let child = ScopeShape::from_rule(&field.rhs);
        if !child.is_empty() {
            self.children.entry(key).or_default().merge(child);
        }
    }

    fn add_trigger_rule(&mut self, shape: &RuleShape) {
        match shape {
            RuleShape::Atom(_) => {}
            RuleShape::Union(variants) => {
                for variant in variants {
                    self.add_trigger_rule(variant);
                }
            }
            RuleShape::Block(block) => {
                for field in &block.fields {
                    self.add_trigger_field(field);
                }
                for item in &block.items {
                    self.add_trigger_rule(item);
                }
            }
        }
    }

    fn add_trigger_field(&mut self, field: &tpd_config::RuleField) {
        let key = field.key.as_str().to_ascii_lowercase();
        if !field.scope.is_empty() && is_trigger_field(&key) {
            match self.fields.get(&key) {
                None => {
                    if !self.conflicts.contains(&key) {
                        self.fields.insert(key.clone(), field.scope.clone());
                    }
                }
                Some(existing) if existing == &field.scope => {}
                Some(_) => {
                    self.fields.remove(&key);
                    self.conflicts.insert(key.clone());
                }
            }
        }
        let mut child = ScopeShape::default();
        child.add_trigger_rule(&field.rhs);
        if !child.is_empty() {
            self.children.entry(key).or_default().merge(child);
        }
    }
}

/// Effect/trigger context of a field's own block, from a direct clause in its shape.
///
/// Only the field's immediate body counts: a role/data block (a character's `advisor`)
/// contains trigger fields nested deeper but is itself a data record.
fn direct_role(shape: &RuleShape) -> Option<Context> {
    match shape {
        RuleShape::Atom(rule) => {
            let text = rule.as_str();
            if text.contains("effect_clause") || text.contains("alias_match_left[effect") {
                Some(Context::Effect)
            } else if text.contains("trigger_clause") || text.contains("alias_match_left[trigger") {
                Some(Context::Trigger)
            } else {
                None
            }
        }
        RuleShape::Union(variants) => variants.iter().find_map(direct_role),
        RuleShape::Block(block) => {
            let mut effect = false;
            let mut trigger = false;
            for field in &block.fields {
                let text = field.key.as_str();
                let rhs = match &field.rhs {
                    RuleShape::Atom(rule) => rule.as_str(),
                    RuleShape::Union(_) | RuleShape::Block(_) => "",
                };
                if text.contains("alias_name[effect") || rhs.contains("alias_match_left[effect") {
                    effect = true;
                }
                if text.contains("alias_name[trigger") || rhs.contains("alias_match_left[trigger") {
                    trigger = true;
                }
            }
            match (effect, trigger) {
                (true, false) => Some(Context::Effect),
                (false, true) => Some(Context::Trigger),
                _ => None,
            }
        }
    }
}

/// True for a numeric weight key inside a weight container (and not the container itself).
pub(crate) fn is_weight_entry(lookup: &str, parent_key: Option<&str>) -> bool {
    lookup.chars().all(|character| character.is_ascii_digit())
        && parent_key.is_some_and(is_weight_container)
}
