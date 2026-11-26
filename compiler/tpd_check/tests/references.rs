//! Reference target checks over synthetic projects.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, Code, check};
use tpd_config::{CwtDatabase, Provenance, generate};
use tpd_index::build as build_index;
use tpd_project::Clause;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{RefKind, Reference, ResolvedProject};
use tpd_span::{FileSpan, Name, Span};

/// Diagnostic site for a project-relative file.
fn site(project: &Project, relative: &str) -> FileSpan {
    let id = project
        .files()
        .id(relative)
        .unwrap_or_else(|| panic!("missing file `{relative}`"));
    FileSpan::new(id, Span::new(0, 1))
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write");
}

fn fake_game(files: &[(&str, &str)]) -> tempfile::TempDir {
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
    game
}

fn load(game: &Path) -> (Project, tempfile::TempDir) {
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.to_path_buf()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, documents)
}

/// State positions take numeric ids; everything else the script writes there (variables,
/// event targets, dotted scope expressions, `^` array indices) is resolved at run time and
/// must not be reported. Dotted event and localisation ids stay statically checkable.
#[test]
fn dynamic_reference_targets_are_skipped_but_numeric_state_ids_are_checked() {
    let config = "\
types = {
 type[state] = {
  path = \"game/history/states\"
  name_field = \"id\"
 }
 type[event] = {
  path = \"game/events\"
  name_field = \"id\"
 }
}
";
    let database = CwtDatabase::from_sources(&[(Name::new("dynamic.cwt"), config.as_bytes())])
        .expect("database");
    let schema = generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    );
    let game = fake_game(&[
        (
            "history/states/1.txt",
            "state = { id = 1 name = \"STATE_1\" }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = probe\ncountry_event = { id = probe.1 }\n",
        ),
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n probe.1.title:0 \"T\"\n",
        ),
    ]);
    let (project, _documents) = load(game.path());
    let index = build_index(&project, &schema).expect("index");
    let mut resolved = ResolvedProject::default();
    let reference = |kind: RefKind, target: &str| Reference {
        kind,
        target: Name::new(target),
        condition: Clause::default(),
        site: site(&project, "events/a.txt"),
        count: 1,
    };
    let state = || RefKind::Type(Name::new("state"));
    let dynamic = [
        "NOR.NOR_mobile_government_hq",
        "GER.ger_revolution_origin",
        "CHI.mio_locations^8",
        "ITA_mafia_epicenter_state",
        "POL_colony_purchase",
    ];
    for target in dynamic {
        resolved.references.push(reference(state(), target));
    }
    resolved
        .references
        .push(reference(RefKind::StateId, "NOT_A_STATE_ID"));
    // Defined numeric ids pass, undefined numeric ids stay reported through both kinds.
    resolved.references.push(reference(state(), "1"));
    resolved.references.push(reference(state(), "7535"));
    resolved
        .references
        .push(reference(RefKind::StateId, "9910198"));
    resolved.references.push(reference(state(), "1336"));
    resolved
        .references
        .push(reference(RefKind::Type(Name::new("event")), "probe.99"));
    resolved
        .references
        .push(reference(RefKind::Localisation, "MISSING.KEY"));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    let messages: Vec<&str> = report
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                diagnostic.code,
                Some(Code::UndefinedReference | Code::UndefinedLocalisation)
            )
        })
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    for target in dynamic {
        assert!(
            !messages.iter().any(|message| message.contains(target)),
            "{target}: {messages:?}"
        );
    }
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("NOT_A_STATE_ID")),
        "{messages:?}"
    );
    assert!(
        !messages.iter().any(|message| message.contains("`1`")),
        "{messages:?}"
    );
    for target in ["7535", "9910198", "1336"] {
        assert!(
            messages.iter().any(|message| message.contains(target)),
            "{target}: {messages:?}"
        );
    }
    assert!(
        messages.iter().any(|message| message.contains("probe.99")),
        "dotted event ids must stay checkable: {messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("MISSING.KEY")),
        "dotted localisation keys must stay checkable: {messages:?}"
    );
}
