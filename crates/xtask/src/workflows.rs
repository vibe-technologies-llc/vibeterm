const USES: &str = "uses:";
const LOCAL: &str = "./";
const DIGITS_OF_A_COMMIT: usize = 40;
const PARTS_OF_A_VERSION: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loose {
    pub line: usize,
    pub action: String,
}

pub fn loose_actions(workflow: &str) -> Vec<Loose> {
    workflow
        .lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let action = used(line)?;

            (!is_held(action)).then(|| Loose {
                line: at + 1,
                action: action.to_owned(),
            })
        })
        .collect()
}

fn used(line: &str) -> Option<&str> {
    let entry = line.trim_start();
    let entry = entry.strip_prefix("- ").unwrap_or(entry).trim_start();
    let named = entry.strip_prefix(USES)?.split_whitespace().next()?;

    Some(named.trim_matches(['"', '\'']))
}

fn is_held(action: &str) -> bool {
    if action.starts_with(LOCAL) {
        return true;
    }

    action
        .rsplit_once('@')
        .is_some_and(|(_, held)| is_commit(held) || is_whole_version(held))
}

fn is_commit(held: &str) -> bool {
    held.len() == DIGITS_OF_A_COMMIT && held.chars().all(|digit| digit.is_ascii_hexdigit())
}

fn is_whole_version(held: &str) -> bool {
    held.strip_prefix('v').is_some_and(|numbers| {
        numbers.split('.').count() == PARTS_OF_A_VERSION
            && numbers
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|digit| digit.is_ascii_digit()))
    })
}
