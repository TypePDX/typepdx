//! Descriptor parsing.

use std::path::Path;

use tpd_project::ModDescriptor;
use tpd_project::descriptor::DescriptorError;

#[test]
fn parses_workshop_style_descriptor() {
    let text = br#"
replace_path="common/ideas"
replace_path="history/states"
tags={
    "Military"
    "Gameplay"
}
name="The Fire Rises"
version="1.0.9.1c"
supported_version="1.19.*"
path="C:/Program Files (x86)/Steam/steamapps/workshop/content/394360/3350890356"
remote_file_id="3350890356"
"#;
    let descriptor = ModDescriptor::parse(text, Path::new("ugc_3350890356.mod")).expect("parse");
    assert_eq!(descriptor.name.as_str(), "The Fire Rises");
    assert_eq!(descriptor.replace_paths.len(), 2);
    let tags: Vec<&str> = descriptor.tags.iter().map(|tag| tag.as_str()).collect();
    assert_eq!(tags, vec!["Military", "Gameplay"]);
    assert_eq!(
        descriptor.remote_file_id.as_ref().map(|id| id.as_str()),
        Some("3350890356")
    );
    assert!(
        descriptor
            .path
            .as_ref()
            .is_some_and(|path| path.to_string_lossy().contains("workshop"))
    );
}

#[test]
fn parses_dependencies() {
    let text = br#"
name="A"
dependencies={
    "B"
    "C"
}
"#;
    let descriptor = ModDescriptor::parse(text, Path::new("a.mod")).expect("parse");
    let dependencies: Vec<&str> = descriptor
        .dependencies
        .iter()
        .map(|dependency| dependency.as_str())
        .collect();
    assert_eq!(dependencies, vec!["B", "C"]);
}

#[test]
fn falls_back_to_file_stem_for_name() {
    let descriptor =
        ModDescriptor::parse(b"version=\"1.0\"", Path::new("my_mod.mod")).expect("parse");
    assert_eq!(descriptor.name.as_str(), "my_mod");
}

#[test]
fn rejects_syntax_errors() {
    let error =
        ModDescriptor::parse(b"name=\"broken", Path::new("broken.mod")).expect_err("must fail");
    assert!(matches!(error, DescriptorError::Syntax { .. }));
}

#[test]
fn reads_descriptor_from_disk() {
    let root = std::env::temp_dir().join("typepdx-descriptor-test");
    std::fs::create_dir_all(&root).expect("create dir");
    let path = root.join("descriptor.mod");
    std::fs::write(&path, "name=\"Disk Mod\"\n").expect("write");
    let descriptor = ModDescriptor::from_file(&path).expect("load");
    assert_eq!(descriptor.name.as_str(), "Disk Mod");
    let _ = std::fs::remove_dir_all(&root);
}
