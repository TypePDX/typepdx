//! Focused tests for the migration onto the typed `SchemaIndex` (scope sets, atom rules).
//!
//! Each test pins one behaviour the string-based implementation produced, so a regression in
//! the bitset or `AtomRule` path shows up as a different fact set.

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{RefKind, ResolvedProject, resolve_project};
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

fn resolve(schema: &Schema, project: &Project) -> ResolvedProject {
    let index = build_index(project, schema).expect("index");
    resolve_project(project, schema, &index).expect("resolve")
}

fn names(names: &[Name]) -> Vec<&str> {
    names.iter().map(Name::as_str).collect()
}

#[test]
fn scope_checks_use_schema_scope_sets() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "events/a.txt",
        "add_namespace = test\n\
         country_event = {\n\
          id = test.1\n\
          immediate = {\n\
           country = { add_political_power = 5 }\n\
           state = { add_political_power = 5 add_political_power = 6 }\n\
           state = { add_manpower = 5 }\n\
           faction = { add_manpower = 5 }\n\
           state = { delete_unit = { division_template = x } }\n\
          }\n\
          }\n",
    )]);
    let resolved = resolve(&schema, &project);

    let violations: Vec<(&str, &str, Vec<&str>, usize)> = resolved
        .scope_violations
        .iter()
        .map(|violation| {
            (
                violation.name.as_str(),
                violation.scope.as_str(),
                names(&violation.accepted_scopes),
                violation.count,
            )
        })
        .collect();

    // `add_political_power` is declared for country only; the country block is accepted and
    // the two statements in the state block collapse into one violation with count 2.
    assert!(
        violations.contains(&("add_political_power", "state", vec!["country"], 2)),
        "{violations:?}"
    );
    // `add_manpower` accepts the `{ state country }` union, so state is fine but air is
    // not; character is accepted through the scope hierarchy (`character` is a sub-scope of
    // `country`); the accepted-name list stays sorted.
    assert!(
        violations.contains(&("add_manpower", "faction", vec!["country", "state"], 1)),
        "{violations:?}"
    );
    assert!(
        violations
            .iter()
            .all(|(name, scope, _, _)| !(*name == "add_manpower" && *scope == "character")),
        "{violations:?}"
    );
    // An uppercase schema annotation (`## scope = { COUNTRY }`) still compares lowercased.
    assert!(
        violations.contains(&("delete_unit", "state", vec!["country"], 1)),
        "{violations:?}"
    );
    assert!(
        violations
            .iter()
            .all(|(name, scope, _, _)| !(*name == "add_political_power" && *scope == "country")),
        "{violations:?}"
    );
}

#[test]
fn scope_checks_keep_any_overloads_universal() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "events/a.txt",
        "add_namespace = test\n\
         country_event = {\n\
          id = test.1\n\
          immediate = {\n\
           state = { custom_effect_tooltip = SOME_KEY }\n\
           character = { hidden_effect = { add_political_power = 1 } }\n\
          }\n\
          }\n",
    )]);
    let resolved = resolve(&schema, &project);
    // Both called effects have an `## scope = any` overload, so no scope violation is
    // produced even though the enclosing scope is state/character.
    let names: Vec<&str> = resolved
        .scope_violations
        .iter()
        .map(|violation| violation.name.as_str())
        .collect();
    assert!(
        !names.contains(&"custom_effect_tooltip") && !names.contains(&"hidden_effect"),
        "{:?}",
        resolved.scope_violations
    );
}

#[test]
fn shape_rules_classify_typed_references() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  IDEA_A = { }\n }\n}\n",
        ),
        ("history/states/1.txt", "state = { id = 42 }\n"),
        (
            "common/country_tags/tags.txt",
            "GER = \"countries/GER.txt\"\n",
        ),
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n STATE_NAME_KEY:0 \"text\"\n",
        ),
        (
            "interface/icons.gfx",
            "spriteTypes = {\n spriteType = {\n  name = GFX_portrait\n  texturefile = \"gfx/portrait.dds\"\n }\n}\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\n\
             country_event = {\n\
              id = test.1\n\
              trigger = { has_dlc = \"Test DLC\" }\n\
              immediate = {\n\
               country = {\n\
                add_ideas = IDEA_A\n\
                add_state_core = 42\n\
                add_political_power = var:power\n\
                release = GER\n\
               }\n\
               state = { set_state_name = STATE_NAME_KEY set_state_name = \"STATE_DISPLAY_NAME\" }\n\
               character = { set_character_name = GFX_portrait }\n\
              }\n\
             }\n",
        ),
    ]);
    let resolved = resolve(&schema, &project);
    let references: Vec<(&str, &str)> = resolved
        .references
        .iter()
        .map(|reference| (reference.kind.label(), reference.target.as_str()))
        .collect();
    let has = |kind: &RefKind, target: &str| {
        resolved
            .references
            .iter()
            .any(|reference| reference.kind == *kind && reference.target.as_str() == target)
    };

    // `<idea>` content reference (also backed by the extracted definition).
    assert!(
        has(&RefKind::Type(Name::new("idea")), "IDEA_A"),
        "{references:?}"
    );
    // `<state>` content reference plus the `scope[state]` numeric id from the other overload.
    assert!(
        has(&RefKind::Type(Name::new("state")), "42"),
        "{references:?}"
    );
    assert!(has(&RefKind::StateId, "42"), "{references:?}");
    // `variable_field` only references `var:`/`temp_var:` atoms.
    assert!(has(&RefKind::Variable, "var:power"), "{references:?}");
    // `scope[country]` yields the country tag file family; `enum[country_tags]` an enum ref.
    assert!(
        has(&RefKind::Type(Name::new("country_tag_file")), "GER"),
        "{references:?}"
    );
    assert!(
        has(&RefKind::Enum(Name::new("country_tags")), "GER"),
        "{references:?}"
    );
    // `localisation_inline` produces a loc ref for a bare atom and suppresses a quoted one.
    assert!(
        has(&RefKind::Localisation, "STATE_NAME_KEY"),
        "{references:?}"
    );
    assert!(
        !has(&RefKind::Localisation, "STATE_DISPLAY_NAME"),
        "{references:?}"
    );
    // `<spriteType>` classifies as a `GFX_` sprite reference.
    assert!(has(&RefKind::Gfx, "GFX_portrait"), "{references:?}");
    // `enum[dlc]` is a typed enum reference.
    assert!(
        has(&RefKind::Enum(Name::new("dlc")), "Test DLC"),
        "{references:?}"
    );
    // A scalar rule such as `<decision.non_targeted>`'s family stays a content reference,
    // while plain atoms (`variable_field` with a number) add nothing.
    assert!(
        !resolved
            .references
            .iter()
            .any(|reference| reference.target.as_str() == "42" && reference.kind == RefKind::Gfx),
        "{references:?}"
    );
}
