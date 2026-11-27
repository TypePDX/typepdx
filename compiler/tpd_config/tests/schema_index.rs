//! Derived schema index: atom rules, scope sets, well-known names and cache transparency.

use std::path::{Path, PathBuf};

use tpd_config::schema::TypeSubtype;
use tpd_config::{
    AtomRule, Cardinality, CwtDatabase, EffectOverload, Provenance, RuleBlock, RuleField,
    RuleShape, Schema, ScopeDef, ScopeSet, Severity, SourceLoc, TriggerOverload, TypeDef, generate,
};
use tpd_span::{Name, Span};

fn provenance() -> Provenance {
    Provenance {
        repo: "https://example.invalid/cwtools".to_owned(),
        commit: "test".to_owned(),
        pinned_at: "2026-01-01".to_owned(),
    }
}

fn loc() -> SourceLoc {
    SourceLoc {
        file: Name::new("test.cwt"),
        span: Span::empty(0),
    }
}

fn name(text: &str) -> Name {
    Name::new(text)
}

fn atom(rule: &str) -> RuleShape {
    RuleShape::Atom(name(rule))
}

fn block(fields: &[(&str, RuleShape)]) -> RuleShape {
    RuleShape::Block(RuleBlock {
        fields: fields
            .iter()
            .map(|(key, rhs)| RuleField {
                key: name(key),
                rhs: rhs.clone(),
                cardinality: Cardinality::ANY,
                severity: Severity::Error,
                scope: tpd_config::FieldScope::default(),
            })
            .collect(),
        items: Vec::new(),
    })
}

fn effect(scopes: &[&str], rhs: RuleShape) -> EffectOverload {
    EffectOverload {
        scopes: scopes.iter().map(|scope| name(scope)).collect(),
        scope_out: None,
        rhs,
        cardinality: Cardinality::ANY,
        severity: Severity::Error,
        requires_dlc: None,
        docs: String::new(),
        loc: loc(),
    }
}

fn trigger(scopes: &[&str], rhs: RuleShape) -> TriggerOverload {
    TriggerOverload {
        scopes: scopes.iter().map(|scope| name(scope)).collect(),
        scope_out: None,
        rhs,
        cardinality: Cardinality::ANY,
        severity: Severity::Error,
        requires_dlc: None,
        docs: String::new(),
        loc: loc(),
    }
}

fn type_def(rule: RuleShape) -> TypeDef {
    TypeDef {
        name: Name::default(),
        path: name("common/test"),
        name_field: None,
        skip_root_keys: Vec::new(),
        type_key_filter: Vec::new(),
        starts_with: None,
        path_file: None,
        path_extension: None,
        path_strict: false,
        type_per_file: false,
        unique: false,
        rule,
        subtypes: Vec::new(),
        loc: loc(),
    }
}

fn scope_def(kind: &str, alias: &str) -> ScopeDef {
    ScopeDef {
        name: name(kind),
        aliases: vec![name(alias)],
        is_subscope_of: Vec::new(),
        loc: loc(),
    }
}

/// Schema assembled by hand so the tests do not depend on the pinned CWTools submodule.
fn manual_schema() -> Schema {
    let mut schema = Schema::new(provenance());
    schema
        .scopes
        .insert(name("Country"), scope_def("Country", "country"));
    schema
        .scopes
        .insert(name("State"), scope_def("State", "state"));
    schema
        .scopes
        .insert(name("Character"), scope_def("Character", "character"));
    schema.enums.insert(name("dlc"), vec![name("Man the Guns")]);
    schema
        .values
        .insert(name("yes_no"), vec![name("yes"), name("no")]);

    schema
        .effects
        .insert(name("number_effect"), vec![effect(&[], atom("int"))]);
    schema.effects.insert(
        name("flag_effect"),
        vec![effect(&["country"], atom("bool"))],
    );
    schema.effects.insert(
        name("union_effect"),
        vec![effect(
            &["{country state}"],
            block(&[("amount", atom("float[0.0..1.0]")), ("day", atom("date"))]),
        )],
    );
    schema
        .effects
        .insert(name("any_effect"), vec![effect(&["any"], atom("yes"))]);
    schema.effects.insert(
        name("value_effect"),
        vec![effect(&["country"], atom("value_set[yes_no]"))],
    );
    schema.effects.insert(
        name("multi_effect"),
        vec![
            effect(&["country"], atom("bool")),
            effect(&["{country state}"], atom("bool")),
        ],
    );
    schema.effects.insert(
        name("sprite_effect"),
        vec![effect(
            &["country"],
            block(&[
                ("icon", atom("<spriteType>")),
                ("loc", atom("localisation_inline")),
            ]),
        )],
    );

    schema.triggers.insert(
        name("scope_trigger"),
        vec![trigger(
            &["{country state}"],
            block(&[
                ("target", atom("scope[state]")),
                ("kind", atom("enum[dlc]")),
            ]),
        )],
    );
    schema.triggers.insert(
        name("variable_trigger"),
        vec![trigger(&[], atom("variable_field"))],
    );

    let mut focus = type_def(block(&[
        ("x", atom("int")),
        ("completion_reward", atom("<idea>")),
    ]));
    focus.name = name("focus");
    focus.subtypes.push(TypeSubtype {
        name: name("visible"),
        type_key_filter: Vec::new(),
        only_if_not: Vec::new(),
        push_scope: None,
        rule: atom("<event>"),
    });
    schema.types.insert(name("focus"), focus);
    let mut idea = type_def(block(&[]));
    idea.name = name("idea");
    schema.types.insert(name("idea"), idea);

    schema.effect_wildcards.push(name("<scripted_effect>"));
    schema.trigger_wildcards.push(name("<scripted_trigger>"));
    schema
}

#[test]
fn atom_rules_are_classified() {
    let schema = manual_schema();
    let index = schema.index();

    assert_eq!(index.atom(&name("int")), Some(&AtomRule::Int));
    assert_eq!(index.atom(&name("bool")), Some(&AtomRule::Bool));
    assert_eq!(index.atom(&name("date")), Some(&AtomRule::Date));
    assert_eq!(
        index.atom(&name("variable_field")),
        Some(&AtomRule::VariableField)
    );
    assert_eq!(
        index.atom(&name("localisation_inline")),
        Some(&AtomRule::LocalisationKey)
    );
    assert_eq!(index.atom(&name("<spriteType>")), Some(&AtomRule::Sprite));
    assert!(matches!(
        index.atom(&name("float[0.0..1.0]")),
        Some(AtomRule::Float {
            min: Some(_),
            max: Some(_)
        })
    ));
    assert!(matches!(
        index.atom(&name("value_set[yes_no]")),
        Some(AtomRule::ValueSet(set)) if set.as_str() == "yes_no"
    ));
    assert!(matches!(
        index.atom(&name("enum[dlc]")),
        Some(AtomRule::Enum(enum_name)) if enum_name.as_str() == "dlc"
    ));
    assert!(matches!(
        index.atom(&name("<idea>")),
        Some(AtomRule::ContentType(content)) if content.as_str() == "idea"
    ));
    assert!(matches!(
        index.atom(&name("scope[state]")),
        Some(AtomRule::Scope(scope)) if scope.as_str() == "state"
    ));
    // Reached through a TypeDef and its subtype, not only through calls.
    assert!(matches!(
        index.atom(&name("<event>")),
        Some(AtomRule::ContentType(content)) if content.as_str() == "event"
    ));
    // Ordinary atoms stay opaque instead of pretending to be typed references.
    assert!(matches!(
        index.atom(&name("yes")),
        Some(AtomRule::Opaque(raw)) if raw.as_str() == "yes"
    ));
    assert!(index.atom(&name("not_in_schema")).is_none());
}

#[test]
fn atom_rule_parse_matches_resolver_classification() {
    assert_eq!(AtomRule::parse(&name("integer")), AtomRule::Int);
    assert!(matches!(
        AtomRule::parse(&name("percentage")),
        AtomRule::Float {
            min: None,
            max: None
        }
    ));
    assert!(matches!(
        AtomRule::parse(&name("number[0.25..2.5]")),
        AtomRule::Float {
            min: Some(_),
            max: Some(_)
        }
    ));
    assert_eq!(AtomRule::parse(&name("date_field")), AtomRule::Date);
    assert!(matches!(
        AtomRule::parse(&name("<country_tag>")),
        AtomRule::ContentType(content) if content.as_str() == "country_tag_file"
    ));
    assert_eq!(AtomRule::parse(&name("<gfx>")), AtomRule::Sprite);
    assert_eq!(
        AtomRule::parse(&name("<localisation>")),
        AtomRule::LocalisationKey
    );
    assert!(matches!(
        AtomRule::parse(&name("value_set")),
        AtomRule::Opaque(raw) if raw.as_str() == "value_set"
    ));
}

#[test]
fn atom_rule_accepts_mirrors_value_checks() {
    assert!(AtomRule::Int.accepts(&name("42")));
    assert!(!AtomRule::Int.accepts(&name("4.2")));
    assert!(AtomRule::Bool.accepts(&name("yes")));
    assert!(AtomRule::Bool.accepts(&name("no")));
    assert!(!AtomRule::Bool.accepts(&name("true")));
    assert!(AtomRule::Date.accepts(&name("1936.1.1")));
    assert!(!AtomRule::Date.accepts(&name("soon")));

    let schema = manual_schema();
    let index = schema.index();
    let float = index
        .atom(&name("float[0.0..1.0]"))
        .expect("float rule collected");
    assert!(float.accepts(&name("0.5")));
    assert!(!float.accepts(&name("1.5")));
    assert!(!float.accepts(&name("half")));

    let percentage = AtomRule::parse(&name("percentage"));
    assert!(percentage.accepts(&name("12.5")));
    assert!(!percentage.accepts(&name("half")));

    // Reference rules accept any non-empty atom; resolving the target needs the content
    // index, which a schema index does not have.
    let content = AtomRule::parse(&name("<idea>"));
    assert!(content.accepts(&name("some_idea")));
    assert!(!content.accepts(&Name::default()));
}

#[test]
fn scope_sets_expand_unions_and_empty_scopes_mean_any() {
    let schema = manual_schema();
    let index = schema.index();

    let country = index.scope_id("country").expect("country scope");
    let state = index.scope_id("state").expect("state scope");
    let character = index.scope_id("character").expect("character scope");
    assert_eq!(index.scope_id("Country"), Some(country));
    assert_eq!(index.scope_id(" country "), Some(country));
    assert_eq!(index.scope_id("any"), None);
    assert_eq!(index.scope_id("unknown"), None);
    assert_ne!(country, state);

    let union = index.effect_scopes("union_effect").expect("union effect");
    assert_eq!(union.len(), 1);
    assert!(union[0].contains(country));
    assert!(union[0].contains(state));
    assert!(!union[0].contains(character));

    // An overload without a scope annotation accepts any scope, like the resolver.
    let unrestricted = index.effect_scopes("number_effect").expect("number effect");
    assert_eq!(unrestricted.len(), 1);
    assert_eq!(unrestricted[0], ScopeSet::any());
    assert!(unrestricted[0].contains(character));

    // An explicit `any` has the same meaning.
    let explicit = index.effect_scopes("any_effect").expect("any effect");
    assert_eq!(explicit[0], ScopeSet::any());

    let multi = index.effect_scopes("multi_effect").expect("multi effect");
    assert_eq!(multi.len(), 2);
    assert!(multi[0].contains(country));
    assert!(!multi[0].contains(state));
    assert!(multi[1].contains(country));
    assert!(multi[1].contains(state));

    let trigger_union = index
        .trigger_scopes("scope_trigger")
        .expect("scope trigger");
    assert_eq!(trigger_union.len(), 1);
    assert!(trigger_union[0].contains(country));
    assert!(trigger_union[0].contains(state));

    assert!(index.effect_scopes("missing_effect").is_none());
    assert!(index.trigger_scopes("missing_trigger").is_none());
}

#[test]
fn well_known_names_are_looked_up_case_insensitively() {
    let schema = manual_schema();
    let well_known = schema.index().well_known();
    assert_eq!(well_known.focus.as_ref().map(Name::as_str), Some("focus"));
    assert_eq!(well_known.idea.as_ref().map(Name::as_str), Some("idea"));
    assert_eq!(
        well_known.scripted_effect.as_ref().map(Name::as_str),
        Some("<scripted_effect>")
    );
    assert_eq!(
        well_known.scripted_trigger.as_ref().map(Name::as_str),
        Some("<scripted_trigger>")
    );
    assert_eq!(well_known.dlc.as_ref().map(Name::as_str), Some("dlc"));
    assert_eq!(well_known.shared_focus, None);
    assert_eq!(well_known.event_namespace, None);

    let mut mixed = Schema::new(provenance());
    mixed.types.insert(name("Focus"), type_def(block(&[])));
    mixed.enums.insert(name("DLC"), Vec::new());
    let well_known = mixed.index().well_known();
    assert_eq!(well_known.focus.as_ref().map(Name::as_str), Some("Focus"));
    assert_eq!(well_known.dlc.as_ref().map(Name::as_str), Some("DLC"));
}

#[test]
fn index_is_cached_and_invisible_to_json_equality_and_digest() {
    let schema = manual_schema();
    let json_before = schema.to_json_pretty().expect("schema JSON");
    let digest_before = schema.summary().expect("schema summary").digest;

    assert!(std::ptr::eq(schema.index(), schema.index()));
    assert!(schema.index().atom(&name("int")).is_some());

    assert_eq!(schema.to_json_pretty().expect("schema JSON"), json_before);
    assert_eq!(
        schema.summary().expect("schema summary").digest,
        digest_before
    );
    assert!(!json_before.contains("\"cache\""));
    assert!(format!("{schema:?}").contains("<cached>"));

    let restored = Schema::from_json(&json_before).expect("restore schema");
    assert_eq!(restored, schema);
    assert_eq!(
        restored.summary().expect("restored summary").digest,
        digest_before
    );
    assert!(restored.index().atom(&name("int")).is_some());
    assert_eq!(
        restored.to_json_pretty().expect("restored JSON"),
        json_before
    );

    // Cloning a schema keeps it equal; the cache itself is not part of the value.
    let clone = schema.clone();
    assert_eq!(clone, schema);
    assert!(clone.index().atom(&name("int")).is_some());
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn real_schema() -> Option<Schema> {
    let root = repo_root().join("third_party/cwtools-hoi4-config/Config");
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(&database, provenance()))
}

#[test]
fn indexes_the_pinned_cwtools_schema() {
    let Some(schema) = real_schema() else {
        return;
    };
    let json_before = schema.to_json_pretty().expect("schema JSON");
    let digest_before = schema.summary().expect("schema summary").digest;

    let index = schema.index();
    let well_known = index.well_known();
    assert_eq!(well_known.focus.as_ref().map(Name::as_str), Some("focus"));
    assert_eq!(well_known.idea.as_ref().map(Name::as_str), Some("idea"));
    assert_eq!(well_known.state.as_ref().map(Name::as_str), Some("state"));
    assert!(well_known.scripted_effect.is_some());
    assert!(well_known.scripted_trigger.is_some());
    assert_eq!(well_known.dlc.as_ref().map(Name::as_str), Some("dlc"));

    let country = index.scope_id("country").expect("country scope");
    assert!(index.scope_id("state").is_some());
    let add_ideas = index.effect_scopes("add_ideas").expect("add_ideas");
    assert!(!add_ideas.is_empty());
    assert!(add_ideas.iter().all(|scopes| scopes.contains(country)));
    let has_idea = index.trigger_scopes("has_idea").expect("has_idea");
    assert!(has_idea.iter().all(|scopes| scopes.contains(country)));

    assert_eq!(index.atom(&name("int")), Some(&AtomRule::Int));
    assert_eq!(index.atom(&name("bool")), Some(&AtomRule::Bool));
    assert!(matches!(
        index.atom(&name("enum[dlc]")),
        Some(AtomRule::Enum(enum_name)) if enum_name.as_str() == "dlc"
    ));
    assert_eq!(
        index.atom(&name("variable_field")),
        Some(&AtomRule::VariableField)
    );

    // Indexing the large schema is equally invisible to the serialised contract.
    assert_eq!(schema.to_json_pretty().expect("schema JSON"), json_before);
    assert_eq!(
        schema.summary().expect("schema summary").digest,
        digest_before
    );
}

#[test]
fn subscope_hierarchy_accepts_parent_scopes() {
    let mut schema = manual_schema();
    if let Some(character) = schema.scopes.get_mut("Character") {
        character.is_subscope_of = vec![name("country")];
    }
    let index = schema.index();
    let country_scopes = index
        .effect_scopes("flag_effect")
        .expect("flag_effect scopes")[0];
    let character = index.scope_id("character").expect("character id");
    let state = index.scope_id("state").expect("state id");
    assert!(index.scope_accepts(country_scopes, character));
    assert!(!index.scope_accepts(country_scopes, state));
    assert_eq!(index.super_scope_names("character"), vec![name("country")]);
    assert!(index.super_scope_names("state").is_empty());
}

#[test]
fn scope_aliases_share_one_id() {
    let mut schema = manual_schema();
    schema.scopes.insert(
        name("Special Project"),
        ScopeDef {
            name: name("Special Project"),
            aliases: vec![name("special_project"), name("project")],
            is_subscope_of: Vec::new(),
            loc: loc(),
        },
    );
    let index = schema.index();
    let special = index
        .scope_id("special_project")
        .expect("special_project id");
    let project = index.scope_id("project").expect("project id");
    assert_eq!(special, project);
    assert_eq!(index.scope_id("PROJECT"), Some(project));
}
