//! Shared identifiers.

use std::collections::HashMap;

use tpd_span::Name;

#[test]
fn equality_and_ordering_follow_text() {
    let a = Name::new("focus");
    let b = Name::new("focus");
    let c = Name::new("idea");
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert!(a < c);
    assert_eq!(a.len(), 5);
    assert!(!a.is_empty());
}

#[test]
fn display_and_str_access() {
    let name = Name::from("GER_focus");
    assert_eq!(name.as_str(), "GER_focus");
    assert_eq!(&*name, "GER_focus");
    assert_eq!(format!("{name}"), "GER_focus");
    assert_eq!(format!("{name:?}"), "\"GER_focus\"");
}

#[test]
fn lookup_by_str() {
    let mut map = HashMap::new();
    map.insert(Name::new("key"), 1);
    assert_eq!(map.get("key"), Some(&1));
}

#[test]
fn serde_is_transparent() {
    let name = Name::new("NSB_focus");
    let json = serde_json::to_string(&name).expect("serialize");
    assert_eq!(json, "\"NSB_focus\"");
    let parsed: Name = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(parsed, name);
}

#[test]
fn clones_share_the_allocation() {
    let original = Name::new("shared_identifier");
    let clone = original.clone();
    assert!(original.ptr_eq(&clone));
    assert!(std::ptr::eq(original.as_str(), clone.as_str()));
}
