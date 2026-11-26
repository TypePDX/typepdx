use std::collections::BTreeMap;

use tpd_diag::Diagnostic;
use tpd_index::ContentDb;
use tpd_span::Name;

use crate::compile::Collected;

/// Validates duplicate declarations and collisions with the project index.
pub(crate) fn validate_definitions(
    collected: &Collected,
    index: &ContentDb,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut check = |kind: &str, name: &Name, span, diagnostics: &mut Vec<Diagnostic>| {
        let key = format!("{kind}:{name}");
        if let Some(previous) = seen.get(&key) {
            diagnostics.push(Diagnostic::uncoded_error_at(
                format!("duplicate {kind} `{name}` (first defined in {previous})"),
                path,
                span,
            ));
        } else {
            seen.insert(key, path.as_str().to_owned());
        }
    };
    for tree in &collected.trees {
        check("focus_tree", &tree.name, tree.span, diagnostics);
        for focus in &tree.focuses {
            check("focus", &focus.name, focus.span, diagnostics);
        }
    }
    for idea in &collected.ideas {
        check("idea", &idea.name, idea.span, diagnostics);
    }
    for event in &collected.events {
        check("event", &event.id, event.span, diagnostics);
    }
    for character in &collected.characters {
        check("character", &character.id, character.span, diagnostics);
    }
    for technology in &collected.technologies {
        check("technology", &technology.id, technology.span, diagnostics);
    }
    for decision in &collected.decisions {
        check("decision", &decision.def.id, decision.def.span, diagnostics);
    }
    for rule in &collected.game_rules {
        check("game_rule", &rule.name, rule.span, diagnostics);
    }
    for category in &collected.decision_categories {
        check(
            "decision_category",
            &category.id,
            category.span,
            diagnostics,
        );
    }
    for gfx in &collected.gfx {
        check("gfx", &gfx.name, gfx.span, diagnostics);
    }

    let mut collision = |kind: &str, index_type: &str, name: &Name, span: tpd_span::Span| {
        let Some(definitions) = index.symbols_of(index_type) else {
            return;
        };
        if definitions.contains_key(name.as_str()) {
            diagnostics.push(Diagnostic::uncoded_error_at(
                format!("{kind} `{name}` already exists in the project; use `extend` instead"),
                path,
                span,
            ));
        }
    };
    for tree in &collected.trees {
        collision("focus_tree", "focus_tree", &tree.name, tree.span);
        for focus in &tree.focuses {
            collision("focus", "focus", &focus.name, focus.span);
        }
    }
    for idea in &collected.ideas {
        collision("idea", "idea", &idea.name, idea.span);
    }
    for event in &collected.events {
        collision("event", "event", &event.id, event.span);
    }
    for character in &collected.characters {
        collision("character", "character", &character.id, character.span);
    }
    for technology in &collected.technologies {
        collision("technology", "technology", &technology.id, technology.span);
    }
    for decision in &collected.decisions {
        collision("decision", "decision", &decision.def.id, decision.def.span);
    }
    for rule in &collected.game_rules {
        collision("game_rule", "game_rule", &rule.name, rule.span);
    }
}
