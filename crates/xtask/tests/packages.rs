use std::path::Path;

use xtask::{flatpak, source};

const DECLARED_IN: [(&str, &str); 3] = [
    ("packaging/vibeterm.spec", "Version:"),
    ("packaging/release/PKGBUILD", "_version="),
    ("packaging/release/bin/PKGBUILD", "_version="),
];
const METAINFO: &str = "packaging/org.vibeterm.Vibeterm.metainfo.xml";

fn declared(text: &str, after: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(after))
        .map(|version| version.trim().trim_matches('"').to_owned())
}

fn released(metainfo: &str) -> Option<String> {
    let mut rest = metainfo;

    while let Some((_, after)) = rest.split_once("<release") {
        rest = after;

        if !after.starts_with(char::is_whitespace) {
            continue;
        }

        let (tag, _) = after.split_once('>')?;
        let (_, after) = tag.split_once("version=\"")?;
        let (version, _) = after.split_once('"')?;

        return (!version.is_empty()).then(|| version.to_owned());
    }

    None
}

fn read(path: &str) -> String {
    source::read(&crate::root().join(Path::new(path))).expect("a file of the packages")
}

#[test]
fn every_package_is_of_the_version_the_workspace_says() {
    let said = declared(&read("Cargo.toml"), "version = ").expect("a version");

    for (path, after) in DECLARED_IN {
        assert_eq!(declared(&read(path), after).as_ref(), Some(&said), "{path}");
    }

    assert_eq!(
        released(&read(METAINFO)).as_ref(),
        Some(&said),
        "{METAINFO}"
    );
}

#[test]
fn a_version_is_read_with_or_without_quotes() {
    assert_eq!(
        declared("a = 1\nversion = \"1.2.3\"\n", "version = "),
        Some("1.2.3".into())
    );
    assert_eq!(
        declared("Version:   1.2.3\n", "Version:"),
        Some("1.2.3".into())
    );
    assert_eq!(declared("Name: a\n", "Version:"), None);
}

#[test]
fn the_newest_release_of_the_metainfo_is_read() {
    let metainfo = r#"
<releases>
  <release version="0.2.0" date="2026-12-30"/>
  <release version="0.1.0" date="2026-12-29"/>
</releases>
"#;

    assert_eq!(released(metainfo), Some("0.2.0".into()));
    assert_eq!(
        released(r#"<release date="2026-12-30" version="1.0.0"/>"#),
        Some("1.0.0".into())
    );
    assert_eq!(released("<releases></releases>"), None);
    assert_eq!(released(r#"<release date="2026-12-30"/>"#), None);
    assert_eq!(released(r#"<release version=""/>"#), None);
}

#[test]
fn the_flatpak_crate_list_matches_the_lock_file() {
    let root = crate::root();
    let lock_path = root.join("Cargo.lock");
    let lock = source::read(&lock_path).expect("Cargo.lock");

    let expected = flatpak::sources_json(&lock, &lock_path).expect("flatpak sources from lock");
    let actual = source::read(&root.join(flatpak::SOURCES_FILE))
        .expect("packaging/flatpak/cargo-sources.json; run `cargo xtask flatpak-sources`");

    assert_eq!(
        actual, expected,
        "packaging/flatpak/cargo-sources.json disagrees with Cargo.lock; run `cargo xtask flatpak-sources`"
    );
}
