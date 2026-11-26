//! `.tpd` lexer and parser behaviour.

use tpd_lang::{ExtendOp, Guard, Item, TokenKind, VariantKind, lex, parse_tpd};
use tpd_span::Name;

const SAMPLE: &str = "\
// header comment
module test_mod

focus_tree test_tree {
    # tree comment
    country = { original_tag = GER }
    focus test_a {
        icon = GFX_goal
        x = 0
        y = 0
        completion_reward = { add_political_power = 25 }
    }
}

idea test_idea in country {
    picture = GFX_idea
}

country_event test_mod.1 {
    title = test_mod.1.t
    is_triggered_only = yes
    option = { name = test_mod.1.a add_political_power = 10 }
}

extend focus test_a {
    merge { ai_will_do = { factor = 2 } }
    replace { icon = GFX_other }
    remove { available }
}

copy basic_power {
    add_political_power = 25
}

loc english {
    test_mod.hello = \"Hello\"
}

gfx GFX_test_icon {
    texturefile = \"gfx/interface/test.dds\"
}

character test_char {
    name = \"Char\"
}

country_history GER {
    capital = 64
}

technology test_tech in infantry {
    start_year = 1936
}

decision_category test_category {
    icon = GFX_decision
}

decision test_decision in test_category {
    cost = 10
}

game_rule TEST_RULE {
    default = A
    option A { }
    option B { allowed = { has_dlc = \"Man the Guns\" } }
}

variant focus_trees on on_startup {
    when game_rule(\"TEST_RULE\") = \"A\" and has_dlc(\"Man the Guns\") {
        focus_tree tree_a { focus root { x = 0 y = 0 } }
    }
    else {
        focus_tree tree_b { focus root_b { x = 0 y = 0 } }
    }
}

slice world_slice {
    when has_dlc(\"Man the Guns\") {
        idea slice_idea in country { picture = GFX_idea }
    }
}
";

#[test]
fn lexes_tokens_and_comments() {
    let tokens = lex("module m # tail\n// other\n").expect("lex");
    let kinds: Vec<TokenKind> = tokens.iter().map(|token| token.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Ident,
            TokenKind::Ident,
            TokenKind::Comment,
            TokenKind::Comment,
            TokenKind::Eof,
        ]
    );
    assert_eq!(tokens[2].text, "# tail");
    assert_eq!(tokens[3].text, "# other");
}

#[test]
fn lex_errors_on_unterminated_string() {
    assert!(lex("loc english { key = \"unterminated }").is_err());
}

#[test]
fn parses_all_declarations() {
    let file = parse_tpd(SAMPLE).expect("parse");
    assert_eq!(file.module.as_ref().map(Name::as_str), Some("test_mod"));
    assert_eq!(file.items.len(), 15, "{:#?}", file.items);
}

#[test]
fn parses_focus_tree_details() {
    let file = parse_tpd(SAMPLE).expect("parse");
    let Item::FocusTree(tree) = &file.items[0] else {
        panic!("expected focus tree");
    };
    assert_eq!(tree.name.as_str(), "test_tree");
    assert_eq!(tree.focuses.len(), 1);
    assert_eq!(tree.focuses[0].name.as_str(), "test_a");
    assert!(tree.focuses[0].body.text().contains("add_political_power"));
    assert!(tree.focuses[0].body.block().is_some());
    assert!(tree.focuses[0].body.is_valid());
    assert!(
        tree.fields
            .iter()
            .any(|field| matches!(field, tpd_lang::RawItem::Comment(_)))
    );
    assert!(
        tree.fields
            .iter()
            .any(|field| matches!(field, tpd_lang::RawItem::Statement(statement) if statement.contains("original_tag")))
    );
}

#[test]
fn parses_idea_and_event_bodies() {
    let file = parse_tpd(SAMPLE).expect("parse");
    let Item::Idea(idea) = &file.items[1] else {
        panic!("expected idea");
    };
    assert_eq!(idea.category.as_ref().map(Name::as_str), Some("country"));
    let Item::Event(event) = &file.items[2] else {
        panic!("expected event");
    };
    assert_eq!(event.kind.as_str(), "country_event");
    assert_eq!(event.id.as_str(), "test_mod.1");
    assert!(event.body.text().contains("is_triggered_only"));
    assert!(event.body.block().is_some());
}

#[test]
fn parses_extend_operations() {
    let file = parse_tpd(SAMPLE).expect("parse");
    let Item::Extend(extend) = &file.items[3] else {
        panic!("expected extend");
    };
    assert_eq!(extend.kind.as_str(), "focus");
    assert_eq!(extend.target.as_str(), "test_a");
    assert_eq!(extend.ops.len(), 3);
    assert!(matches!(extend.ops[0], ExtendOp::Merge(_)));
    assert!(matches!(extend.ops[1], ExtendOp::Replace(_)));
    let ExtendOp::Remove(keys) = &extend.ops[2] else {
        panic!("expected remove");
    };
    assert_eq!(keys[0].as_str(), "available");
}

#[test]
fn parses_variants_and_guards() {
    let file = parse_tpd(SAMPLE).expect("parse");
    let variant = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Variant(variant) => Some(variant),
            _ => None,
        })
        .expect("variant");
    assert_eq!(variant.kind, VariantKind::Runtime);
    assert_eq!(variant.hook.as_str(), "on_startup");
    assert_eq!(variant.cases.len(), 2);
    assert_eq!(variant.cases[0].guards.len(), 2);
    assert!(
        matches!(&variant.cases[0].guards[0], Guard::GameRule { rule, option } if rule.as_str() == "TEST_RULE" && option.as_str() == "A")
    );
    assert!(
        matches!(&variant.cases[0].guards[1], Guard::Dlc { name } if name.as_str() == "Man the Guns")
    );
    assert!(variant.cases[1].is_default);

    let slice = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Variant(variant) if variant.kind == VariantKind::Slice => Some(variant),
            _ => None,
        })
        .expect("slice");
    assert_eq!(slice.name.as_str(), "world_slice");
}

#[test]
fn parses_game_rules_and_localisation() {
    let file = parse_tpd(SAMPLE).expect("parse");
    let rule = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::GameRule(rule) => Some(rule),
            _ => None,
        })
        .expect("rule");
    assert_eq!(rule.default.as_ref().map(Name::as_str), Some("A"));
    assert_eq!(rule.options.len(), 2);
    assert_eq!(rule.options[1].name.as_str(), "B");
    assert!(rule.options[1].body.text().contains("has_dlc"));
    assert!(rule.options[1].body.block().is_some());

    let loc = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Localisation(loc) => Some(loc),
            _ => None,
        })
        .expect("loc");
    assert_eq!(loc.language.as_str(), "english");
    assert_eq!(loc.entries[0].0.as_str(), "test_mod.hello");
    assert_eq!(loc.entries[0].1, "Hello");
}

#[test]
fn rejects_structural_errors() {
    for source in [
        "focus_tree tree {",
        "module a module b",
        "unknown_thing x { }",
        "variant v { when nope(\"x\") = \"y\" { } }",
        "variant v { else { } else { } }",
        "extend focus x { nope { } }",
        "loc english { key = not_quoted }",
    ] {
        assert!(parse_tpd(source).is_err(), "accepted: {source}");
    }
}

#[test]
fn module_is_optional() {
    let file = parse_tpd("idea a { }").expect("parse");
    assert!(file.module.is_none());
    assert_eq!(file.items.len(), 1);
}

#[test]
fn committed_examples_parse() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let Ok(entries) = std::fs::read_dir(&examples) else {
        return;
    };
    let mut checked = 0_usize;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("tpd") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read example");
        parse_tpd(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        checked = checked.saturating_add(1);
    }
    assert!(checked > 0, "no .tpd examples found");
}
