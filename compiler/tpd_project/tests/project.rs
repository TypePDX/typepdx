//! Project loading: discovery, mod order, warnings and world configuration.

use std::fs;
use std::path::{Path, PathBuf};

use tpd_project::{MapEnvironment, ProjectError, ProjectRequest, load_project_with_env};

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

fn make_mod(root: &Path, name: &str, replace_paths: &[&str]) -> PathBuf {
    let descriptor = format!(
        "name=\"{name}\"\n{}",
        replace_paths
            .iter()
            .map(|path| format!("replace_path=\"{path}\"\n"))
            .collect::<String>()
    );
    write(&root.join("descriptor.mod"), &descriptor);
    write(&root.join("common/ideas/ideas.txt"), "ideas = { }");
    root.to_path_buf()
}

fn request(game: &Path, mods: Vec<PathBuf>, documents: &Path) -> ProjectRequest {
    ProjectRequest {
        game_dir: Some(game.to_path_buf()),
        mod_paths: mods,
        load_enabled_mods: false,
        documents_dir: Some(documents.to_path_buf()),
    }
}

fn load(request: &ProjectRequest) -> tpd_project::Project {
    load_project_with_env(request, &MapEnvironment::new()).expect("load project")
}

#[test]
fn loads_explicit_mods_in_order() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let documents = tempfile::tempdir().expect("documents");
    let first = tempfile::tempdir().expect("mod1");
    let second = tempfile::tempdir().expect("mod2");
    let first = make_mod(first.path(), "Base Mod", &["common/ideas"]);
    let second = make_mod(second.path(), "Overlay Mod", &[]);

    let project = load(&request(game.path(), vec![first, second], documents.path()));
    assert_eq!(project.mods.len(), 2);
    assert_eq!(
        project
            .mods
            .iter()
            .map(|module| module.descriptor.name.as_str().to_owned())
            .collect::<Vec<_>>(),
        vec!["Base Mod", "Overlay Mod"]
    );
    assert_eq!(
        project
            .world
            .game_version
            .as_ref()
            .map(|version| version.as_str()),
        Some("1.20.0.0")
    );
    let labels: Vec<&str> = project
        .layer_labels()
        .iter()
        .map(|label| label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec!["game 1.20.0.0", "mod:Base Mod", "mod:Overlay Mod"]
    );
    assert!(project.warnings.is_empty());
    assert!(
        project
            .overlay
            .effective_files()
            .iter()
            .any(|file| file.relative.as_str() == "common/ideas/ideas.txt")
    );
}

#[test]
fn missing_mod_is_a_warning() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(
        game.path(),
        vec![PathBuf::from("Z:/definitely/not/here")],
        documents.path(),
    ));
    assert!(project.mods.is_empty());
    assert_eq!(project.warnings.len(), 1);
    assert!(project.warnings[0].as_str().contains("skipping mod"));
}

#[test]
fn duplicate_mod_roots_are_loaded_once() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let documents = tempfile::tempdir().expect("documents");
    let module = tempfile::tempdir().expect("mod");
    let root = make_mod(module.path(), "One Mod", &[]);
    let project = load(&request(
        game.path(),
        vec![root.clone(), root.join("descriptor.mod")],
        documents.path(),
    ));
    assert_eq!(project.mods.len(), 1);
    assert!(project.warnings.is_empty());
}

#[test]
fn mod_directory_without_descriptor_uses_directory_name() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let documents = tempfile::tempdir().expect("documents");
    let module = tempfile::tempdir().expect("mod");
    fs::create_dir_all(module.path().join("common")).expect("common");
    let project = load(&request(
        game.path(),
        vec![module.path().to_path_buf()],
        documents.path(),
    ));
    let expected = module
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .expect("temp name");
    assert_eq!(project.mods[0].descriptor.name.as_str(), expected);
}

#[test]
fn enabled_mods_are_appended_from_dlc_load() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let documents = tempfile::tempdir().expect("documents");
    let explicit = tempfile::tempdir().expect("explicit");
    let enabled = tempfile::tempdir().expect("enabled");
    let explicit_root = make_mod(explicit.path(), "Explicit", &[]);
    let enabled_root = make_mod(enabled.path(), "Enabled", &[]);

    write(
        &documents.path().join("dlc_load.json"),
        r#"{ "enabled_mods": ["mod/ugc_1.mod"], "disabled_dlcs": ["Man the Guns"] }"#,
    );
    write(
        &documents.path().join("mod/ugc_1.mod"),
        &format!("name=\"Enabled\"\npath=\"{}\"\n", enabled_root.display()),
    );

    let mut spec = request(game.path(), vec![explicit_root], documents.path());
    spec.load_enabled_mods = true;
    let project = load(&spec);
    assert_eq!(project.mods.len(), 2);
    assert_eq!(project.mods[1].descriptor.name.as_str(), "Enabled");
    assert_eq!(project.world.disabled_dlcs[0].as_str(), "Man the Guns");
}

#[test]
fn enabled_mods_without_documents_are_a_warning() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    let mut spec = request(game.path(), Vec::new(), Path::new(""));
    spec.documents_dir = None;
    spec.load_enabled_mods = true;
    let project = load_project_with_env(&spec, &MapEnvironment::new()).expect("project");
    assert!(
        project
            .warnings
            .iter()
            .any(|warning| warning.as_str().contains("documents folder not found"))
    );
}

#[test]
fn invalid_game_root_is_an_error() {
    let temp = tempfile::tempdir().expect("temp");
    let spec = request(temp.path(), Vec::new(), temp.path());
    let error = load_project_with_env(&spec, &MapEnvironment::new()).expect_err("must fail");
    assert!(matches!(error, ProjectError::InvalidGameRoot { .. }));
}

#[test]
fn version_is_optional() {
    let game = tempfile::tempdir().expect("game");
    fs::create_dir_all(game.path().join("common")).expect("common");
    fs::create_dir_all(game.path().join("events")).expect("events");
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(game.path(), Vec::new(), documents.path()));
    assert!(project.game.version.is_none());
    assert_eq!(project.layer_labels()[0].as_str(), "game");
}

#[test]
fn dependencies_are_loaded_before_dependents() {
    let root = tempfile::tempdir().expect("root");
    fake_game(root.path());
    let dependency = root.path().join("mods/dependency");
    write(&dependency.join("descriptor.mod"), "name=\"Dependency\"\n");
    let dependent = root.path().join("mods/dependent");
    write(
        &dependent.join("descriptor.mod"),
        "name=\"Dependent\"\ndependencies={ \"Dependency\" }\n",
    );
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(
        root.path(),
        vec![dependent, dependency],
        documents.path(),
    ));
    let names: Vec<&str> = project
        .mods
        .iter()
        .map(|module| module.descriptor.name.as_str())
        .collect();
    assert_eq!(names, vec!["Dependency", "Dependent"]);
    assert!(
        !project
            .warnings
            .iter()
            .any(|warning| warning.as_str().contains("cycle"))
    );
}

#[test]
fn missing_dependency_is_a_warning() {
    let root = tempfile::tempdir().expect("root");
    fake_game(root.path());
    let module = root.path().join("mods/dependent");
    write(
        &module.join("descriptor.mod"),
        "name=\"Dependent\"\ndependencies={ \"Absent\" }\n",
    );
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(root.path(), vec![module], documents.path()));
    assert!(
        project
            .warnings
            .iter()
            .any(|warning| warning.as_str().contains("Absent")),
        "{:?}",
        project.warnings
    );
}

#[test]
fn dlc_directories_are_overlay_layers() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    write(
        &game
            .path()
            .join("dlc/dcl036/interface/bba_ideas_characters.gfx"),
        "spriteTypes = { }\n",
    );
    write(
        &game.path().join("integrated_dlc/idle/interface/idle.gfx"),
        "spriteTypes = { }\n",
    );
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(game.path(), Vec::new(), documents.path()));
    let labels: Vec<&str> = project
        .layer_labels()
        .iter()
        .map(|label| label.as_str())
        .collect();
    assert_eq!(labels[0], "game 1.20.0.0");
    assert!(labels.contains(&"dlc:dcl036"), "{labels:?}");
    assert!(labels.contains(&"dlc:idle"), "{labels:?}");
    let file = project
        .overlay
        .effective_files()
        .iter()
        .find(|file| file.relative.as_str() == "interface/bba_ideas_characters.gfx")
        .expect("dlc file visible");
    assert_eq!(
        project.layer_label(file.layer).map(|label| label.as_str()),
        Some("dlc:dcl036")
    );
}

#[test]
fn mods_override_dlc_content() {
    let game = tempfile::tempdir().expect("game");
    fake_game(game.path());
    write(
        &game.path().join("dlc/dcl036/interface/shared.gfx"),
        "game = dlc\n",
    );
    let module = tempfile::tempdir().expect("mod");
    write(&module.path().join("descriptor.mod"), "name=\"Test Mod\"\n");
    write(&module.path().join("interface/shared.gfx"), "mod = yes\n");
    let documents = tempfile::tempdir().expect("documents");
    let project = load(&request(
        game.path(),
        vec![module.path().to_path_buf()],
        documents.path(),
    ));
    let file = project
        .overlay
        .effective_files()
        .iter()
        .find(|file| file.relative.as_str() == "interface/shared.gfx")
        .expect("file");
    assert_eq!(
        project.layer_label(file.layer).map(|label| label.as_str()),
        Some("mod:Test Mod")
    );
}
