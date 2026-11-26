use tpd_diag::{Code, Diagnostic};
use tpd_edit::ir::PdxBlock;
use tpd_index::ContentDb;
use tpd_span::Name;

use crate::ast::{DecisionDef, EventDef, FocusDef, FocusTree, GfxDecl, Idea, LocDef};
use crate::body;
use crate::compile::{Collected, Symbols};

/// Validates typed fields, prerequisite structure and references inside one `.tpd` source.
pub(crate) fn validate_fields(
    collected: &Collected,
    index: &ContentDb,
    symbols: &Symbols,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for tree in &collected.trees {
        for focus in &tree.focuses {
            validate_focus_fields(tree, focus, index, symbols, path, diagnostics);
        }
    }
    for idea in &collected.ideas {
        validate_idea_fields(idea, path, diagnostics);
    }
    for event in &collected.events {
        validate_event_fields(event, path, diagnostics);
    }
    for decision in &collected.decisions {
        validate_decision_fields(&decision.def, path, diagnostics);
    }
    for technology in &collected.technologies {
        validate_technology_fields(technology, path, diagnostics);
    }
    for character in &collected.characters {
        validate_character_fields(character, path, diagnostics);
    }
    for gfx in &collected.gfx {
        validate_gfx_fields(gfx, path, diagnostics);
    }
    for history in &collected.country_histories {
        validate_country_history_fields(history, path, diagnostics);
    }
    for loc in &collected.locs {
        validate_loc(loc, path, diagnostics);
    }
}

fn validate_focus_fields(
    tree: &FocusTree,
    focus: &FocusDef,
    index: &ContentDb,
    symbols: &Symbols,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let context = format!("focus `{}`", focus.name);
    let Some(block) = focus.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            focus.span,
        ));
        return;
    };
    check_numeric(block, "x", &context, path, focus.span, diagnostics);
    check_numeric(block, "y", &context, path, focus.span, diagnostics);
    let icon = body::field_atom(block, "icon");
    if icon.is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `icon` field"),
            path,
            focus.span,
        ));
    }
    if let Some(icon) = &icon
        && !icon.as_str().starts_with("GFX_")
        && !icon.as_str().starts_with('@')
    {
        diagnostics.push(Diagnostic::warning_at(
            Code::ValueShape,
            format!("{context}: `icon` value `{icon}` does not look like a GFX sprite name"),
            path,
            focus.span,
        ));
    }
    if let Some(relative) = body::field_atom(block, "relative_position_id")
        && !focus_known(tree, &relative, index, symbols)
    {
        diagnostics.push(Diagnostic::warning_at(
            Code::UnknownFocusReference,
            format!("{context}: unknown `relative_position_id` target `{relative}`"),
            path,
            focus.span,
        ));
    }
    if body::has_field(block, "prerequisite") {
        match body::field_block(block, "prerequisite") {
            Some(prerequisite) => {
                for (key, value) in body::body_statements(prerequisite) {
                    if key != "focus" && key != "shared_focus" {
                        diagnostics.push(Diagnostic::error_at(
                            Code::BadPrerequisite,
                            format!(
                                "{context}: `prerequisite` contains `{key}`, expected `focus` or `shared_focus`"
                            ),
                            path,
                            focus.span,
                        ));
                        continue;
                    }
                    let Some(target) = body::value_atom(value) else {
                        diagnostics.push(Diagnostic::error_at(
                            Code::BadPrerequisite,
                            format!("{context}: prerequisite `{key}` has no target"),
                            path,
                            focus.span,
                        ));
                        continue;
                    };
                    if !focus_known(tree, &target, index, symbols) {
                        diagnostics.push(Diagnostic::warning_at(
                            Code::UnknownFocusReference,
                            format!("{context}: unknown prerequisite focus `{target}`"),
                            path,
                            focus.span,
                        ));
                    }
                }
            }
            None => diagnostics.push(Diagnostic::error_at(
                Code::BadPrerequisite,
                format!("{context}: `prerequisite` must be a block"),
                path,
                focus.span,
            )),
        }
    }
    for key in [
        "available",
        "completion_reward",
        "select_effect",
        "cancel_effect",
        "on_uncomplete",
        "ai_will_do",
    ] {
        if body::has_field(block, key) && body::field_block(block, key).is_none() {
            diagnostics.push(Diagnostic::warning_at(
                Code::ExpectedBlock,
                format!("{context}: field `{key}` should be a block"),
                path,
                focus.span,
            ));
        }
    }
}

fn focus_known(tree: &FocusTree, target: &Name, index: &ContentDb, symbols: &Symbols) -> bool {
    tree.focuses.iter().any(|focus| &focus.name == target)
        || symbols.focus.contains(target)
        || index
            .symbols_of("focus")
            .is_some_and(|foci| foci.contains_key(target.as_str()))
}

fn validate_idea_fields(idea: &Idea, path: &Name, diagnostics: &mut Vec<Diagnostic>) {
    let context = format!("idea `{}`", idea.name);
    let Some(block) = idea.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            idea.span,
        ));
        return;
    };
    if body::field_atom(block, "picture").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `picture` field"),
            path,
            idea.span,
        ));
    }
    for key in ["modifier", "allowed", "available", "visible", "research"] {
        if body::has_field(block, key) && body::field_block(block, key).is_none() {
            diagnostics.push(Diagnostic::warning_at(
                Code::ExpectedBlock,
                format!("{context}: field `{key}` should be a block"),
                path,
                idea.span,
            ));
        }
    }
}

fn validate_event_fields(event: &EventDef, path: &Name, diagnostics: &mut Vec<Diagnostic>) {
    let context = format!("{} `{}`", event.kind, event.id);
    let Some(block) = event.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            event.span,
        ));
        return;
    };
    if let Some(raw_id) = body::field_atom(block, "id")
        && raw_id != event.id
    {
        diagnostics.push(Diagnostic::error_at(
            Code::EventIdMismatch,
            format!(
                "{context}: raw `id = {raw_id}` does not match declared event id `{}`",
                event.id
            ),
            path,
            event.span,
        ));
    }
    if body::field_atom(block, "title").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `title` field"),
            path,
            event.span,
        ));
    }
    if let Some(triggered_only) = body::field_atom(block, "is_triggered_only")
        && !body::is_bool_atom(&triggered_only)
    {
        diagnostics.push(Diagnostic::warning_at(
            Code::ValueShape,
            format!("{context}: `is_triggered_only` expects yes/no, found `{triggered_only}`"),
            path,
            event.span,
        ));
    }
    let options = body::body_statements(block)
        .filter(|(key, _)| *key == "option")
        .count();
    if options == 0 {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: event has no `option` block"),
            path,
            event.span,
        ));
    }
}

fn validate_decision_fields(
    decision: &DecisionDef,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let context = format!("decision `{}`", decision.id);
    let Some(block) = decision.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            decision.span,
        ));
        return;
    };
    check_numeric(block, "cost", &context, path, decision.span, diagnostics);
    if body::field_atom(block, "icon").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `icon` field"),
            path,
            decision.span,
        ));
    }
    for key in ["visible", "available", "complete_effect", "remove_effect"] {
        if body::has_field(block, key) && body::field_block(block, key).is_none() {
            diagnostics.push(Diagnostic::warning_at(
                Code::ExpectedBlock,
                format!("{context}: field `{key}` should be a block"),
                path,
                decision.span,
            ));
        }
    }
}

fn validate_technology_fields(
    technology: &crate::ast::TechnologyDef,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let context = format!("technology `{}`", technology.id);
    let Some(block) = technology.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            technology.span,
        ));
        return;
    };
    check_numeric(
        block,
        "start_year",
        &context,
        path,
        technology.span,
        diagnostics,
    );
    for key in ["xp_cost", "research_cost"] {
        check_numeric(block, key, &context, path, technology.span, diagnostics);
    }
    if body::field_atom(block, "start_year").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `start_year` field"),
            path,
            technology.span,
        ));
    }
}

fn validate_character_fields(
    character: &crate::ast::CharacterDef,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let context = format!("character `{}`", character.id);
    let Some(block) = character.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            character.span,
        ));
        return;
    };
    if body::field_atom(block, "name").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `name` field"),
            path,
            character.span,
        ));
    }
}

fn validate_gfx_fields(gfx: &GfxDecl, path: &Name, diagnostics: &mut Vec<Diagnostic>) {
    let context = format!("gfx `{}`", gfx.name);
    let Some(block) = gfx.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            gfx.span,
        ));
        return;
    };
    if body::field_atom(block, "texturefile").is_none() {
        diagnostics.push(Diagnostic::error_at(
            Code::MissingField,
            format!("{context}: missing `texturefile` field"),
            path,
            gfx.span,
        ));
    }
    if body::has_field(block, "name") {
        diagnostics.push(Diagnostic::warning_at(
            Code::ValueShape,
            format!("{context}: `name` is generated from the declaration; remove it from the body"),
            path,
            gfx.span,
        ));
    }
}

fn validate_country_history_fields(
    history: &crate::ast::CountryHistoryDef,
    path: &Name,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let context = format!("country_history `{}`", history.tag);
    if !valid_tag(&history.tag) {
        diagnostics.push(Diagnostic::uncoded_error_at(
            format!(
                "{context}: `{}` is not a three-letter uppercase country tag",
                history.tag
            ),
            path,
            history.span,
        ));
    }
    let Some(block) = history.body.block() else {
        diagnostics.push(Diagnostic::error_at(
            Code::InvalidBody,
            format!("{context}: body is not valid PDX"),
            path,
            history.span,
        ));
        return;
    };
    if body::field_atom(block, "capital").is_none() {
        diagnostics.push(Diagnostic::warning_at(
            Code::MissingField,
            format!("{context}: missing `capital` field"),
            path,
            history.span,
        ));
    }
}

fn validate_loc(loc: &LocDef, path: &Name, diagnostics: &mut Vec<Diagnostic>) {
    let language = loc.language.as_str();
    if language.is_empty()
        || !language
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        diagnostics.push(Diagnostic::uncoded_error_at(
            format!(
                "loc `{language}`: language names must contain only ASCII letters, digits and `_`"
            ),
            path,
            loc.span,
        ));
    }
}

fn check_numeric(
    block: &PdxBlock,
    key: &str,
    context: &str,
    path: &Name,
    span: tpd_span::Span,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(value) = body::field_atom(block, key)
        && !body::is_number(&value)
    {
        diagnostics.push(Diagnostic::error_at(
            Code::ExpectedNumber,
            format!("{context}: field `{key}` expects a number, found `{value}`"),
            path,
            span,
        ));
    }
}

fn valid_tag(tag: &Name) -> bool {
    tag.as_str().len() == 3
        && tag
            .as_str()
            .chars()
            .all(|character| character.is_ascii_uppercase())
}
