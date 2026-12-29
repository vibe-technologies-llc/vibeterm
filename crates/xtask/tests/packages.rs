use std::path::Path;

use xtask::source;

const DECLARED_IN: [(&str, &str); 3] = [
    ("packaging/vibeterm.spec", "Version:"),
    ("packaging/release/PKGBUILD", "_version="),
    ("packaging/release/bin/PKGBUILD", "_version="),
];

fn declared(text: &str, after: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(after))
        .map(|version| version.trim().trim_matches('"').to_owned())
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
