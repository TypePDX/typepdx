//! Schema generation from the pinned CWTools configuration.

use std::path::{Path, PathBuf};

use tpd_config::{CwtDatabase, Provenance, RuleShape, Schema, generate};
use tpd_span::Name;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn config_root() -> PathBuf {
    repo_root().join("third_party/cwtools-hoi4-config/Config")
}

fn test_provenance() -> Provenance {
    Provenance {
        repo: "https://github.com/cwtools/cwtools-hoi4-config".to_owned(),
        commit: "test".to_owned(),
        pinned_at: "test".to_owned(),
    }
}

fn real_schema() -> Option<Schema> {
    let root = config_root();
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(&database, test_provenance()))
}

#[test]
fn generates_field_scope_annotations() {
    let config = "\
types = {
 type[thing] = {
  path = \"game/common/things\"
 }
}
thing = {
 ## cardinality = 0..1
 ## push_scope = any
 states_filter = { alias_name[trigger] = alias_match_left[trigger] }
 ## cardinality = 0..1
 ## replace_scope = { this = state ROOT = country from = country FROM.FROM = country }
 state_trigger = { alias_name[trigger] = alias_match_left[trigger] }
}
";
    let database =
        CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())]).expect("database");
    let schema = generate(&database, test_provenance());
    let thing = schema.types.get("thing").expect("thing type");
    let RuleShape::Block(block) = &thing.rule else {
        panic!("thing rule is not a block");
    };
    let field = |key: &str| {
        block
            .fields
            .iter()
            .find(|field| field.key.as_str() == key)
            .unwrap_or_else(|| panic!("field `{key}`"))
    };
    let filter = field("states_filter");
    assert!(
        filter
            .scope
            .push
            .as_ref()
            .is_some_and(|push| push.as_str() == "any"),
        "states_filter push scope: {:?}",
        filter.scope
    );
    let state_trigger = field("state_trigger");
    assert_eq!(
        state_trigger.scope.replace.this.as_ref().map(Name::as_str),
        Some("state")
    );
    assert_eq!(
        state_trigger.scope.replace.root.as_ref().map(Name::as_str),
        Some("country")
    );
    assert_eq!(
        state_trigger.scope.replace.from.as_ref().map(Name::as_str),
        Some("country")
    );
    assert_eq!(
        state_trigger
            .scope
            .replace
            .fromfrom
            .as_ref()
            .map(Name::as_str),
        Some("country")
    );
}

#[test]
fn generates_tables_from_cwtools_config() {
    let Some(schema) = real_schema() else {
        return;
    };

    assert!(
        schema.stats.effects > 400,
        "effects: {}",
        schema.stats.effects
    );
    assert!(
        schema.stats.triggers > 300,
        "triggers: {}",
        schema.stats.triggers
    );
    assert!(schema.stats.types > 20, "types: {}", schema.stats.types);
    assert!(schema.stats.enums > 10, "enums: {}", schema.stats.enums);
    assert!(schema.stats.scopes > 10, "scopes: {}", schema.stats.scopes);
    assert!(schema.stats.links > 0, "links: {}", schema.stats.links);
    assert!(schema.stats.cwt_files > 100);

    let every_country = schema.effect("every_country").expect("every_country");
    assert!(
        matches!(every_country[0].rhs, RuleShape::Block(_)),
        "single_alias expansion failed: {:?}",
        every_country[0].rhs
    );
    assert!(schema.effect("add_political_power").is_some());
    assert!(schema.effect("add_ideas").is_some());
    assert!(schema.effect("every_owned_state").is_some());
    assert!(schema.trigger("has_idea").is_some());

    let add_ideas = schema.effect("add_ideas").expect("add_ideas");
    assert!(
        add_ideas[0]
            .scopes
            .iter()
            .any(|scope| scope.as_str() == "country")
    );

    let focus = schema.types.get("focus").expect("focus type");
    assert!(focus.path.as_str().contains("national_focus"));
    let focus_skip: Vec<&str> = focus.skip_root_keys.iter().map(Name::as_str).collect();
    assert_eq!(focus_skip, vec!["focus_tree"]);
    let idea = schema.types.get("idea").expect("idea type");
    let idea_skip: Vec<&str> = idea.skip_root_keys.iter().map(Name::as_str).collect();
    assert_eq!(idea_skip, vec!["ideas", "any"]);
    assert!(
        schema
            .types
            .get("decision")
            .is_some_and(|def| def.path_strict)
    );
    assert_eq!(
        schema
            .types
            .get("combat_tactic")
            .and_then(|def| def.path_file.as_ref())
            .map(Name::as_str),
        Some("combat_tactics.txt")
    );

    assert!(schema.enums.contains_key("dlc"));
    assert!(schema.modifiers.contains_key("army_attack_factor"));
    assert!(
        schema
            .effect_wildcards
            .iter()
            .any(|name| name.as_str().contains("scripted_effect"))
    );

    // Cardinality, subtype and complex-enum tables are part of the schema contract.
    assert!(
        schema.stats.cardinalities > 100,
        "cardinalities: {}",
        schema.stats.cardinalities
    );
    assert!(
        schema.stats.subtypes > 50,
        "subtypes: {}",
        schema.stats.subtypes
    );
    assert!(!schema.complex_enums.is_empty());
    let event = schema.types.get("event").expect("event type");
    assert!(
        event.subtypes.iter().any(|subtype| subtype
            .type_key_filter
            .iter()
            .any(|filter| filter.as_str() == "country_event")),
        "event subtypes: {:?}",
        event
            .subtypes
            .iter()
            .map(|subtype| subtype.name.as_str())
            .collect::<Vec<_>>()
    );
    assert!(contains_field(&event.rule, "title"));
    let focus = schema.types.get("focus").expect("focus type");
    assert!(
        contains_field(&focus.rule, "x"),
        "focus rule should inherit nested fields from the `focus_tree` fragment"
    );
    assert!(
        event
            .subtypes
            .iter()
            .filter(|subtype| subtype.name.as_str() == "visible")
            .any(|subtype| contains_field(&subtype.rule, "title")),
        "event subtypes should carry their fragment fields"
    );
    // `sp_prototype_reward = single_alias_right[sp_proto_reward]` must expand into a body
    // rule (the reward definitions use option/weight/threshold/fire_only_once).
    let reward = schema
        .types
        .get("sp_prototype_reward")
        .expect("sp_prototype_reward type");
    for field in ["option", "weight", "threshold", "fire_only_once"] {
        assert!(
            contains_field(&reward.rule, field),
            "sp_prototype_reward should declare `{field}`: {:?}",
            reward.rule
        );
    }
    // A prefixed CWTools fragment (`style = { ... }`) contributes to `focus_style`.
    let style = schema.types.get("focus_style").expect("focus_style type");
    assert!(
        contains_field(&style.rule, "available"),
        "focus_style should inherit the `style` fragment fields"
    );
    // `type_per_file` types are named by their file, not by top-level keys.
    let oob = schema.types.get("oob").expect("oob type");
    assert!(oob.type_per_file, "oob should be a per-file type");

    let country_tags = schema
        .complex_enums
        .get("country_tags")
        .expect("country_tags complex enum");
    // CWTools declares `complex_enum[country_tags]` in both countries.cwt and
    // country_tag_aliases.cwt; both definitions must be kept and unioned by consumers.
    assert_eq!(
        country_tags.len(),
        2,
        "country_tags declarations: {country_tags:?}"
    );
    assert!(
        country_tags
            .iter()
            .all(|def| def.path.as_str().contains("country_tag")),
        "paths: {:?}",
        country_tags
            .iter()
            .map(|def| def.path.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        country_tags.iter().all(|def| def.name_rule.is_some()),
        "name rules: {country_tags:?}"
    );

    // Determinism: a repeated generation and a JSON round-trip must agree on the digest.
    let repeated = generate(
        &CwtDatabase::load_dir(&config_root()).expect("reload config"),
        test_provenance(),
    );
    let summary = schema.summary().expect("summary");
    assert_eq!(summary, repeated.summary().expect("repeated summary"));
    let json = schema.to_json_pretty().expect("serialize schema");
    let restored = Schema::from_json(&json).expect("deserialize schema");
    assert_eq!(restored.summary().expect("restored summary"), summary);
}

#[test]
fn matches_the_documented_effect_corpus() {
    let Some(schema) = real_schema() else {
        return;
    };
    let doc_path = config_root().join("script_documentation.json");
    if !doc_path.is_file() {
        eprintln!("skipping: script_documentation.json not available");
        return;
    }
    let text = std::fs::read_to_string(&doc_path).expect("read documentation");
    let documentation: serde_json::Value =
        serde_json::from_str(&text).expect("parse documentation");

    let documented_effects = documentation["effects"]
        .as_object()
        .expect("effects documentation");
    let missing_effects = documented_effects
        .keys()
        .filter(|name| !schema.effects.contains_key(name.as_str()))
        .count();
    assert!(
        missing_effects * 5 <= documented_effects.len(),
        "effects: {missing_effects} of {} documented names missing from CWTools tables",
        documented_effects.len()
    );

    let documented_triggers = documentation["triggers"]
        .as_object()
        .expect("triggers documentation");
    let missing_triggers = documented_triggers
        .keys()
        .filter(|name| !schema.triggers.contains_key(name.as_str()))
        .count();
    assert!(
        missing_triggers * 5 <= documented_triggers.len(),
        "triggers: {missing_triggers} of {} documented names missing from CWTools tables",
        documented_triggers.len()
    );
}

#[test]
fn generates_from_synthetic_sources() {
    let sources: Vec<(Name, &[u8])> = vec![(
        Name::new("synthetic.cwt"),
        b"\
## scope = { country state }
### Adds an idea.
alias[effect:add_ideas] = <idea>

## scope = any
## push_scope = country
alias[effect:every_country] = {
    ## cardinality = 0..1
    limit = { always = yes }
}

## severity = warning
alias[trigger:has_idea] = <idea>

modifier_categories = {
    country = {
        supported_scopes = { country }
    }
}

modifiers = {
    stability = country
}

scopes = {
    Country = {
        aliases = { country }
    }
}

links = {
    capital = {
        output_scope = state
        input_scopes = { country }
    }
}

enums = {
    enum[dlc] = {
        \"Man the Guns\"
    }
}

values = {
    value[yes_no] = { yes no }
}

types = {
    type[focus] = {
        path = \"game/common/national_focus\"
        name_field = \"id\"
        skip_root_key = { focus_tree }
        path_strict = yes
    }
}

single_alias[effect_clause] = {
    limit = alias_match_left[trigger]
}

## scope = any
alias[effect:wrapper] = single_alias_right[effect_clause]
",
    )];
    let database = CwtDatabase::from_sources(&sources).expect("database");
    let schema = generate(&database, test_provenance());

    assert_eq!(schema.stats.cwt_files, 1);
    assert_eq!(schema.stats.effects, 3);
    assert_eq!(schema.stats.triggers, 1);
    assert_eq!(schema.stats.modifiers, 1);
    assert_eq!(schema.stats.scopes, 1);
    assert_eq!(schema.stats.types, 1);
    assert_eq!(schema.stats.enums, 1);
    assert_eq!(schema.stats.values, 1);
    assert_eq!(schema.stats.links, 1);

    let add_ideas = schema.effect("add_ideas").expect("add_ideas");
    assert_eq!(add_ideas[0].scopes.len(), 2);
    assert_eq!(add_ideas[0].docs, "Adds an idea.");
    assert_eq!(add_ideas[0].scope_out.as_ref().map(Name::as_str), None);

    let every_country = schema.effect("every_country").expect("every_country");
    assert_eq!(
        every_country[0].scope_out.as_ref().map(Name::as_str),
        Some("country")
    );

    let has_idea = schema.trigger("has_idea").expect("has_idea");
    assert_eq!(has_idea[0].severity, tpd_config::Severity::Warning);

    let wrapper = schema.effect("wrapper").expect("wrapper");
    assert!(
        matches!(wrapper[0].rhs, RuleShape::Block(_)),
        "single alias was not expanded: {:?}",
        wrapper[0].rhs
    );

    let focus = schema.types.get("focus").expect("focus type");
    assert_eq!(focus.name_field.as_ref().map(Name::as_str), Some("id"));
    assert!(focus.path_strict);
    assert_eq!(focus.path.as_str(), "game/common/national_focus");

    let stability = schema.modifiers.get("stability").expect("modifier");
    assert_eq!(stability.category.as_str(), "country");
    assert_eq!(schema.modifiers.len(), 1);

    let dlc: Vec<&str> = schema.enums["dlc"].iter().map(Name::as_str).collect();
    assert_eq!(dlc, vec!["Man the Guns"]);
}

#[test]
fn provenance_loads_from_lock_file() {
    let lock = repo_root().join("third_party/cwtools.lock");
    if !lock.is_file() {
        eprintln!("skipping: cwtools.lock missing");
        return;
    }
    let provenance = Provenance::from_lock(&lock).expect("load provenance");
    assert!(provenance.repo.contains("cwtools-hoi4-config"));
    assert_eq!(provenance.commit.len(), 40);
    assert!(!provenance.pinned_at.is_empty());
}

#[test]
fn missing_config_root_is_an_error_only_at_load_time() {
    let error = CwtDatabase::load_dir(Path::new("does/not/exist")).expect_err("must fail");
    assert!(matches!(error, tpd_config::ConfigError::Io { .. }));
}

fn contains_field(shape: &RuleShape, name: &str) -> bool {
    match shape {
        RuleShape::Atom(_) => false,
        RuleShape::Union(variants) => variants.iter().any(|variant| contains_field(variant, name)),
        RuleShape::Block(block) => {
            block
                .fields
                .iter()
                .any(|field| field.key.as_str() == name || contains_field(&field.rhs, name))
                || block.items.iter().any(|item| contains_field(item, name))
        }
    }
}

#[test]
fn collects_literal_alternatives_beside_enum_rules() {
    let config = "\
types = {
	type[tactic] = {
		path = \"game/common\"
		path_file = \"tactics.txt\"
	}
}
tactic = {
	phase = enum[phases]
	phase = no
}
enums = {
	enum[phases] = {
		close_combat
	}
}
";
    let database =
        CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())]).expect("database");
    let schema = generate(&database, test_provenance());
    let literals = schema.enum_literals.get("phases").expect("phases literals");
    assert!(
        literals.iter().any(|literal| literal.as_str() == "no"),
        "{literals:?}"
    );
}
