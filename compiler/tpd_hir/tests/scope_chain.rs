//! Scope-chain resolution for `ROOT`/`PREV`/`FROM` blocks.
//!
//! The snippets are small fake files lowered against the pinned CWTools config; no game
//! installation is needed. The parent chain is set up with literal scopes (`SOV`, `state`,
//! `character`, ...) and iterator blocks whose `## push_scope` the schema records.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_hir::{
    Context, HirArena, HirFile, HirId, HirNode, HirStatement, Lowerer, Scope, ScopeShape,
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

/// Lowers `text` with a lowerer that knows no scripted functions.
fn lower(schema: &Schema, text: &str, root: Context) -> HirFile {
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(schema, &effects, &triggers);
    lower_with(&lowerer, text, root)
}

/// Lowers `text` with a known file root scope, which is what `ROOT` resolves to.
fn lower_rooted(schema: &Schema, text: &str, root: Context, root_scope: Scope) -> HirFile {
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(schema, &effects, &triggers).with_root_scope(root_scope);
    lower_with(&lowerer, text, root)
}

fn lower_with(lowerer: &Lowerer<'_>, text: &str, root: Context) -> HirFile {
    let parse = parse_pdx(text.as_bytes());
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let source = SourceFile::cast(parse.syntax()).expect("source file");
    lowerer.lower_source(&source, root, &HashSet::new())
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

/// Lowered scope of `key`'s statement; the key must be unique enough for the snippet.
fn scope_of(file: &HirFile, key: &str) -> Scope {
    find_in(file, key)
        .unwrap_or_else(|| panic!("missing statement `{key}`"))
        .scope
        .clone()
}

/// Lowered scope of the block the `key` statement owns.
fn block_scope_of(file: &HirFile, key: &str) -> Scope {
    let statement = find_in(file, key).unwrap_or_else(|| panic!("missing statement `{key}`"));
    let block = statement
        .block_id()
        .unwrap_or_else(|| panic!("`{key}` has no block"));
    file.arena()
        .block(block)
        .unwrap_or_else(|| panic!("`{key}` block is missing"))
        .scope
        .clone()
}

#[test]
fn predecessor_resolves_to_the_enclosing_scope() {
    let Some(schema) = schema() else {
        return;
    };
    // The R56 pattern: inside `any_owned_state` the state scope is pushed from the country
    // scope, so `PREV` is the country; `has_full_control_of_state` is a country trigger and
    // must not be checked in state scope.
    let text = "country_event = { id = test.1 trigger = { SOV = { any_owned_state = { \
                PREV = { has_full_control_of_state = PREV } } } } }";
    let file = lower(&schema, text, Context::Data);
    assert_eq!(block_scope_of(&file, "PREV"), Scope::known("country"));
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("country")
    );
}

#[test]
fn nested_predecessor_keywords_walk_the_chain() {
    let Some(schema) = schema() else {
        return;
    };
    // Chain: unknown file root -> country -> state -> character.
    let prev = "country_event = { id = test.1 immediate = { SOV = { every_owned_state = { \
                character = { PREV = { has_full_control_of_state = yes } } } } } }";
    let file = lower(&schema, prev, Context::Data);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("state")
    );

    let prevprev = "country_event = { id = test.1 immediate = { SOV = { every_owned_state = { \
                    character = { PREVPREV = { has_full_control_of_state = yes } } } } } }";
    let file = lower(&schema, prevprev, Context::Data);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("country")
    );

    // The file root is supplied by the caller, so the third and fourth links resolve too.
    // Chain: country -> state -> character -> faction -> country (inner literal block).
    let deep = "country_event = { id = test.1 immediate = { state = { character = { faction = { \
                country = { \
                PREVPREVPREV = { has_full_control_of_state = yes } \
                PREVPREVPREVPREV = { is_ai = yes } } } } } } }";
    let file = lower_rooted(&schema, deep, Context::Data, Scope::known("country"));
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("state")
    );
    assert_eq!(scope_of(&file, "is_ai"), Scope::known("country"));
}

#[test]
fn this_keeps_the_current_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let text = "SOV = { any_owned_state = { THIS = { is_core_of = FIN } } }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(scope_of(&file, "is_core_of"), Scope::known("state"));
}

#[test]
fn root_resolves_to_the_file_root_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let text = "country_event = { id = test.1 trigger = { SOV = { any_owned_state = { \
                ROOT = { has_full_control_of_state = yes } } } } }";

    // Without a caller-supplied root the execution scope is unknown: `ROOT` must not fall
    // back to the current (state) scope.
    let file = lower(&schema, text, Context::Data);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::unknown()
    );

    let file = lower_rooted(&schema, text, Context::Data, Scope::known("country"));
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("country")
    );
}

#[test]
fn from_uses_the_enclosing_scope_and_stays_unknown_at_the_root() {
    let Some(schema) = schema() else {
        return;
    };
    // `FROM` is the scope the execution was entered from; lowering has no static record of
    // it, so the enclosing scope is the only candidate and is used like `PREV`.
    let text = "country_event = { id = test.1 immediate = { SOV = { every_owned_state = { \
                FROM = { remove_state_core = PREV } } } } }";
    let file = lower(&schema, text, Context::Data);
    assert_eq!(block_scope_of(&file, "FROM"), Scope::known("country"));
    assert_eq!(
        scope_of(&file, "remove_state_core"),
        Scope::known("country")
    );

    // At the file root there is no enclosing scope to use, so `FROM` stays unknown.
    let text = "country_event = { id = test.1 trigger = { FROM = { \
                has_full_control_of_state = yes } } }";
    let file = lower(&schema, text, Context::Data);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::unknown()
    );
}

#[test]
fn unknown_scopes_stay_unknown() {
    let Some(schema) = schema() else {
        return;
    };
    // An iterator annotated `## push_scope = any` pushes an unknown scope; its `PREV` is
    // again unknown and must not resolve to a guessed concrete scope.
    let text = "any_army_leader = { PREV = { has_full_control_of_state = yes } }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::unknown()
    );

    // `PREV` past the file root has no target at all.
    let text = "PREV = { has_full_control_of_state = yes }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::unknown()
    );

    // A scope keyword the chain does not model (`OWNER`) detaches the chain: its contents
    // and `PREV` inside it stay unknown instead of resolving to the enclosing scope.
    let text = "SOV = { OWNER = { has_full_control_of_state = yes } }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::unknown()
    );
    let text = "SOV = { any_owned_state = { OWNER = { PREV = { is_ai = yes } } } }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(scope_of(&file, "is_ai"), Scope::unknown());

    // An unknown *current* scope does not hide a known enclosing scope from `PREV`.
    let text = "SOV = { any_army_leader = { PREV = { has_full_control_of_state = yes } } }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(
        scope_of(&file, "has_full_control_of_state"),
        Scope::known("country")
    );
}

#[test]
fn sibling_blocks_do_not_leak_scope() {
    let Some(schema) = schema() else {
        return;
    };
    // A pushed scope ends with its block; the next sibling still runs in the country scope.
    let text = "SOV = { any_owned_state = { is_core_of = FIN } is_ai = yes }";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(scope_of(&file, "is_core_of"), Scope::known("state"));
    assert_eq!(scope_of(&file, "is_ai"), Scope::known("country"));
}

#[test]
fn field_push_scope_opens_the_declared_scope() {
    let Some(schema) = schema() else {
        return;
    };
    // `states_filter` is annotated `## push_scope = any` in the pinned config: the field's
    // block runs in an open scope, so state triggers inside it are not reported against the
    // enclosing country scope.
    let text =
        "every_country = {\n start_civil_war = {\n  states_filter = { is_capital = no }\n }\n}";
    let file = lower(&schema, text, Context::Effect);
    assert_eq!(scope_of(&file, "is_capital"), Scope::unknown());
}

#[test]
fn definition_type_scope_annotations_apply_to_the_body() {
    let Some(schema) = schema() else {
        return;
    };
    let effects: HashSet<Name> = HashSet::new();
    let triggers: HashSet<Name> = HashSet::new();
    let lowerer = Lowerer::new(&schema, &effects, &triggers);
    // `visible` on a character role is annotated
    // `## replace_scope = { this = character root = country }` in the pinned config; its
    // `THIS` block runs in character scope and its `ROOT` block in country scope.
    let parse = parse_pdx(
        b"TEST_char = {\n name = TEST_char\n corps_commander = {\n  skill = 3\n  visible = {\n   THIS = { has_character_flag = TEST_FLAG }\n   ROOT = { has_government = neutrality }\n  }\n }\n}",
    );
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let source = SourceFile::cast(parse.syntax()).expect("source file");
    let type_def = schema.types.get("character").expect("character type");
    let mut shape = ScopeShape::from_rule(&type_def.rule);
    for subtype in &type_def.subtypes {
        shape.merge(ScopeShape::from_rule(&subtype.rule));
    }
    let starts: HashSet<u32> = HashSet::from([0]);
    let mut shapes = HashMap::new();
    shapes.insert(0_u32, shape);
    let file = lowerer.lower_source_with_scope_shapes(&source, Context::Data, &starts, &shapes);
    assert_eq!(
        scope_of(&file, "has_character_flag"),
        Scope::known("character")
    );
    assert_eq!(scope_of(&file, "has_government"), Scope::known("country"));
}

#[test]
fn prefix_scope_opens_the_declared_scope() {
    let Some(schema) = schema() else {
        return;
    };
    // `mio:<id>` is a config link with `output_scope = military_industrial_organization`.
    let text = "mio:SOV_test_organization = { add_mio_size = 3 }";
    let file = lower(&schema, text, Context::Effect);
    assert_eq!(
        scope_of(&file, "add_mio_size"),
        Scope::known("military_industrial_organization")
    );
}

#[test]
fn collection_operators_limit_runs_in_the_element_scope() {
    let Some(schema) = schema() else {
        return;
    };
    // `input = game:all_states` means the anonymous collection's `operators.limit` runs in
    // state scope, so state triggers inside it are checked there.
    let text = "collection_size = {\n input = {\n  input = game:all_states\n  operators = {\n   limit = { is_owned_by = JAP }\n  }\n }\n value > 3\n}";
    let file = lower(&schema, text, Context::Trigger);
    assert_eq!(scope_of(&file, "is_owned_by"), Scope::known("state"));
}
