//! Project resolution over synthetic projects.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{FlagKind, RefKind, resolve_project, resolve_project_filtered};
use tpd_span::Name;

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

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write");
}

fn fake_project(files: &[(&str, &str)]) -> (Project, tempfile::TempDir, tempfile::TempDir) {
    let game = tempfile::tempdir().expect("game");
    fs::create_dir_all(game.path().join("common")).expect("common");
    fs::create_dir_all(game.path().join("events")).expect("events");
    write(
        &game.path().join("launcher-settings.json"),
        r#"{ "rawVersion": "1.20.0.0" }"#,
    );
    for (relative, contents) in files {
        write(&game.path().join(relative), contents);
    }
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.path().to_path_buf()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, game, documents)
}

fn resolve(schema: &Schema, project: &Project) -> tpd_resolve::ResolvedProject {
    let index = build_index(project, schema).expect("index");
    resolve_project(project, schema, &index).expect("resolve")
}

fn fixture_files() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "common/national_focus/test.txt",
            "focus_tree = {\n id = tree\n focus = {\n  id = FOCUS_A\n  available = { has_completed_focus = FOCUS_B }\n  relative_position_id = FOCUS_B\n  completion_reward = { add_political_power = 50 }\n }\n}\n",
        ),
        (
            "common/ideas/test.txt",
            "ideas = {\n country = {\n  IDEA_A = { }\n }\n}\n",
        ),
        (
            "events/test.txt",
            "country_event = {\n id = test.1\n immediate = { add_ideas = IDEA_A }\n option = { name = test.1.a country_event = { id = test.999 } }\n}\n",
        ),
        (
            "common/scripted_effects/test.txt",
            "my_effect = { add_political_power = 10 definitely_not_an_effect = yes }\n",
        ),
        (
            "common/scripted_triggers/test.txt",
            "my_trigger = { has_war = yes }\n",
        ),
    ]
}

#[test]
fn resolves_fixture_project() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&fixture_files());
    let resolved = resolve(&schema, &project);

    assert!(resolved.stats.files_parsed >= 5);
    let unknown = resolved.unknown_by_name();
    assert_eq!(
        unknown.first().map(|(name, _)| *name),
        Some("definitely_not_an_effect"),
        "{unknown:?}"
    );

    assert!(resolved.references.iter().any(|reference| {
        reference.kind == RefKind::Type(Name::new("focus"))
            && reference.target.as_str() == "FOCUS_B"
    }));
    assert!(resolved.references.iter().any(|reference| {
        reference.kind == RefKind::Type(Name::new("idea")) && reference.target.as_str() == "IDEA_A"
    }));
    assert!(resolved.references.iter().any(|reference| {
        reference.kind == RefKind::Type(Name::new("event"))
            && reference.target.as_str() == "test.999"
    }));

    let focus = resolved
        .focus_nodes
        .iter()
        .find(|node| node.id.as_str() == "FOCUS_A")
        .expect("focus node");
    assert_eq!(focus.tree_id.as_ref().map(Name::as_str), Some("tree"));

    let definition = resolved
        .definition_conditions
        .iter()
        .find(|definition| definition.name.as_str() == "FOCUS_A")
        .expect("definition condition");
    assert!(definition.condition.is_unconditional());
}

#[test]
fn tracks_guard_conditions_for_focus_trees() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/game_rules/rules.txt",
            "TEST_focus_tree_selection = {\n name = \"TEST_FOCUS_TREE_SELECTION\"\n default = { name = A }\n option = { name = A }\n option = { name = B }\n}\n",
        ),
        (
            "common/national_focus/tree_a.txt",
            "focus_tree = {\n id = tree_a\n focus = {\n  id = FA\n  completion_reward = { add_political_power = 5 }\n }\n}\n",
        ),
        (
            "common/national_focus/tree_b.txt",
            "focus_tree = {\n id = tree_b\n focus = {\n  id = FB\n  available = { has_completed_focus = FA }\n  completion_reward = { complete_national_focus = FA }\n }\n}\n",
        ),
        (
            "common/on_actions/00_test.txt",
            "on_actions = {\n on_startup = {\n  effect = {\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = A } }\n    load_focus_tree = tree_a\n    complete_national_focus = FA\n   }\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = B } }\n    load_focus_tree = tree_b\n   }\n  }\n }\n}\n",
        ),
        ("events/test.txt", "add_namespace = test\n"),
    ]);
    let resolved = resolve(&schema, &project);

    let fa = resolved
        .definition_conditions
        .iter()
        .find(|definition| definition.name.as_str() == "FA")
        .expect("FA availability");
    assert_eq!(fa.condition.alternatives.len(), 1);
    assert!(fa.condition.alternatives[0].literals.iter().any(|literal| {
        matches!(
            literal,
            tpd_project::Literal::Eq { dimension, value }
                if dimension.as_str() == "test_focus_tree_selection" && value.as_str() == "a"
        )
    }));

    let fb = resolved
        .definition_conditions
        .iter()
        .find(|definition| definition.name.as_str() == "FB")
        .expect("FB availability");
    assert!(fb.condition.alternatives[0].literals.iter().any(|literal| {
        matches!(
            literal,
            tpd_project::Literal::Eq { dimension, value }
                if dimension.as_str() == "test_focus_tree_selection" && value.as_str() == "b"
        )
    }));

    let fa_references: Vec<&tpd_resolve::Reference> = resolved
        .references
        .iter()
        .filter(|reference| reference.target.as_str() == "FA")
        .collect();
    assert!(fa_references.iter().any(|reference| {
        reference.condition.literals.iter().any(|literal| {
            matches!(literal, tpd_project::Literal::Eq { value, .. } if value.as_str() == "a")
        })
    }));
    assert!(fa_references.iter().any(|reference| {
        reference.condition.literals.iter().any(|literal| {
            matches!(literal, tpd_project::Literal::Eq { value, .. } if value.as_str() == "b")
        })
    }));
}

#[test]
fn records_only_actual_scripted_calls() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/a.txt",
            "USED_EFFECT = { add_political_power = 1 }\nUNUSED_EFFECT = { add_political_power = 2 }\nUSED_FLAG_EFFECT = { set_country_flag = USED_FLAG }\nUNUSED_FLAG_EFFECT = { set_country_flag = UNUSED_FLAG }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { USED_EFFECT = yes USED_FLAG_EFFECT = yes } trigger = { has_country_flag = USED_FLAG } }\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);

    assert!(resolved.called_scripted.contains("USED_EFFECT"));
    assert!(!resolved.called_scripted.contains("UNUSED_EFFECT"));
    assert!(
        resolved
            .flag_reads
            .iter()
            .any(|(kind, name)| { *kind == FlagKind::Country && name.as_str() == "USED_FLAG" })
    );
    assert!(
        resolved.flag_writes.iter().any(|write| {
            write.name.as_str() == "UNUSED_FLAG" && write.kind == FlagKind::Country
        })
    );
}

#[test]
fn collects_atom_and_block_form_flag_operations() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/flags.txt",
            "set_block_flags = {\n set_country_flag = { flag = BLOCK_COUNTRY value = 1 }\n set_global_flag = { flag = BLOCK_GLOBAL value = 1 }\n set_state_flag = { flag = BLOCK_STATE value = 1 }\n set_character_flag = { flag = BLOCK_CHARACTER value = 1 }\n set_unit_leader_flag = { flag = BLOCK_LEADER value = 1 }\n set_country_flag = ATOM_WRITTEN\n}\n",
        ),
        (
            "events/flags.txt",
            "add_namespace = test\ncountry_event = {\n id = test.1\n trigger = {\n  has_country_flag = block_country\n  has_global_flag = BLOCK_GLOBAL\n  has_state_flag = BLOCK_state\n  has_character_flag = BLOCK_CHARACTER\n  has_unit_leader_flag = BLOCK_LEADER\n  has_country_flag = { flag = ATOM_WRITTEN value = 1 }\n }\n immediate = { set_block_flags = yes }\n}\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);

    let block_writes = [
        (FlagKind::Country, "BLOCK_COUNTRY"),
        (FlagKind::Global, "BLOCK_GLOBAL"),
        (FlagKind::State, "BLOCK_STATE"),
        (FlagKind::Character, "BLOCK_CHARACTER"),
        (FlagKind::UnitLeader, "BLOCK_LEADER"),
    ];
    for (kind, name) in block_writes {
        assert!(
            resolved
                .flag_writes
                .iter()
                .any(|write| write.kind == kind && write.name.as_str() == name),
            "missing block-form write `{name}`: {:?}",
            resolved.flag_writes
        );
    }
    assert!(
        resolved
            .flag_writes
            .iter()
            .any(|write| write.kind == FlagKind::Country && write.name.as_str() == "ATOM_WRITTEN"),
        "{:?}",
        resolved.flag_writes
    );

    let atom_reads = [
        (FlagKind::Country, "block_country"),
        (FlagKind::Global, "BLOCK_GLOBAL"),
        (FlagKind::State, "BLOCK_state"),
        (FlagKind::Character, "BLOCK_CHARACTER"),
        (FlagKind::UnitLeader, "BLOCK_LEADER"),
        (FlagKind::Country, "ATOM_WRITTEN"),
    ];
    for (kind, name) in atom_reads {
        assert!(
            resolved.flag_reads.contains(&(kind, Name::new(name))),
            "missing flag read `{name}`: {:?}",
            resolved.flag_reads
        );
    }
}

#[test]
fn flag_facts_keep_the_script_spelling() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/flags.txt",
            "case_effect = { set_country_flag = sov_old_focus_tree }\n",
        ),
        (
            "events/flags.txt",
            "add_namespace = test\ncountry_event = { id = test.1 trigger = { has_country_flag = SOV_old_focus_tree } }\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);

    assert!(
        resolved.flag_writes.iter().any(|write| {
            write.kind == FlagKind::Country && write.name.as_str() == "sov_old_focus_tree"
        }),
        "flag writes must keep the script spelling: {:?}",
        resolved.flag_writes
    );
    assert!(
        resolved
            .flag_reads
            .iter()
            .any(|(kind, name)| *kind == FlagKind::Country
                && name.as_str() == "SOV_old_focus_tree"),
        "flag reads must keep the script spelling: {:?}",
        resolved.flag_reads
    );
}

fn relative(project: &Project, site: tpd_span::FileSpan) -> String {
    project
        .files()
        .get(site.file)
        .map_or_else(String::new, |file| file.relative.as_str().to_owned())
}

#[test]
fn filtered_resolution_walks_selected_files_only() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&fixture_files());
    let index = build_index(&project, &schema).expect("index");
    let include: HashSet<Name> = HashSet::from([Name::new("events/test.txt")]);
    let resolved =
        resolve_project_filtered(&project, &schema, &index, Some(&include)).expect("resolve");
    assert_eq!(resolved.stats.files_parsed, 1);
    assert!(
        resolved
            .unknown_calls
            .iter()
            .all(|call| relative(&project, call.site) == "events/test.txt")
    );
    assert!(
        resolved
            .references
            .iter()
            .all(|reference| relative(&project, reference.site) == "events/test.txt")
    );
}

#[test]
fn detects_unguarded_dlc_calls() {
    let Some(mut schema) = schema() else {
        return;
    };
    let Some(overloads) = schema.effects.get_mut("add_political_power") else {
        return;
    };
    for overload in overloads.iter_mut() {
        overload.requires_dlc = Some(Name::new("Test DLC"));
    }
    let (project, _game, _documents) = fake_project(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { add_political_power = 5 } }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert_eq!(resolved.dlc_uses.len(), 1, "{:?}", resolved.dlc_uses);
    assert_eq!(resolved.dlc_uses[0].dlc.as_str(), "Test DLC");

    let (guarded, _game, _documents) = fake_project(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 trigger = { has_dlc = \"Test DLC\" } immediate = { add_political_power = 5 } }\n",
    )]);
    let resolved = resolve(&schema, &guarded);
    assert!(resolved.dlc_uses.is_empty(), "{:?}", resolved.dlc_uses);
}

#[test]
fn quoted_display_names_are_not_localisation_references() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/characters/a.txt",
            "characters = {\n TEST_char = { name = \"Display Name\" }\n}\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 title = test.1.t }\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);
    assert!(
        resolved.references.iter().all(|reference| {
            reference.kind != RefKind::Localisation || reference.target.as_str() != "Display Name"
        }),
        "{:?}",
        resolved
            .references
            .iter()
            .filter(|reference| reference.kind == RefKind::Localisation)
            .collect::<Vec<_>>()
    );
    assert!(
        resolved
            .references
            .iter()
            .any(|reference| reference.kind == RefKind::Localisation
                && reference.target.as_str() == "test.1.t")
    );
}

#[test]
fn focus_fields_outside_focus_definitions_are_not_focus_refs() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/military_industrial_organization/organizations/x.txt",
        "TEST_mio = {\n trait = {\n  relative_position_id = generic_mio_trait_x\n }\n}\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        resolved.references.iter().all(|reference| {
            reference.kind != RefKind::Type(Name::new("focus"))
                || reference.target.as_str() != "generic_mio_trait_x"
        }),
        "{:?}",
        resolved
            .references
            .iter()
            .filter(|reference| reference.kind == RefKind::Type(Name::new("focus")))
            .collect::<Vec<_>>()
    );
}

#[test]
fn aggregates_guard_insensitive_references_across_conditions() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/ideas/test.txt",
            "ideas = {\n country = {\n  IDEA_X = { }\n }\n}\n",
        ),
        (
            "common/decisions/a.txt",
            "test_category = {\n DEC_A = {\n  available = {\n   has_game_rule = { rule = TEST_rule option = A }\n   has_idea = IDEA_X\n  }\n  complete_effect = { add_political_power = 1 }\n }\n DEC_B = {\n  available = {\n   has_game_rule = { rule = TEST_rule option = B }\n   has_idea = IDEA_X\n  }\n  complete_effect = { add_political_power = 1 }\n }\n}\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);
    // Non-variant references aggregate by kind and target across guards: `has_idea` is only
    // asked to exist, so the two guarded occurrences are one row with count 2.
    let idea = Name::new("idea");
    let references: Vec<&tpd_resolve::Reference> = resolved
        .references
        .iter()
        .filter(|reference| {
            reference.kind == RefKind::Type(idea.clone()) && reference.target.as_str() == "IDEA_X"
        })
        .collect();
    assert_eq!(references.len(), 1, "{references:?}");
    assert_eq!(references[0].count, 2);
}

/// A plan's inline `ai_strategy` block uses the `type[ai_strategy]` rule when the older
/// `alias[effect:ai_strategy]` call shape only declares the legacy field set. The type rule
/// carries `alias_name[ai_strategy_rule]`, so new fields such as `target`/`priority` are
/// declared, not unknown.
#[test]
fn inline_ai_strategy_blocks_use_the_type_rule() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/ai_strategy_plans/TEST_plan.txt",
        "TEST_plan = {\n name = TEST_plan\n ai_strategy = {\n  type = conquest\n  target = ENG\n  priority = 10\n }\n}\n",
    )]);
    let resolved = resolve(&schema, &project);
    let unknown: Vec<(&str, &str)> = resolved
        .value_issues
        .iter()
        .filter(|issue| issue.name.as_str() == "ai_strategy")
        .map(|issue| (issue.field.as_str(), issue.actual.as_str()))
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}

/// Localisation references in a definition effect block are still collected: the field is
/// data even though the surrounding block runs effects.
#[test]
fn definition_effect_blocks_collect_data_references() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/test.txt",
        "focus_tree = {\n id = tree\n focus = {\n  id = TEST_focus\n  x = 0\n  y = 0\n  cost = 10\n  completion_reward = { custom_effect_tooltip = TEST_TT_KEY }\n }\n}\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        resolved.references.iter().any(|reference| {
            reference.kind == RefKind::Localisation && reference.target.as_str() == "TEST_TT_KEY"
        }),
        "missing localisation reference for TEST_TT_KEY: {:?}",
        resolved
            .references
            .iter()
            .filter(|reference| reference.kind == RefKind::Localisation)
            .map(|reference| reference.target.as_str())
            .collect::<Vec<_>>()
    );
}
