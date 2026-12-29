use crate::{Entrance, Icon, Ink, Rect, Size, Sketch};

const DOT: f32 = 7.0;
const BETWEEN: f32 = 6.0;
const ASIDE: f32 = 11.0;
const GAP: f32 = 8.0;
const ICON: f32 = 14.0;
const CAPS_LOCK: &str = "Caps Lock is on";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secret {
    pub asked: String,
    pub line: u64,
    pub letters: usize,
    pub has_caps_lock: bool,
}

impl Secret {
    pub fn named(said: &str, asked_by: &str) -> String {
        const USUAL: [&str; 2] = ["password", "authenticate"];

        let said = said.trim().trim_end_matches('*').trim_end();
        let said = said.strip_suffix([':', '：']).unwrap_or(said);

        let bare = match said.strip_prefix('[').and_then(|said| said.split_once(']')) {
            Some((_, rest)) => rest.trim_start(),
            None => said,
        };
        let is_usual = bare
            .split_whitespace()
            .next()
            .is_some_and(|word| USUAL.iter().any(|usual| word.eq_ignore_ascii_case(usual)));

        if is_usual || bare.is_empty() {
            format!("Password for {asked_by}")
        } else {
            bare.to_owned()
        }
    }

    pub fn draw(&self, row: Rect, covers: f32, within: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;

        let aside = on.of(ASIDE);
        let gap = on.of(GAP);
        let icon = on.of(ICON);
        let dot = on.of(DOT);
        let step = dot + on.of(BETWEEN);
        let caret = on.of(2.0).max(1.0);

        let left = row.x - on.of(3.0);
        let most = within - left - on.of(8.0);
        let warned = if self.has_caps_lock {
            on.measure.width_in(Size::Small, CAPS_LOCK) + gap
        } else {
            0.0
        };
        let around = 2.0 * aside + icon + 2.0 * gap + caret + warned;

        let asked = on
            .measure
            .fitted(&self.asked, (most - around - step).max(0.0));
        let named = on.measure.width_of(&asked);
        let room = ((most - around - named) / step).max(0.0) as usize;
        let dots = self.letters.min(room);

        let width = (around + named + dots as f32 * step).max(covers + on.of(6.0));
        let height = row.height.max(on.measure.plain.height);

        let pill = Rect::new(
            left,
            (row.y + (row.height - height) / 2.0).round(),
            width.min(most).ceil(),
            height.round(),
        );
        let part = |x: f32, width: f32| Rect { x, width, ..pill };

        on.enter(Entrance::Secret, (0.0, 0.0));
        on.fill(pill, wear.raised, on.of(7.0));
        on.border(pill, wear.line, on.of(7.0), on.thin());
        on.icon_within(
            part(pill.x + aside, icon),
            ICON,
            Icon::Lock,
            wear.accent_ink,
            wear.raised,
        );

        let mut x = pill.x + aside + icon + gap;

        on.left(part(x, named), &asked, Ink::of(wear.text, wear.raised));
        x += named + gap;

        for _ in 0..dots {
            on.dot(part(x, dot), DOT, wear.text);
            x += step;
        }

        let tall = on.measure.plain.capital + 2.0 * on.of(3.0);

        on.fill(part(x, caret).centered(caret, tall), wear.accent_ink, 0.0);

        if self.has_caps_lock {
            on.left(
                part(x + caret + gap, warned),
                CAPS_LOCK,
                Ink::of(wear.warning, wear.raised).small(),
            );
        }

        on.entered();
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_theme::Catalog;

    use super::Secret;
    use crate::{Measure, Rect, Shape, Sketch, Wear};

    #[test]
    fn a_usual_prompt_is_told_by_who_asks_and_any_other_keeps_its_words() {
        for said in [
            "[sudo] password for me: ",
            "[sudo: authenticate] Password: ****",
            "Password:",
        ] {
            assert_eq!(Secret::named(said, "sudo"), "Password for sudo");
        }

        assert_eq!(
            Secret::named("[sudo] Verification code: ", "sudo"),
            "Verification code"
        );
        assert_eq!(Secret::named("Passwort für me:", "su"), "Passwort für me");
    }

    #[test]
    fn a_prompt_covers_what_it_stands_for_and_stays_in_its_room() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = Measure::like(1.0, 8.0, 17.0);
        let row = Rect::new(14.0, 40.0, 600.0, 18.0);

        for (letters, within) in [(0, 620.0), (4, 620.0), (4000, 620.0), (9, 120.0)] {
            let secret = Secret {
                asked: "Password for sudo".to_owned(),
                line: 0,
                letters,
                has_caps_lock: true,
            };
            let mut sketch = Sketch::new(&wear, &measure);

            secret.draw(row, 90.0, within, &mut sketch);

            let pill = sketch
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Border { rect, .. } => Some(*rect),
                    _ => None,
                })
                .unwrap();

            assert!(pill.right() <= within, "{letters} in {within}");
            assert!(pill.x <= row.x && pill.right() >= row.x + 90.0);
            assert!(pill.y <= row.y && pill.bottom() >= row.bottom());
        }
    }
}
