//! Overlay resolution, file handles and `replace_path` semantics.

use std::fs;
use std::path::Path;

use tpd_project::{FileKind, Layer, LayerKind, Overlay};
use tpd_span::Name;

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write file");
}

fn keys(overlay: &Overlay) -> Vec<String> {
    overlay
        .files()
        .files()
        .iter()
        .map(|file| file.relative.as_str().to_owned())
        .collect()
}

fn layer(kind: LayerKind, root: &Path, replace_paths: Vec<Name>, label: &str) -> Layer {
    Layer::new(kind, root.to_path_buf(), replace_paths, label)
}

#[test]
fn later_layers_override_files() {
    let game = tempfile::tempdir().expect("game");
    let module = tempfile::tempdir().expect("mod");
    write(&game.path().join("common/a.txt"), "game");
    write(&game.path().join("common/b.txt"), "game-b");
    write(&module.path().join("common/a.txt"), "mod");

    let overlay = Overlay::new(vec![
        layer(LayerKind::Game, game.path(), Vec::new(), "game"),
        layer(LayerKind::Mod, module.path(), Vec::new(), "mod"),
    ]);
    assert_eq!(keys(&overlay), vec!["common/a.txt", "common/b.txt"]);

    let files = overlay.files();
    let a = files
        .id("common/a.txt")
        .and_then(|id| files.get(id))
        .expect("a");
    assert_eq!(fs::read_to_string(&a.path).expect("read"), "mod");
    assert_eq!(a.layer.index(), 1);
    assert_eq!(a.kind, FileKind::PdxScript);
    let b = files
        .id("common/b.txt")
        .and_then(|id| files.get(id))
        .expect("b");
    assert_eq!(fs::read_to_string(&b.path).expect("read"), "game-b");
    assert_eq!(b.layer.index(), 0);
}

#[test]
fn replace_path_removes_earlier_files() {
    let game = tempfile::tempdir().expect("game");
    let module = tempfile::tempdir().expect("mod");
    write(&game.path().join("history/states/1.txt"), "game");
    write(&game.path().join("history/countries/AAA.txt"), "game");
    write(&module.path().join("history/states/1.txt"), "mod");

    let overlay = Overlay::new(vec![
        layer(LayerKind::Game, game.path(), Vec::new(), "game"),
        layer(
            LayerKind::Mod,
            module.path(),
            vec![Name::new("history/states")],
            "mod",
        ),
    ]);
    assert_eq!(
        keys(&overlay),
        vec!["history/countries/AAA.txt", "history/states/1.txt"]
    );
}

#[test]
fn replace_path_without_replacement_still_shadows() {
    let game = tempfile::tempdir().expect("game");
    let module = tempfile::tempdir().expect("mod");
    write(&game.path().join("history/states/1.txt"), "game");
    write(&module.path().join("common/x.txt"), "mod");

    let overlay = Overlay::new(vec![
        layer(LayerKind::Game, game.path(), Vec::new(), "game"),
        layer(
            LayerKind::Mod,
            module.path(),
            vec![Name::new("history/states")],
            "mod",
        ),
    ]);
    assert_eq!(keys(&overlay), vec!["common/x.txt"]);
}

#[test]
fn effective_files_are_sorted_and_use_forward_slashes() {
    let root = tempfile::tempdir().expect("root");
    write(&root.path().join("common/z.txt"), "z");
    write(&root.path().join("common/a.txt"), "a");
    let overlay = Overlay::new(vec![layer(
        LayerKind::Game,
        root.path(),
        Vec::new(),
        "game",
    )]);
    assert_eq!(keys(&overlay), vec!["common/a.txt", "common/z.txt"]);
    for (position, file) in overlay.files().files().iter().enumerate() {
        assert!(!file.relative.as_str().contains('\\'));
        assert_eq!(file.id.index() as usize, position);
    }
}

#[test]
fn file_kinds_are_classified_once() {
    let root = tempfile::tempdir().expect("root");
    write(&root.path().join("common/a.txt"), "a");
    write(&root.path().join("localisation/english/l_english.yml"), "l");
    write(&root.path().join("interface/a.gfx"), "g");
    write(&root.path().join("config/a.cwt"), "c");
    let overlay = Overlay::new(vec![layer(
        LayerKind::Game,
        root.path(),
        Vec::new(),
        "game",
    )]);
    let files = overlay.files();
    assert_eq!(
        files
            .id("localisation/english/l_english.yml")
            .and_then(|id| files.get(id))
            .map(|file| file.kind),
        Some(FileKind::Localisation)
    );
    assert_eq!(
        files
            .id("interface/a.gfx")
            .and_then(|id| files.get(id))
            .map(|file| file.kind),
        Some(FileKind::Gfx)
    );
    assert_eq!(
        files
            .id("config/a.cwt")
            .and_then(|id| files.get(id))
            .map(|file| file.kind),
        Some(FileKind::Cwt)
    );
}

#[test]
fn replace_path_with_backslashes_is_normalized() {
    let game = tempfile::tempdir().expect("game");
    let module = tempfile::tempdir().expect("mod");
    write(&game.path().join("history/states/1.txt"), "game");
    let overlay = Overlay::new(vec![
        layer(LayerKind::Game, game.path(), Vec::new(), "game"),
        layer(
            LayerKind::Mod,
            module.path(),
            vec![Name::new("history\\states\\")],
            "mod",
        ),
    ]);
    assert!(keys(&overlay).is_empty());
}

#[test]
fn layers_expose_labels_and_kinds() {
    let overlay = Overlay::new(vec![Layer::new(
        LayerKind::Game,
        std::path::PathBuf::from("."),
        Vec::new(),
        "game 1.20.0.0",
    )]);
    assert_eq!(overlay.layers()[0].label.as_str(), "game 1.20.0.0");
    assert_eq!(overlay.layers()[0].kind, LayerKind::Game);
    assert_eq!(
        overlay
            .layer_label(tpd_project::LayerId::new(0))
            .map(Name::as_str),
        Some("game 1.20.0.0")
    );
    assert_eq!(
        overlay.layer_kind(tpd_project::LayerId::new(0)),
        Some(LayerKind::Game)
    );
    assert!(!overlay.is_empty());
    assert!(Overlay::default().is_empty());
}
