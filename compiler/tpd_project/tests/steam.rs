//! Steam and Documents discovery.

use std::fs;
use std::path::Path;

use tpd_project::{
    MapEnvironment, ProjectError, discover_game_install, discover_steam_roots, documents_hoi4_dir,
    game_install_from_dir, parse_library_folders, read_dlc_load,
};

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
}

#[test]
fn parses_new_libraryfolders_format() {
    let text = r#"
"libraryfolders"
{
    "0"
    {
        "path"        "C:\\Program Files (x86)\\Steam"
        "label"       ""
        "contentid"   "1"
    }
    "1"
    {
        "path"        "D:\\SteamLibrary"
    }
}
"#;
    assert_eq!(
        parse_library_folders(text),
        vec![
            std::path::PathBuf::from(r"C:\Program Files (x86)\Steam"),
            std::path::PathBuf::from(r"D:\SteamLibrary"),
        ]
    );
}

#[test]
fn parses_old_libraryfolders_format() {
    let text = "\"LibraryFolders\"\n{\n\t\"1\"\t\t\"E:\\\\Games\\\\Steam\"\n}\n";
    assert_eq!(
        parse_library_folders(text),
        vec![std::path::PathBuf::from(r"E:\Games\Steam")]
    );
}

#[test]
fn ignores_non_paths() {
    assert!(parse_library_folders("\"libraryfolders\" { \"0\" { \"label\" \"x\" } }").is_empty());
}

#[test]
fn discovers_game_through_hoi4_dir() {
    let temp = tempfile::tempdir().expect("temp");
    fake_game(temp.path());
    let environment = MapEnvironment::new().with("HOI4_DIR", temp.path().to_string_lossy());
    let install = discover_game_install(&environment).expect("install");
    assert_eq!(install.root, temp.path());
    assert_eq!(
        install.version.as_ref().map(|v| v.as_str()),
        Some("1.20.0.0")
    );
}

#[test]
fn discovers_game_through_steam_library() {
    let temp = tempfile::tempdir().expect("temp");
    fake_game(&temp.path().join("steamapps/common/Hearts of Iron IV"));
    let environment = MapEnvironment::new().with("STEAM_ROOT", temp.path().to_string_lossy());
    let install = discover_game_install(&environment).expect("install");
    assert!(install.root.ends_with("Hearts of Iron IV"));
}

#[test]
fn rejects_invalid_game_root() {
    let temp = tempfile::tempdir().expect("temp");
    let error = game_install_from_dir(temp.path()).expect_err("must reject");
    assert!(matches!(error, ProjectError::InvalidGameRoot { .. }));
}

#[test]
fn environment_steam_root_is_tried_first() {
    let environment = MapEnvironment::new().with("STEAM_ROOT", "Z:/custom/steam");
    let roots = discover_steam_roots(&environment);
    assert_eq!(
        roots.first(),
        Some(&std::path::PathBuf::from("Z:/custom/steam"))
    );
}

#[test]
fn discovers_documents_directory() {
    let temp = tempfile::tempdir().expect("temp");
    let documents = temp
        .path()
        .join("Documents/Paradox Interactive/Hearts of Iron IV");
    fs::create_dir_all(&documents).expect("documents");
    let environment = MapEnvironment::new().with("USERPROFILE", temp.path().to_string_lossy());
    assert_eq!(documents_hoi4_dir(&environment), Some(documents));
}

#[test]
fn reads_dlc_load_json() {
    let temp = tempfile::tempdir().expect("temp");
    write(
        &temp.path().join("dlc_load.json"),
        r#"{ "enabled_mods": ["mod/ugc_1.mod"], "disabled_dlcs": ["Man the Guns"] }"#,
    );
    let load = read_dlc_load(Some(temp.path()));
    assert_eq!(load.enabled_mods, vec!["mod/ugc_1.mod"]);
    assert_eq!(load.disabled_dlcs, vec!["Man the Guns"]);
}

#[test]
fn dlc_load_defaults_are_empty() {
    let load = read_dlc_load(None);
    assert!(load.enabled_mods.is_empty());
    assert!(load.disabled_dlcs.is_empty());
}
