//! Byte-exact round-trip over committed fixtures and adversarial byte sequences.

use std::path::{Path, PathBuf};

use tpd_syntax::{parse_cwt, parse_pdx, print_verbatim};

fn fixture_dir(kind: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(kind)
}

fn fixtures(kind: &str, extension: &str) -> Vec<PathBuf> {
    let dir = fixture_dir(kind);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .collect();
    paths.sort();
    paths
}

#[test]
fn pdx_fixtures_roundtrip_byte_exactly() {
    let paths = fixtures("pdx", "txt");
    assert!(!paths.is_empty(), "no PDX fixtures found");
    for path in paths {
        let bytes = std::fs::read(&path).expect("read fixture");
        let parse = parse_pdx(&bytes);
        assert!(
            parse.errors().is_empty(),
            "{}: {:?}",
            path.display(),
            parse.errors()
        );
        assert_eq!(
            print_verbatim(&parse),
            bytes,
            "round-trip failed: {}",
            path.display()
        );
    }
}

#[test]
fn cwt_fixtures_roundtrip_byte_exactly() {
    let paths = fixtures("cwt", "cwt");
    assert!(!paths.is_empty(), "no CWT fixtures found");
    for path in paths {
        let bytes = std::fs::read(&path).expect("read fixture");
        let parse = parse_cwt(&bytes);
        assert!(
            parse.errors().is_empty(),
            "{}: {:?}",
            path.display(),
            parse.errors()
        );
        assert_eq!(
            print_verbatim(&parse),
            bytes,
            "round-trip failed: {}",
            path.display()
        );
    }
}

#[test]
fn cst_covers_whole_input() {
    let bytes = b"a = { b = \"c\" } # d\r\n";
    let parse = parse_pdx(bytes);
    assert_eq!(parse.text(), String::from_utf8_lossy(bytes));
}

#[test]
fn roundtrip_empty_input() {
    for bytes in [b"".as_slice(), b"# comment only\n"] {
        assert_eq!(print_verbatim(&parse_pdx(bytes)), bytes);
        assert_eq!(print_verbatim(&parse_cwt(bytes)), bytes);
    }
}

#[test]
fn roundtrip_bom_crlf() {
    let bytes = b"\xEF\xBB\xBFfocus_tree = {\r\n\tid = x # y\r\n}\r\n";
    assert_eq!(print_verbatim(&parse_pdx(bytes)), bytes);
}

#[test]
fn roundtrip_without_trailing_newline() {
    assert_eq!(print_verbatim(&parse_pdx(b"a = b")), b"a = b");
    assert_eq!(print_verbatim(&parse_pdx(b"a = {")), b"a = {");
}

#[test]
fn roundtrip_quotes_and_comments() {
    let bytes = b"create_unit = { division = \"name = \\\"X\\\" owner = GER\" }\n# tail";
    assert_eq!(print_verbatim(&parse_pdx(bytes)), bytes);
}

#[test]
fn roundtrip_latin1_bytes() {
    let bytes = [b'a', 0xFF, 0x80, b'=', 0xC3, b'\n'];
    assert_eq!(print_verbatim(&parse_pdx(&bytes)), bytes);
}

#[test]
fn roundtrip_cwt_samples() {
    let samples: [&[u8]; 2] = [
        b"alias[effect:add_ideas] = <idea>\n## scope = country\ntype[focus] = {\n  path = \"game/common/national_focus\"\n}\n",
        b"alias[effect:x] = idea|value[variable]\n",
    ];
    for bytes in samples {
        assert_eq!(print_verbatim(&parse_cwt(bytes)), bytes);
    }
}

#[test]
fn roundtrip_all_byte_values() {
    let bytes: Vec<u8> = (0_u8..=255).cycle().take(1024).collect();
    assert_eq!(print_verbatim(&parse_pdx(&bytes)), bytes);
}
