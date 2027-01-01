use crate::{Action, Config, Keys, Settings, Strokes};

const MANUAL: &str = include_str!("../../../packaging/vibeterm-config.5");
const README: &str = include_str!("../../../README.md");

fn manual_version(page: &str) -> Option<usize> {
    page.lines().find_map(|line| {
        line.strip_prefix(".BR version \" = ")?
            .strip_suffix('"')?
            .parse()
            .ok()
    })
}

fn toml_blocks_in(markdown: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut in_block = false;
    let mut current = String::new();

    for line in markdown.lines() {
        if !in_block {
            if line.trim() == "```toml" {
                in_block = true;
                current.clear();
            }
        } else if line.trim() == "```" {
            in_block = false;
            blocks.push(std::mem::take(&mut current));
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }

    blocks
}

fn manual_example(page: &str) -> Option<String> {
    let after = page.split_once(".SH EXAMPLE\n")?.1;
    let body = after.split_once(".nf\n")?.1.split_once("\n.fi")?.0;

    Some(
        body.replace("\\(dq", "\"")
            .replace("\\(aq", "'")
            .replace("\\-", "-")
            .replace("\\e", "\\"),
    )
}

fn taken_chords(toml_text: &str) -> Vec<(Action, Strokes, Action)> {
    let defaults = Keys::default();
    let settings = Settings::parsed(toml_text).unwrap();

    assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);

    let mut conflicts = Vec::new();

    for &action in Action::ALL {
        if !settings.config.keys.is_said(action) {
            continue;
        }

        for chord in settings.config.keys.of(action) {
            for &other in Action::ALL {
                let is_begun = defaults
                    .of(other)
                    .iter()
                    .any(|theirs| theirs.first() == chord.first());

                if other != action && is_begun {
                    conflicts.push((action, chord, other));
                }
            }
        }
    }

    conflicts
}

#[test]
fn the_manual_names_the_current_settings_version() {
    let current = Config::default().version;

    assert_eq!(manual_version(MANUAL), Some(current));
    assert_ne!(manual_version(".BR version \" = 1\"\n"), Some(current));
    assert_eq!(manual_version(".SH KEYS\n"), None);
}

#[test]
fn every_chord_in_the_readme_and_manual_examples_is_free_or_its_own_actions() {
    let blocks = toml_blocks_in(README);
    let example = manual_example(MANUAL).unwrap();

    assert!(!blocks.is_empty());

    for block in &blocks {
        let conflicts = taken_chords(block);

        assert!(conflicts.is_empty(), "{conflicts:?}");
    }

    let manual_conflicts = taken_chords(&example);

    assert!(manual_conflicts.is_empty(), "{manual_conflicts:?}");

    let breaking = taken_chords("[keys]\nopen-tab = [\"ctrl+shift+t\", \"ctrl+shift+enter\"]\n");

    assert_eq!(breaking.len(), 1);
    assert_eq!(breaking[0].0, Action::OpenTab);
    assert_eq!(breaking[0].2, Action::FillTheTab);

    let begun = taken_chords("[keys]\nopen-tab = \"ctrl+shift+t>ctrl+shift+c\"\n");
    let takes = taken_chords("[keys]\nopen-tab = \"ctrl+shift+c>t\"\n");

    assert!(begun.is_empty(), "{begun:?}");
    assert_eq!(takes.len(), 1);
    assert_eq!(takes[0].2, Action::Copy);
}
