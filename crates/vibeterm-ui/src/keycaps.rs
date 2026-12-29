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

pub fn width_of_a_chord(chord: &str, measure: &Measure) -> f32 {
    let keys: Vec<f32> = keys_of(chord)
        .map(|key| width_of_a_key(key, measure))
        .collect();

    keys.iter().sum::<f32>() + measure.of(GAP) * keys.len().saturating_sub(1) as f32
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
        for key in keys_of(chord.as_ref()) {
            let width = width_of_a_key(key, on.measure);
            let rect = Rect::new(left.round(), top, width, tall);

            on.fill(rect, behind, radius);
            on.middle(rect, key, Ink::of(on.wear.text, behind).small());
            left += width + on.of(GAP);
        }

        left += on.of(BETWEEN - GAP);
    }
}
