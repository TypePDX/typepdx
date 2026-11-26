//! Generated jump/dispatch table over every script-visible symbol.
//!
//! Every effect, trigger, scripted function, content type, enum and value set gets a
//! stable numeric id assigned after sorting by `(name, kind)`. The summary hash lets CI
//! verify the table is deterministic.

use serde::{Deserialize, Serialize};
use tpd_config::Schema;
use tpd_index::ContentDb;
use tpd_span::Name;

/// Stable table format version.
pub const JUMP_TABLE_VERSION: &str = "1";

/// Kind of a jump table entry.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JumpKind {
    /// Built-in effect.
    Effect,
    /// Built-in trigger.
    Trigger,
    /// Scripted effect from the project.
    ScriptedEffect,
    /// Scripted trigger from the project.
    ScriptedTrigger,
    /// Content definition type (`focus`, `event`, ...).
    Type,
    /// Enum.
    Enum,
    /// Value set.
    ValueSet,
}

impl JumpKind {
    /// Short label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Effect => "effect",
            Self::Trigger => "trigger",
            Self::ScriptedEffect => "scripted_effect",
            Self::ScriptedTrigger => "scripted_trigger",
            Self::Type => "type",
            Self::Enum => "enum",
            Self::ValueSet => "value_set",
        }
    }
}

/// One dispatch entry.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct JumpEntry {
    /// Stable numeric id assigned after sorting.
    pub id: u32,
    /// Symbol name.
    pub name: Name,
    /// Entry kind.
    pub kind: JumpKind,
    /// Overload/variant count (`0` for plain types).
    pub variants: u32,
}

/// Generated jump table.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct JumpTable {
    /// Table format version.
    pub version: String,
    /// Entries sorted by `(name, kind)`.
    pub entries: Vec<JumpEntry>,
}

impl JumpTable {
    /// Builds the table from a schema and, optionally, a project content index.
    #[must_use]
    pub fn from_schema(schema: &Schema, index: Option<&ContentDb>) -> Self {
        let mut rows: Vec<(Name, JumpKind, u32)> = Vec::new();
        for (name, overloads) in &schema.effects {
            rows.push((name.clone(), JumpKind::Effect, count(overloads.len())));
        }
        for (name, overloads) in &schema.triggers {
            rows.push((name.clone(), JumpKind::Trigger, count(overloads.len())));
        }
        for (name, _definition) in &schema.types {
            rows.push((name.clone(), JumpKind::Type, 0));
        }
        for (name, values) in &schema.enums {
            rows.push((name.clone(), JumpKind::Enum, count(values.len())));
        }
        for (name, values) in &schema.values {
            rows.push((name.clone(), JumpKind::ValueSet, count(values.len())));
        }
        if let Some(index) = index {
            if let Some(definitions) = index.symbols_of("scripted_effect") {
                for name in definitions.keys() {
                    rows.push((name.clone(), JumpKind::ScriptedEffect, 0));
                }
            }
            if let Some(definitions) = index.symbols_of("scripted_trigger") {
                for name in definitions.keys() {
                    rows.push((name.clone(), JumpKind::ScriptedTrigger, 0));
                }
            }
        }
        rows.sort_by(|left, right| {
            left.0
                .as_str()
                .cmp(right.0.as_str())
                .then_with(|| left.1.cmp(&right.1))
        });
        let entries = rows
            .into_iter()
            .enumerate()
            .map(|(id, (name, kind, variants))| JumpEntry {
                id: u32::try_from(id).unwrap_or(u32::MAX),
                name,
                kind,
                variants,
            })
            .collect();
        Self {
            version: JUMP_TABLE_VERSION.to_owned(),
            entries,
        }
    }

    /// Names dispatched through more than one kind.
    #[must_use]
    pub fn collisions(&self) -> Vec<&Name> {
        let mut collisions = Vec::new();
        let mut index = 0_usize;
        while index < self.entries.len() {
            let name = &self.entries[index].name;
            let mut end = index.saturating_add(1);
            while end < self.entries.len() && &self.entries[end].name == name {
                end = end.saturating_add(1);
            }
            if end - index > 1 {
                collisions.push(name);
            }
            index = end;
        }
        collisions
    }

    /// Entries with a given name.
    #[must_use]
    pub fn lookup(&self, name: &str) -> Vec<&JumpEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.name.as_str() == name)
            .collect()
    }

    /// Deterministic summary: counts plus a BLAKE3 digest of the table JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error; the table types are always serialisable.
    pub fn summary(&self) -> serde_json::Result<JumpTableSummary> {
        let json = serde_json::to_vec(self)?;
        let hash = blake3::hash(&json).to_hex().to_string();
        let count = |kind: JumpKind| {
            self.entries
                .iter()
                .filter(|entry| entry.kind == kind)
                .count()
        };
        Ok(JumpTableSummary {
            version: self.version.clone(),
            hash,
            total: self.entries.len(),
            effects: count(JumpKind::Effect),
            triggers: count(JumpKind::Trigger),
            scripted_effects: count(JumpKind::ScriptedEffect),
            scripted_triggers: count(JumpKind::ScriptedTrigger),
            types: count(JumpKind::Type),
            enums: count(JumpKind::Enum),
            value_sets: count(JumpKind::ValueSet),
            collisions: self.collisions().len(),
        })
    }

    /// Pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

/// Summary of a generated jump table.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct JumpTableSummary {
    /// Table format version.
    pub version: String,
    /// BLAKE3 digest of the table JSON.
    pub hash: String,
    /// Total entries.
    pub total: usize,
    /// Effect entries.
    pub effects: usize,
    /// Trigger entries.
    pub triggers: usize,
    /// Scripted effect entries.
    pub scripted_effects: usize,
    /// Scripted trigger entries.
    pub scripted_triggers: usize,
    /// Content type entries.
    pub types: usize,
    /// Enum entries.
    pub enums: usize,
    /// Value set entries.
    pub value_sets: usize,
    /// Ambiguous names.
    pub collisions: usize,
}

impl JumpTableSummary {
    /// Pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}
