//! World dimensions and guard-condition algebra.

use std::fs;
use std::path::Path;

use tpd_config::{Provenance, Schema};
use tpd_project::{
    Clause, Condition, DimensionKind, Literal, MapEnvironment, Project, ProjectRequest, WorldSpace,
    load_project_with_env,
};
use tpd_span::Name;

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write file");
}

fn fake_game(root: &Path) {
    fs::create_dir_all(root.join("common")).expect("common");
    fs::create_dir_all(root.join("events")).expect("events");
    write(
        &root.join("launcher-settings.json"),
        r#"{ "rawVersion": "1.20.0.0" }"#,
    );
    write(
        &root.join("common/game_rules/rules.txt"),
        "TEST_focus_tree_selection = {\n name = \"TEST_FOCUS_TREE_SELECTION\"\n required_dlc = \"Man the Guns\"\n default = { name = A }\n option = { name = A }\n option = { name = B }\n}\n",
    );
}

fn fake_project() -> (Project, tempfile::TempDir, tempfile::TempDir) {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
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

fn test_schema() -> Schema {
    let mut schema = Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    });
    schema
        .enums
        .insert(Name::new("dlc"), vec![Name::new("Man the Guns")]);
    schema
}

#[test]
fn clause_implication() {
    let always = Clause::default();
    let rule = Clause::new(vec![Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("A"),
    }]);
    assert!(always.implies(&always));
    assert!(!always.implies(&rule));
    assert!(rule.implies(&rule));
    assert!(
        Clause::new(vec![Literal::Eq {
            dimension: Name::new("X"),
            value: Name::new("B"),
        }])
        .implies(&Clause::new(vec![Literal::Ne {
            dimension: Name::new("X"),
            value: Name::new("A"),
        }]))
    );
}

#[test]
fn clause_merge_deduplicates_literals() {
    let first = Clause::new(vec![Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("A"),
    }]);
    let merged = first.merged(&first);
    assert_eq!(merged.literals.len(), 1);
    assert!(!merged.is_empty());
}

#[test]
fn condition_implication() {
    let rule_a = Condition::from_clause(Clause::new(vec![Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("A"),
    }]));
    let rule_b = Condition::from_clause(Clause::new(vec![Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("B"),
    }]));
    let usage = Clause::new(vec![Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("A"),
    }]);
    assert!(rule_a.is_implied_by(&usage));
    assert!(!rule_b.is_implied_by(&usage));
    assert!(Condition::unconditional().is_implied_by(&Clause::default()));
    assert!(rule_a.first_uncovered(&Clause::default()).is_some());
}

#[test]
fn opisite_negation_roundtrips() {
    let literal = Literal::Eq {
        dimension: Name::new("X"),
        value: Name::new("A"),
    };
    assert_eq!(literal.negated().negated(), literal);
}

#[test]
fn discovers_game_rule_dimensions() {
    let (project, _game, _documents) = fake_project();
    let space = WorldSpace::from_project(&project, &test_schema()).expect("world space");
    let dimension = space
        .dimension("TEST_focus_tree_selection")
        .expect("rule dimension");
    let values: Vec<&str> = dimension.values.iter().map(Name::as_str).collect();
    assert_eq!(values, vec!["A", "B"]);
    assert_eq!(dimension.default.as_ref().map(Name::as_str), Some("A"));
    assert_eq!(
        dimension.required_dlc.as_ref().map(Name::as_str),
        Some("Man the Guns")
    );
    assert_eq!(dimension.kind, DimensionKind::Dynamic);
    assert_eq!(space.dynamic_count(), 1);
    assert_eq!(space.world_count(), 4);
}

#[test]
fn adds_static_dimensions_for_dlc_and_version() {
    let (project, _game, _documents) = fake_project();
    let space = WorldSpace::from_project(&project, &test_schema()).expect("world space");
    let dlc = space.dimension("dlc:Man the Guns").expect("dlc dimension");
    assert_eq!(dlc.kind, DimensionKind::Static);
    assert_eq!(dlc.default.as_ref().map(Name::as_str), Some("no"));
    let version = space.dimension("game_version").expect("version dimension");
    assert_eq!(version.values.first().map(Name::as_str), Some("1.20.0.0"));
}

#[test]
fn describes_literals_and_conditions() {
    let (project, _game, _documents) = fake_project();
    let space = WorldSpace::from_project(&project, &test_schema()).expect("world space");
    let literal = Literal::Eq {
        dimension: Name::new("TEST"),
        value: Name::new("A"),
    };
    assert_eq!(space.describe_literal(&literal), "TEST = A");
    let condition = Condition::from_clause(Clause::new(vec![literal]));
    assert_eq!(condition.describe(Some(&space)), "TEST = A");
    assert_eq!(Condition::unconditional().describe(Some(&space)), "always");
}

#[test]
fn opaque_atoms_are_described() {
    let (project, _game, _documents) = fake_project();
    let space = WorldSpace::from_project(&project, &test_schema()).expect("world space");
    let positive = Literal::Opaque {
        atom: Name::new("has_civil_war"),
        positive: true,
    };
    let negative = positive.negated();
    assert_eq!(space.describe_literal(&positive), "has_civil_war");
    assert_eq!(space.describe_literal(&negative), "not has_civil_war");
}

#[test]
fn dimension_lookup_is_case_insensitive() {
    let (project, _game, _documents) = fake_project();
    let space = WorldSpace::from_project(&project, &test_schema()).expect("world space");
    assert!(space.dimension("test_focus_tree_selection").is_some());
    assert!(space.dimension("TEST_FOCUS_TREE_SELECTION").is_some());
}
