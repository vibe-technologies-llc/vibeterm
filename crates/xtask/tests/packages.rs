use std::path::Path;

use xtask::{flatpak, source};

const DECLARED_IN: [(&str, &str); 3] = [
    ("packaging/vibeterm.spec", "Version:"),
    ("packaging/release/PKGBUILD", "_version="),
    ("packaging/release/bin/PKGBUILD", "_version="),
];
const BUILT_BY: [&str; 6] = [
    "packaging/PKGBUILD",
    "packaging/release/PKGBUILD",
    "packaging/vibeterm.spec",
    "packaging/deb/build.sh",
    "packaging/tarball.sh",
    "packaging/flatpak/org.vibeterm.Vibeterm.yml",
];
const TRAINED: &str = "sh packaging/trained.sh cargo build ";
const SPEC: &str = "packaging/vibeterm.spec";
const DEB: &str = "packaging/deb/build.sh";
const MONOSPACE_OF_FEDORA: [&str; 6] = [
    "adwaita-mono-fonts",
    "dejavu-sans-mono-fonts",
    "google-noto-sans-mono-fonts",
    "google-noto-sans-mono-vf-fonts",
    "jetbrains-mono-fonts",
    "liberation-mono-fonts",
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

fn is_trained(recipe: &str) -> bool {
    let mut builds = recipe
        .lines()
        .filter(|line| line.contains("cargo build "))
        .peekable();

    builds.peek().is_some() && builds.all(|line| line.contains(TRAINED))
}

fn required<'a>(spec: &'a str, tag: &str) -> impl Iterator<Item = &'a str> {
    spec.lines()
        .filter_map(move |line| line.strip_prefix(tag))
        .map(str::trim)
}

fn asks_for_a_monospace_font(spec: &str) -> bool {
    required(spec, "Requires:").any(|wanted| {
        let alternatives = wanted
            .strip_prefix('(')
            .and_then(|inner| inner.strip_suffix(')'))
            .unwrap_or(wanted);

        alternatives
            .split(" or ")
            .all(|font| MONOSPACE_OF_FEDORA.contains(&font))
    })
}

fn asks_for_the_compiler(spec: &str) -> bool {
    ["cargo", "rust"]
        .iter()
        .all(|tool| required(spec, "BuildRequires:").any(|wanted| wanted == *tool))
}

fn provides_a_terminal_it_does_not_register(recipe: &str) -> bool {
    recipe.contains("Provides: x-terminal-emulator") && !recipe.contains("update-alternatives")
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
fn every_recipe_builds_by_a_profile() {
    for path in BUILT_BY {
        assert!(is_trained(&read(path)), "{path}");
    }
}

#[test]
fn a_recipe_with_a_build_of_its_own_or_with_none_is_told_apart() {
    assert!(is_trained(
        "  sh packaging/trained.sh cargo build --release\n"
    ));
    assert!(!is_trained("cargo build --release\n"));
    assert!(!is_trained(
        "sh packaging/trained.sh cargo build --release\ncargo build --release\n"
    ));
    assert!(!is_trained("make\n"));
}

#[test]
fn the_rpm_asks_for_a_monospace_font_and_for_the_compiler() {
    let spec = read(SPEC);

    assert!(asks_for_a_monospace_font(&spec));
    assert!(asks_for_the_compiler(&spec));
}

#[test]
fn a_font_of_any_kind_or_a_compiler_half_asked_for_is_told_apart() {
    assert!(asks_for_a_monospace_font(
        "Requires: (dejavu-sans-mono-fonts or liberation-mono-fonts)\n"
    ));
    assert!(!asks_for_a_monospace_font("Requires: font(:lang=en)\n"));
    assert!(!asks_for_a_monospace_font(
        "Requires: (dejavu-sans-mono-fonts or dejavu-sans-fonts)\n"
    ));
    assert!(!asks_for_a_monospace_font(
        "Recommends: dejavu-sans-mono-fonts\n"
    ));
    assert!(!asks_for_the_compiler("BuildRequires: cargo\n"));
    assert!(!asks_for_the_compiler(
        "BuildRequires: rust-srpm-macros\nBuildRequires: cargo\n"
    ));
}

#[test]
fn the_deb_provides_no_terminal_it_does_not_register() {
    assert!(!provides_a_terminal_it_does_not_register(&read(DEB)));
}

#[test]
fn a_terminal_provided_and_never_registered_is_told_apart() {
    assert!(provides_a_terminal_it_does_not_register(
        "printf 'Provides: x-terminal-emulator\\n'\n"
    ));
    assert!(!provides_a_terminal_it_does_not_register(
        "printf 'Provides: x-terminal-emulator\\n'\nupdate-alternatives --install\n"
    ));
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
