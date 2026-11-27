//! HIR lowering behaviour over realistic PDX snippets.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_hir::{
    CallKind, Context, HirArena, HirFile, HirId, HirNode, HirStatement, HirValue, Lowerer,
    Operator, Scope, clean_atom, is_scope_keyword, scope_for_block_key,
};
use tpd_span::Name;
use tpd_syntax::{AstNode, SourceFile, parse_pdx};

fn schema() -> Option<Schema> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/cwtools-hoi4-config/Config");
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    ))
}

fn lower(schema: &Schema, text: &str, root: Context) -> HirFile {
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(schema, &effects, &triggers);
    lower_with(&lowerer, text, root, &HashSet::new())
}

fn lower_with(
    lowerer: &Lowerer<'_>,
    text: &str,
    root: Context,
    data_starts: &HashSet<u32>,
) -> HirFile {
    let parse = parse_pdx(text.as_bytes());
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let source = SourceFile::cast(parse.syntax()).expect("source file");
    lowerer.lower_source(&source, root, data_starts)
}

fn find_statement<'a>(arena: &'a HirArena, items: &[HirId], key: &str) -> Option<&'a HirStatement> {
    for &id in items {
        match arena.node(id) {
            Some(HirNode::Statement(statement)) => {
                if statement.key == key {
                    return Some(statement);
                }
                if let Some(block) = statement.block_id()
                    && let Some(found) = find_statement(arena, arena.items(block), key)
                {
                    return Some(found);
                }
            }
            Some(HirNode::Block(block)) => {
                if let Some(found) = find_statement(arena, &block.items, key) {
                    return Some(found);
                }
            }
            Some(HirNode::Atom(_)) | None => {}
        }
    }
    None
}

fn find_in<'a>(file: &'a HirFile, key: &str) -> Option<&'a HirStatement> {
    find_statement(file.arena(), file.roots(), key)
}

#[test]
fn classifies_effects_and_triggers() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = test.1 immediate = { add_political_power = 50 } trigger = { has_war = yes } }",
        Context::Data,
    );
    let effect = find_in(&file, "add_political_power").expect("effect");
    assert_eq!(effect.call, CallKind::Effect);
    assert_eq!(effect.context, Context::Effect);

    let trigger = find_in(&file, "has_war").expect("trigger");
    assert_eq!(trigger.call, CallKind::Trigger);
    assert_eq!(trigger.context, Context::Trigger);
}

#[test]
fn definition_containers_are_not_calls() {
    let Some(schema) = schema() else {
        return;
    };
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(&schema, &effects, &triggers);
    let text = "country_event = { id = test.1 }";
    let parse = parse_pdx(text.as_bytes());
    let source = SourceFile::cast(parse.syntax()).expect("source");
    let data_starts: HashSet<u32> = source
        .elements()
        .map(|element| u32::from(element.text_range().start()))
        .collect();
    let file = lower_with(&lowerer, text, Context::Data, &data_starts);
    let statement = find_in(&file, "country_event").expect("event");
    assert_eq!(statement.call, CallKind::Unknown);
}

#[test]
fn iterator_pushes_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "focus = { completion_reward = { every_owned_state = { add_extra_state_shared_building_slots = 1 } } }",
        Context::Data,
    );
    let effect = find_in(&file, "add_extra_state_shared_building_slots").expect("effect");
    assert_eq!(effect.context, Context::Effect);
    assert_eq!(effect.scope, Scope::known("state"));
}

#[test]
fn trigger_iterators_push_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 trigger = { any_owned_state = { is_core_of = FIN } } }",
        Context::Data,
    );
    let trigger = find_in(&file, "is_core_of").expect("trigger");
    assert_eq!(trigger.call, CallKind::Trigger);
    assert_eq!(trigger.scope, Scope::known("state"));

    // Open (`any`) and brace-list annotations never invent one concrete scope.
    for opened in ["any_army_leader", "any_unit_leader"] {
        let text = format!(
            "country_event = {{ id = x.1 trigger = {{ {opened} = {{ is_core_of = FIN }} }} }}"
        );
        let file = lower(&schema, &text, Context::Data);
        let trigger = find_in(&file, "is_core_of").expect("trigger");
        assert_eq!(trigger.scope, Scope::unknown(), "{opened}");
    }
}

#[test]
fn options_are_effect_context() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 option = { name = x.1.a add_political_power = 5 } }",
        Context::Data,
    );
    let effect = find_in(&file, "add_political_power").expect("effect");
    assert_eq!(effect.context, Context::Effect);
}

#[test]
fn scripted_effect_classification() {
    let Some(schema) = schema() else {
        return;
    };
    let effects: HashSet<Name> = HashSet::from([Name::new("my_scripted_effect")]);
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(&schema, &effects, &triggers);
    assert_eq!(
        lowerer.classify("my_scripted_effect", Context::Effect),
        CallKind::ScriptedEffect
    );
    assert_eq!(
        lowerer.classify("definitely_not_a_thing", Context::Effect),
        CallKind::Unknown
    );
}

#[test]
fn random_list_weights_are_not_state_scopes() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 immediate = { random_list = { 20 = { add_political_power = 5 } } } }",
        Context::Data,
    );
    let effect = find_in(&file, "add_political_power").expect("effect");
    assert_ne!(effect.scope, Scope::known("state"));
}

#[test]
fn variable_random_list_weights_are_data() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 immediate = { random_list = { chance_var = { 100 = { add_political_power = 5 } } } } }",
        Context::Data,
    );
    let weight = find_in(&file, "chance_var").expect("weight");
    assert_eq!(weight.context, Context::Data);
}

#[test]
fn lowercase_scope_keywords_are_recognized() {
    assert!(is_scope_keyword("from"));
    assert!(is_scope_keyword("from.ROOT"));
    assert!(is_scope_keyword("capital_scope.controller"));
    assert!(is_scope_keyword("event_target:some_target"));
    assert!(is_scope_keyword("prevprev"));
    assert!(is_scope_keyword("PREVPREVPREV"));
    assert!(!is_scope_keyword("ordinary_key"));
}

#[test]
fn scope_for_block_key_maps_literals() {
    assert_eq!(scope_for_block_key("870"), Some(Scope::known("state")));
    assert_eq!(scope_for_block_key("GER"), Some(Scope::known("country")));
    assert_eq!(
        scope_for_block_key("country"),
        Some(Scope::known("country"))
    );
    assert_eq!(
        scope_for_block_key("unit_leader"),
        Some(Scope::known("unit_leader"))
    );
    assert_eq!(scope_for_block_key("random"), None);
}

#[test]
fn known_definition_ids_push_scopes() {
    let Some(schema) = schema() else {
        return;
    };
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let mut blocks: HashMap<Name, Scope> = HashMap::new();
    blocks.insert(Name::new("MY_CHARACTER"), Scope::known("character"));
    let lowerer = Lowerer::new(&schema, &effects, &triggers).with_scope_blocks(&blocks);
    let text =
        "country_event = { id = x.1 trigger = { MY_CHARACTER = { is_hired_as_advisor = yes } } }";
    let file = lower_with(&lowerer, text, Context::Data, &HashSet::new());
    let trigger = find_in(&file, "is_hired_as_advisor").expect("trigger");
    assert_eq!(trigger.scope, Scope::known("character"));
}

#[test]
fn numeric_state_scope_blocks_push_state() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 trigger = { OR = { 127 = { NOT = { is_fully_controlled_by = ENG } } } } }",
        Context::Data,
    );
    let trigger = find_in(&file, "is_fully_controlled_by").expect("trigger");
    assert_eq!(trigger.scope, Scope::known("state"));
}

#[test]
fn atom_cleaning_strips_pdx_comments() {
    assert_eq!(clean_atom(" # Northumberland\n 131").as_str(), "131");
    assert_eq!(clean_atom("131 # Northumberland").as_str(), "131");
    assert_eq!(clean_atom("\"quoted text\"").as_str(), "quoted text");
}

#[test]
fn block_helpers_expose_direct_statements() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 immediate = { add_political_power = 5 } }",
        Context::Data,
    );
    let event = file.statement("country_event").expect("event");
    let block = event.block_id().expect("event block");
    let arena = file.arena();
    assert!(arena.field(block, "immediate").is_some());
    assert_eq!(arena.statements(block).count(), 2);
    assert_eq!(
        arena.field_atom(block, "id").map(|atom| atom.as_str()),
        Some("x.1")
    );
}

#[test]
fn statements_carry_spans_operators_and_quoted_atoms() {
    let schema = Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    });
    let text = "event = { id = x.1 title = \"quoted text\" has_stability > 0.5 has_war != yes }";
    let file = lower(&schema, text, Context::Data);
    let title = find_in(&file, "title").expect("title");
    let HirValue::Atom(atom) = &title.value else {
        panic!("expected atom");
    };
    assert_eq!(atom.as_str(), "quoted text");
    assert!(atom.is_quoted());
    // The value node span starts at the trivia preceding the token, like the syntax facade.
    assert_eq!(text[atom.span().to_usize_range()].trim(), "\"quoted text\"");

    let greater = find_in(&file, "has_stability").expect("greater");
    assert_eq!(greater.operator, Some(Operator::Greater));
    assert!(greater.operator.is_some_and(Operator::is_comparison));
    let not_equals = find_in(&file, "has_war").expect("not equals");
    assert_eq!(not_equals.operator, Some(Operator::NotEquals));
    let id = find_in(&file, "id").expect("id");
    assert_eq!(id.operator, Some(Operator::Assign));
    assert_eq!(&text[id.span.to_usize_range()], " id = x.1");
    assert_eq!(id.start(), id.span.start());
}

#[test]
fn focus_context_marks_focus_definitions_and_descendants() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "focus = { id = A relative_position_id = A completion_reward = { add_political_power = 1 } }",
        Context::Data,
    );
    assert!(find_in(&file, "focus").expect("focus").focus_context);
    assert!(
        find_in(&file, "relative_position_id")
            .expect("relative position")
            .focus_context
    );
    assert!(
        find_in(&file, "add_political_power")
            .expect("reward")
            .focus_context
    );

    let event = lower(
        &schema,
        "country_event = { id = x.1 immediate = { add_political_power = 1 } }",
        Context::Data,
    );
    assert!(
        !find_in(&event, "add_political_power")
            .expect("event reward")
            .focus_context
    );
}

#[test]
fn parent_links_connect_blocks_and_statements() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 immediate = { add_political_power = 5 } }",
        Context::Data,
    );
    let arena = file.arena();
    assert!(!file.roots().is_empty());
    for &root in file.roots() {
        assert_eq!(arena.parent(root), None);
    }
    let event = file.statement("country_event").expect("event");
    let event_id = file
        .roots()
        .iter()
        .copied()
        .find(|id| {
            arena
                .statement(*id)
                .is_some_and(|statement| statement.key == "country_event")
        })
        .expect("event root");
    assert_eq!(arena.parent(event_id), None);
    let event_block = event.block_id().expect("event block");
    assert_eq!(arena.parent(event_block), Some(event_id));
    for &item in arena.items(event_block) {
        assert_eq!(arena.parent(item), Some(event_block));
    }
    assert_eq!(arena.items(event_block).len(), 2);
}

#[test]
fn walk_visits_every_arena_node() {
    let Some(schema) = schema() else {
        return;
    };
    let file = lower(
        &schema,
        "country_event = { id = x.1 immediate = { add_political_power = 5 has_war = yes } }",
        Context::Data,
    );
    let mut visited = 0_usize;
    file.walk(|_id, _node| visited = visited.saturating_add(1));
    assert_eq!(visited, file.arena().len());
}

#[test]
fn atom_node_helpers_expose_bare_values() {
    let schema = Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    });
    let file = lower(&schema, "list = { first second }", Context::Data);
    let list = file.statement("list").expect("list");
    let block = list.block_id().expect("list block");
    let atoms: Vec<&str> = file
        .arena()
        .atoms(block)
        .map(tpd_hir::AtomValue::as_str)
        .collect();
    assert_eq!(atoms, vec!["first", "second"]);
}
