use vibeterm_vt::{Found, Leading, OwnPattern, OwnPatterns, OwnSeen, Terminal};

use crate::fed;

const PLACE: &str = "https://example.org/{}";

fn patterns(said: &[(&str, &str, bool)]) -> OwnPatterns {
    let (patterns, passed_over) =
        OwnPatterns::of(said.iter().map(|(name, pattern, leads)| OwnPattern {
            name: (*name).to_owned(),
            pattern: (*pattern).to_owned(),
            leads_to: leads.then(|| PLACE.to_owned()),
        }));

    assert_eq!(passed_over, []);

    patterns
}

fn found(terminal: &Terminal, patterns: &OwnPatterns, only_leading: bool) -> Vec<Found> {
    patterns.put_among(
        &terminal.lines_seen(),
        only_leading,
        terminal.everything_found(),
    )
}

fn told(found: &[Found]) -> Vec<String> {
    found
        .iter()
        .map(|found| match found {
            Found::Address(link) => link.address.clone(),
            Found::Commit(link) => format!("commit {}", link.address),
            Found::Path(paths) => format!("path {}", paths[0].path),
            Found::Own(own) => format!("own {}", own.link.address),
        })
        .collect()
}

fn own(found: &[Found]) -> Vec<&OwnSeen> {
    found
        .iter()
        .filter_map(|found| match found {
            Found::Own(own) => Some(own),
            _ => None,
        })
        .collect()
}

#[test]
fn ones_own_find_wins_over_a_built_in_one_it_overlaps_and_over_nothing_else() {
    let terminal = fed(
        80,
        3,
        "a https://a.org/T-12 src/T-3.rs 515ee35\r\nhttps://b.org T-4",
    );
    let tickets = patterns(&[("ticket", r"T-\d+", false)]);

    let all = found(&terminal, &tickets, false);

    assert_eq!(
        told(&all),
        [
            "own T-12",
            "own T-3",
            "commit 515ee35",
            "https://b.org",
            "own T-4",
        ]
    );
    assert_eq!(
        told(&found(&terminal, &tickets, true)),
        told(&terminal.everything_found())
    );
}

#[test]
fn of_two_of_ones_own_the_first_to_begin_then_the_longer_then_the_name_wins() {
    let terminal = fed(40, 2, "abcdef xyz qq");
    let three = patterns(&[
        ("d", "bcd", false),
        ("c", "abc", false),
        ("b", "xy", false),
        ("a", "xyz", false),
        ("f", "qq", true),
        ("e", "qq", false),
    ]);

    let all = found(&terminal, &three, false);

    assert_eq!(told(&all), ["own abc", "own xyz", "own qq"]);
    assert_eq!(own(&all)[2].leads_to, None);
}

#[test]
fn the_group_leads_and_the_whole_match_is_shown() {
    let terminal = fed(40, 2, "see #42 and !7");
    let both = patterns(&[("issue", r"#(\d+)", true), ("merge", r"!\d+", true)]);

    let all = found(&terminal, &both, false);
    let leads: Vec<(&str, &str)> = own(&all)
        .iter()
        .map(|own| {
            let Leading { put_in, .. } = own.leads_to.as_ref().unwrap();

            (own.link.address.as_str(), put_in.as_str())
        })
        .collect();

    assert_eq!(leads, [("#42", "42"), ("!7", "!7")]);
}

#[test]
fn a_wrapped_line_is_matched_as_one_and_no_match_goes_past_its_end() {
    let terminal = fed(6, 6, "ab JIRA-123456\r\nJIRA-\r\n7");
    let tickets = patterns(&[("ticket", r"JIRA-\d+$", false)]);

    let all = found(&terminal, &tickets, false);

    assert_eq!(told(&all), ["own JIRA-123456"]);

    let top = terminal.first_line_seen();

    assert_eq!(
        own(&all)[0].link.on,
        [(top, 3..6), (top + 1, 0..6), (top + 2, 0..2)]
    );
}

#[test]
fn wide_and_joined_letters_keep_their_columns() {
    let terminal = fed(40, 2, "漢字 #漢7 e\u{301}e\u{301} #8   ");
    let issues = patterns(&[("issue", r"#\D?\d$|#\D?\d", false)]);
    let decomposed = patterns(&[("e", "(e\u{301})+", false)]);

    let all = found(&terminal, &issues, false);
    let top = terminal.first_line_seen();

    assert_eq!(told(&all), ["own #漢7", "own #8"]);
    assert_eq!(own(&all)[0].link.on, [(top, 5..9)]);
    assert_eq!(own(&all)[1].link.on, [(top, 13..15)]);
    assert_eq!(
        told(&found(&terminal, &decomposed, false)),
        ["own e\u{301}e\u{301}"]
    );
}

#[test]
fn empty_matches_are_passed_over() {
    let terminal = fed(40, 2, "some words");
    let bounds = patterns(&[("bound", r"\b|words", false)]);

    assert_eq!(told(&found(&terminal, &bounds, false)), [""; 0]);

    let bounds = patterns(&[("bound", r"words|\b", false)]);

    assert_eq!(told(&found(&terminal, &bounds, false)), ["own words"]);
}

#[test]
fn only_what_is_seen_is_labelled() {
    let terminal = fed(10, 2, "#1\r\n#2\r\n#3\r\n#4");
    let issues = patterns(&[("issue", r"#\d", false)]);

    assert_eq!(
        told(&found(&terminal, &issues, false)),
        ["own #3", "own #4"]
    );
}
