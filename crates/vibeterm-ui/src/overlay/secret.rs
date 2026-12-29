use crate::{Icon, Rect, Sketch};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secret {
    pub asked: String,
    pub line: u64,
    pub letters: usize,
    pub has_caps_lock: bool,
}

impl Secret {
    pub fn named(said: &str, asked_by: &str) -> String {
        let said = said.trim().trim_end_matches('*').trim_end();
        let said = said.strip_suffix([':', '：']).unwrap_or(said);

        let bare = match said.strip_prefix('[').and_then(|said| said.split_once(']')) {
            Some((_, rest)) => rest.trim_start(),
            None => said,
        };

        if bare.is_empty() || bare.eq_ignore_ascii_case("password") {
            return format!("{asked_by} password");
        }

        let mut letters = bare.chars();

        letters
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(letters)
            .collect()
    }

    pub fn draw(&self, row: Rect, cell: f32, on: &mut Sketch<'_>) {
        const CELLS: f32 = 2.0;
        const OF_THE_ROW: f32 = 0.7;

        let wear = *on.wear;
        let side = (row.height * OF_THE_ROW).min(CELLS * cell).round();
        let place = Rect {
            width: CELLS * cell,
            ..row
        };

        on.icon(
            place.centered(side, side),
            Icon::Lock,
            wear.accent_ink,
            wear.ground,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Secret;

    #[test]
    fn a_prompt_keeps_its_words_and_a_bare_one_says_who_asks() {
        for (said, by, named) in [
            (
                "[sudo: authenticate] Password: ****",
                "sudo",
                "sudo password",
            ),
            ("Password:", "su", "su password"),
            ("[sudo] password for me: ", "sudo", "Password for me"),
            ("[sudo] Verification code: ", "sudo", "Verification code"),
            ("Passwort für me:", "su", "Passwort für me"),
            ("New password: ", "passwd", "New password"),
        ] {
            assert_eq!(Secret::named(said, by), named);
        }
    }
}
