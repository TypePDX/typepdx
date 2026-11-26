use std::collections::BTreeSet;

use tpd_span::Name;

use super::Collected;

/// Symbols declared by the typed source; used for reference validation and rendering.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub(crate) struct Symbols {
    /// Focus ids.
    pub focus: BTreeSet<Name>,
    /// Focus tree ids.
    pub focus_tree: BTreeSet<Name>,
    /// Idea ids.
    pub idea: BTreeSet<Name>,
    /// Event ids.
    pub event: BTreeSet<Name>,
    /// Game rule ids.
    pub game_rule: BTreeSet<Name>,
    /// Gfx sprite names.
    pub gfx: BTreeSet<Name>,
    /// Character ids.
    pub character: BTreeSet<Name>,
    /// Technology ids.
    pub technology: BTreeSet<Name>,
    /// Decision ids.
    pub decision: BTreeSet<Name>,
    /// Country history tags.
    pub country_tag: BTreeSet<Name>,
}

impl Symbols {
    pub(super) fn from_collected(collected: &Collected) -> Self {
        let mut symbols = Self::default();
        for tree in &collected.trees {
            symbols.focus_tree.insert(tree.name.clone());
            for focus in &tree.focuses {
                symbols.focus.insert(focus.name.clone());
            }
        }
        for idea in &collected.ideas {
            symbols.idea.insert(idea.name.clone());
        }
        for event in &collected.events {
            symbols.event.insert(event.id.clone());
        }
        for rule in &collected.game_rules {
            symbols.game_rule.insert(rule.name.clone());
        }
        for gfx in &collected.gfx {
            symbols.gfx.insert(gfx.name.clone());
        }
        for character in &collected.characters {
            symbols.character.insert(character.id.clone());
        }
        for technology in &collected.technologies {
            symbols.technology.insert(technology.id.clone());
        }
        for decision in &collected.decisions {
            symbols.decision.insert(decision.def.id.clone());
        }
        for history in &collected.country_histories {
            symbols.country_tag.insert(history.tag.clone());
        }
        symbols
    }

    pub(super) fn candidates(&self, kind: &str) -> Vec<&Name> {
        match kind {
            "focus" => self.focus.iter().collect(),
            "focus_tree" => self.focus_tree.iter().collect(),
            "idea" => self.idea.iter().collect(),
            "event" => self.event.iter().collect(),
            "game_rule" => self.game_rule.iter().collect(),
            "gfx" => self.gfx.iter().collect(),
            "character" => self.character.iter().collect(),
            "technology" => self.technology.iter().collect(),
            "decision" => self.decision.iter().collect(),
            "country_tag" => self.country_tag.iter().collect(),
            _ => Vec::new(),
        }
    }
}
