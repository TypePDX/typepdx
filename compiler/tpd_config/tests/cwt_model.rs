//! CWTools entry model: parsing, annotations, value tree and DLC tagging.

use std::path::{Path, PathBuf};

use tpd_config::cwt::{CwtFile, bracket_parts, unquote};
use tpd_config::{ConfigError, CwtDatabase, CwtEntryKind, CwtItem, CwtValue, dlc_for_file};
use tpd_span::Name;

const SAMPLE: &str = "\
## scope = { country state }
### Adds an idea to the country.
alias[effect:add_ideas] = <idea>

## scope = any
## push_scope = country
alias[effect:every_country] = {
    ## cardinality = 0..1
    limit = {
        alias_name[trigger] = alias_match_left[trigger]
    }
    alias_name[effect] = alias_match_left[effect]
}

type[focus] = {
    path = \"game/common/national_focus\"
    name_field = \"id\"
}

enums = {
    enum[dlc] = {
        \"Man the Guns\"
        \"No Step Back\"
    }
}
";

fn sample_file() -> CwtFile {
    let file = CwtFile::parse(SAMPLE.as_bytes());
    assert!(file.ok(), "{:?}", file.errors());
    file
}

#[test]
fn parses_alias_annotations_and_bodies() {
    let file = sample_file();
    let entries = file.entries(Name::new("sample.cwt"));
    assert_eq!(entries.len(), 4);

    let add_ideas = &entries[0];
    assert_eq!(add_ideas.kind, CwtEntryKind::Alias);
    assert_eq!(
        add_ideas.namespace.as_ref().map(Name::as_str),
        Some("effect")
    );
    assert_eq!(add_ideas.name.as_ref().map(Name::as_str), Some("add_ideas"));
    let scope_list = add_ideas.annotations.scope_list();
    let scopes: Vec<&str> = scope_list.iter().map(Name::as_str).collect();
    assert_eq!(scopes, vec!["country", "state"]);
    assert!(add_ideas.annotations.docs.contains("Adds an idea"));
    assert_eq!(add_ideas.loc.file.as_str(), "sample.cwt");
}

#[test]
fn parses_nested_rule_bodies() {
    let file = sample_file();
    let entries = file.entries(Name::new("sample.cwt"));
    let every_country = &entries[1];
    assert_eq!(
        every_country
            .annotations
            .push_scope()
            .as_ref()
            .map(Name::as_str),
        Some("country")
    );
    let CwtValue::Block(body) = &every_country.value else {
        panic!("expected a block body");
    };
    let limit = body.field("limit").expect("limit field");
    assert_eq!(limit.annotations.cardinality(), (0, Some(1)));
    let CwtValue::Block(limit_body) = &limit.value else {
        panic!("expected a block value");
    };
    assert!(
        limit_body
            .fields()
            .any(|field| field.key.as_str().starts_with("alias_name"))
    );
}

#[test]
fn parses_type_and_enum_entries() {
    let file = sample_file();
    let entries = file.entries(Name::new("sample.cwt"));
    let focus = &entries[2];
    assert_eq!(focus.kind, CwtEntryKind::Type);
    assert_eq!(focus.name.as_ref().map(Name::as_str), Some("focus"));
    let CwtValue::Block(body) = &focus.value else {
        panic!("expected a block body");
    };
    let path = body.field("path").expect("path field");
    let CwtValue::Atom(atom) = &path.value else {
        panic!("expected an atom");
    };
    assert_eq!(unquote(atom.as_str()), "game/common/national_focus");

    let enums = &entries[3];
    assert_eq!(enums.kind, CwtEntryKind::Block);
    assert_eq!(enums.key.as_str(), "enums");
    let CwtValue::Block(body) = &enums.value else {
        panic!("expected a block body");
    };
    let dlc = body.field("enum[dlc]").expect("enum field");
    let CwtValue::Block(dlc_body) = &dlc.value else {
        panic!("expected a list body");
    };
    let atoms: Vec<&str> = dlc_body.atoms().map(Name::as_str).collect();
    assert_eq!(atoms, vec!["\"Man the Guns\"", "\"No Step Back\""]);
}

#[test]
fn classifies_entry_keys() {
    assert_eq!(
        CwtEntryKind::from_key("alias[effect:x]"),
        CwtEntryKind::Alias
    );
    assert_eq!(CwtEntryKind::from_key("type[focus]"), CwtEntryKind::Type);
    assert_eq!(CwtEntryKind::from_key("enum[dlc]"), CwtEntryKind::Enum);
    assert_eq!(
        CwtEntryKind::from_key("value[variable]"),
        CwtEntryKind::Value
    );
    assert_eq!(CwtEntryKind::from_key("scopes"), CwtEntryKind::Block);
    assert_eq!(CwtEntryKind::from_key("unknown[x]"), CwtEntryKind::Other);
    assert_eq!(CwtEntryKind::Alias.label(), "alias");
}

#[test]
fn bracket_keys_and_unquoting() {
    let (prefix, inner) = bracket_parts("type[focus]");
    assert_eq!(prefix.as_str(), "type");
    assert_eq!(inner.as_ref().map(Name::as_str), Some("focus"));
    let (prefix, inner) = bracket_parts("scopes");
    assert_eq!(prefix.as_str(), "scopes");
    assert_eq!(inner, None);
    assert_eq!(unquote("\"quoted text\""), "quoted text");
    assert_eq!(unquote(" plain "), "plain");
}

#[test]
fn dlc_from_split_files() {
    assert_eq!(dlc_for_file("effects_nsb.cwt"), Some("No Step Back"));
    assert_eq!(
        dlc_for_file("common/effects_aat.cwt"),
        Some("Arms Against Tyranny")
    );
    assert_eq!(dlc_for_file("effects.cwt"), None);
}

#[test]
fn loads_fixture_config_tree() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cwt");
    let database = CwtDatabase::load_dir(&config).expect("load fixtures");
    assert_eq!(database.files.len(), 3);
    assert!(database.entry_count() > 0);
    assert!(
        database
            .files
            .iter()
            .all(|file| file.syntax_errors == 0 && file.entries > 0)
    );
    assert!(
        database
            .entries
            .iter()
            .all(|entry| !entry.loc.file.is_empty())
    );
}

#[test]
fn builds_database_from_sources() {
    let sources: Vec<(Name, &[u8])> =
        vec![(Name::new("synthetic.cwt"), b"alias[effect:foo] = yes\n")];
    let database = CwtDatabase::from_sources(&sources).expect("build database");
    assert_eq!(database.files.len(), 1);
    assert_eq!(database.entry_count(), 1);
    assert_eq!(
        database.entries[0].name.as_ref().map(Name::as_str),
        Some("foo")
    );
}

#[test]
fn rejects_sources_with_syntax_errors() {
    let sources: Vec<(Name, &[u8])> = vec![
        (Name::new("broken.cwt"), b"alias[effect:foo = yes\n"),
        (Name::new("also_broken.cwt"), b"alias[effect:bar\n"),
    ];
    let error = CwtDatabase::from_sources(&sources).expect_err("must fail");
    assert!(matches!(error, ConfigError::SyntaxErrors { count: 2, .. }));
}

#[test]
fn counts_entries_by_kind() {
    let file = sample_file();
    let counts = file.count_by_kind(Name::new("sample.cwt"));
    assert_eq!(counts.get(&CwtEntryKind::Alias), Some(&2));
    assert_eq!(counts.get(&CwtEntryKind::Type), Some(&1));
    assert_eq!(counts.get(&CwtEntryKind::Block), Some(&1));
}

#[test]
fn block_items_keep_fields_and_atoms() {
    let file = CwtFile::parse(b"types = {\n type[focus] = {\n path = \"x\"\n }\n}\n");
    let entries = file.entries(Name::new("x.cwt"));
    let CwtValue::Block(block) = &entries[0].value else {
        panic!("expected block");
    };
    assert!(matches!(block.items[0], CwtItem::Field(_)));
}

#[test]
fn load_files_uses_file_names() {
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cwt/basic.cwt");
    let database = CwtDatabase::load_files([fixture]).expect("load one file");
    assert_eq!(database.files[0].path.as_str(), "basic.cwt");
}
