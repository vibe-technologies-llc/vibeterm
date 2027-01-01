use vibeterm_config::Strokes;

use crate::{Ink, Measure, Rect, Size, Sketch};

const SHOWN_AS: [(&str, &str); 8] = [
    ("up", "↑"),
    ("down", "↓"),
    ("left", "←"),
    ("right", "→"),
    ("page-up", "pgup"),
    ("page-down", "pgdn"),
    ("plus", "+"),
    ("minus", "-"),
];
const ASIDE: f32 = 5.0;
const GAP: f32 = 2.0;
const BETWEEN: f32 = 6.0;
const TALL: f32 = 18.0;
const THEN: f32 = 12.0;
const THEN_SIGN: &str = ">";

fn keys_of(chord: &str) -> impl Iterator<Item = &str> {
    chord.split('+').map(|key| {
        SHOWN_AS
            .iter()
            .find(|(name, _)| *name == key)
            .map_or(key, |(_, shown)| *shown)
    })
}

fn width_of_a_key(key: &str, measure: &Measure) -> f32 {
    (measure.width_in(Size::Small, key) + 2.0 * measure.of(ASIDE)).max(measure.of(TALL))
}

fn strokes_of(bound: &str) -> Vec<String> {
    bound.parse::<Strokes>().map_or_else(
        |_| vec![bound.to_owned()],
        |strokes| strokes.iter().map(|chord| chord.to_string()).collect(),
    )
}

fn width_of_a_stroke(stroke: &str, measure: &Measure) -> f32 {
    let keys: Vec<f32> = keys_of(stroke)
        .map(|key| width_of_a_key(key, measure))
        .collect();

    keys.iter().sum::<f32>() + measure.of(GAP) * keys.len().saturating_sub(1) as f32
}

pub fn width_of_a_chord(chord: &str, measure: &Measure) -> f32 {
    let strokes = strokes_of(chord);
    let widths: f32 = strokes
        .iter()
        .map(|stroke| width_of_a_stroke(stroke, measure))
        .sum();

    widths + measure.of(THEN) * strokes.len().saturating_sub(1) as f32
}

pub fn width_of_chords<S: AsRef<str>>(chords: &[S], measure: &Measure) -> f32 {
    let widths: Vec<f32> = chords
        .iter()
        .map(|chord| width_of_a_chord(chord.as_ref(), measure))
        .collect();

    widths.iter().sum::<f32>() + measure.of(BETWEEN) * widths.len().saturating_sub(1) as f32
}

pub fn draw_chords<S: AsRef<str>>(
    chords: &[S],
    within: Rect,
    behind: vibeterm_core::Rgb,
    radius: f32,
    on: &mut Sketch<'_>,
) {
    let tall = on.of(TALL).max(on.measure.small.height);
    let top = (within.y + (within.height - tall) / 2.0).round();

    let mut left = within.right() - width_of_chords(chords, on.measure);

    for chord in chords {
        for (place, stroke) in strokes_of(chord.as_ref()).iter().enumerate() {
            if place > 0 {
                let between = Rect::new(left, top, on.of(THEN), tall);

                on.middle(between, THEN_SIGN, Ink::of(on.wear.faint, behind).small());
                left += on.of(THEN);
            }

            for key in keys_of(stroke) {
                let width = width_of_a_key(key, on.measure);
                let rect = Rect::new(left.round(), top, width, tall);

                on.fill(rect, behind, radius);
                on.middle(rect, key, Ink::of(on.wear.text, behind).small());
                left += width + on.of(GAP);
            }

            left -= on.of(GAP);
        }

        left += on.of(BETWEEN);
    }
}

#[cfg(test)]
mod tests {
    use super::{BETWEEN, THEN, width_of_a_chord, width_of_chords};
    use crate::Measure;

    #[test]
    fn the_strokes_of_a_sequence_are_parted_and_measured_with_the_part_between() {
        let measure = Measure::like(1.0, 8.0, 17.0);
        let one = |chord| width_of_a_chord(chord, &measure);

        assert_eq!(one("ctrl+a>c"), one("ctrl+a") + measure.of(THEN) + one("c"));
        assert_eq!(
            width_of_chords(&["ctrl+a>c", "f1"], &measure),
            one("ctrl+a>c") + measure.of(BETWEEN) + one("f1")
        );
        assert_eq!(one("ctrl+>"), one("ctrl+a"));
    }
}
