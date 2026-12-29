use vibeterm_core::Rgb;
use vibeterm_theme::Theme;

const WHITE: Rgb = Rgb::new(255, 255, 255);
const BLACK: Rgb = Rgb::new(0, 0, 0);
const TEXT: f32 = 7.0;
const LETTER: f32 = 4.6;
const ACCENT: f32 = 3.0;
const ON_ACCENT: f32 = 4.5;
const OFF: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wear {
    pub ground: Rgb,
    pub floor: Rgb,
    pub bar: Rgb,
    pub raised: Rgb,
    pub lifted: Rgb,
    pub line: Rgb,
    pub off: Rgb,
    pub text: Rgb,
    pub faint: Rgb,
    pub dim: Rgb,
    pub accent: Rgb,
    pub accent_ink: Rgb,
    pub on_accent: Rgb,
    pub together: Rgb,
    pub danger: Rgb,
    pub warning: Rgb,
    pub success: Rgb,
    pub info: Rgb,
}

impl Wear {
    pub fn on_the_way_to(&self, to: &Self, share: f32) -> Self {
        let between = |colour: fn(&Self) -> Rgb| mixed(colour(self), colour(to), share);

        Self {
            ground: between(|wear| wear.ground),
            floor: between(|wear| wear.floor),
            bar: between(|wear| wear.bar),
            raised: between(|wear| wear.raised),
            lifted: between(|wear| wear.lifted),
            line: between(|wear| wear.line),
            off: between(|wear| wear.off),
            text: between(|wear| wear.text),
            faint: between(|wear| wear.faint),
            dim: between(|wear| wear.dim),
            accent: between(|wear| wear.accent),
            accent_ink: between(|wear| wear.accent_ink),
            on_accent: between(|wear| wear.on_accent),
            together: between(|wear| wear.together),
            danger: between(|wear| wear.danger),
            warning: between(|wear| wear.warning),
            success: between(|wear| wear.success),
            info: between(|wear| wear.info),
        }
    }

    pub fn of(theme: &Theme) -> Self {
        let toward_text = |share: f32| mixed(theme.background, theme.foreground, share);
        let bar = toward_text(0.035);
        let raised = toward_text(0.08);
        let lifted = toward_text(0.14);
        let text = legible(theme.foreground, lifted, TEXT);
        let ink = |colour: Rgb| legible(colour, lifted, LETTER);
        let accent = legible(theme.accent, bar, ACCENT);

        let on_accent = [theme.background, text, BLACK, WHITE]
            .into_iter()
            .find(|colour| contrast(*colour, accent) >= ON_ACCENT)
            .unwrap_or(BLACK);

        let danger = ink(theme.normal[1]);
        let warning = ink(theme.normal[3]);
        let info = ink(theme.normal[4]);

        let together = [warning, danger, info]
            .into_iter()
            .find(|colour| apart(*colour, accent) >= 80.0)
            .unwrap_or(danger);

        Self {
            ground: theme.background,
            floor: floor_under(theme),
            bar,
            raised,
            lifted,
            line: toward_text(0.16),
            off: legible(toward_text(0.3), raised, OFF),
            text,
            faint: ink(toward_text(0.62)),
            dim: legible(theme.bright[0], theme.background, LETTER),
            accent,
            accent_ink: ink(theme.accent),
            on_accent,
            together,
            danger,
            warning,
            success: ink(theme.normal[2]),
            info,
        }
    }
}

fn apart(one: Rgb, other: Rgb) -> f32 {
    let red = f32::from(one.red) - f32::from(other.red);
    let green = f32::from(one.green) - f32::from(other.green);
    let blue = f32::from(one.blue) - f32::from(other.blue);

    (red * red + green * green + blue * blue).sqrt()
}

fn floor_under(theme: &Theme) -> Rgb {
    const DEEPER: f32 = 0.28;
    const GREYER: f32 = 0.09;

    let ground = theme.background;

    if contrast(WHITE, ground) > contrast(BLACK, ground) {
        mixed(ground, BLACK, DEEPER)
    } else {
        mixed(ground, theme.foreground, GREYER)
    }
}

fn legible(colour: Rgb, behind: Rgb, least: f32) -> Rgb {
    const STEPS: u8 = 20;

    let toward = if contrast(WHITE, behind) > contrast(BLACK, behind) {
        WHITE
    } else {
        BLACK
    };

    (0..=STEPS)
        .map(|step| mixed(colour, toward, f32::from(step) / f32::from(STEPS)))
        .find(|colour| contrast(*colour, behind) >= least)
        .unwrap_or(toward)
}

pub fn mixed(from: Rgb, to: Rgb, share: f32) -> Rgb {
    let part = |from: u8, to: u8| {
        (f32::from(from) + (f32::from(to) - f32::from(from)) * share).round() as u8
    };

    Rgb::new(
        part(from.red, to.red),
        part(from.green, to.green),
        part(from.blue, to.blue),
    )
}

pub fn contrast(one: Rgb, other: Rgb) -> f32 {
    let one = luminance(one) + 0.05;
    let other = luminance(other) + 0.05;

    one.max(other) / one.min(other)
}

fn luminance(colour: Rgb) -> f32 {
    let part = |part: u8| {
        let value = f32::from(part) / 255.0;

        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * part(colour.red) + 0.7152 * part(colour.green) + 0.0722 * part(colour.blue)
}

#[cfg(test)]
mod tests {
    use vibeterm_theme::Catalog;

    use super::{ACCENT, LETTER, ON_ACCENT, TEXT, Wear, contrast, mixed};

    #[test]
    fn every_theme_shipped_leaves_the_interface_legible() {
        let catalog = Catalog::shipped();

        for name in catalog.names() {
            let wear = Wear::of(catalog.theme(name).unwrap());

            for (what, letter, behind, least) in [
                ("text", wear.text, wear.lifted, TEXT),
                ("faint text", wear.faint, wear.lifted, LETTER),
                ("text in the accent", wear.accent_ink, wear.lifted, LETTER),
                ("text on a warning", wear.ground, wear.warning, LETTER),
                ("text on the accent", wear.on_accent, wear.accent, ON_ACCENT),
                ("the accent", wear.accent, wear.bar, ACCENT),
            ] {
                let found = contrast(letter, behind);

                assert!(found >= least, "{name}: {what} has {found}");
            }
        }
    }

    #[test]
    fn cards_stand_out_from_the_floor_in_every_theme_shipped() {
        let catalog = Catalog::shipped();

        for name in catalog.names() {
            let wear = Wear::of(catalog.theme(name).unwrap());

            assert_ne!(wear.floor, wear.ground, "{name}");
            assert!(contrast(wear.accent, wear.floor) >= 2.5, "{name}");
            assert_ne!(wear.together, wear.accent, "{name}");
            assert!(contrast(wear.together, wear.floor) >= 2.5, "{name}");
        }
    }

    #[test]
    fn a_theme_nobody_can_read_still_has_a_legible_interface() {
        let catalog = Catalog::shipped();
        let mut theme = catalog.theme("vibe-dark").unwrap().clone();

        theme.foreground = mixed(theme.background, theme.foreground, 0.1);
        theme.accent = theme.background;

        let wear = Wear::of(&theme);

        assert!(contrast(wear.text, wear.raised) >= TEXT);
        assert!(contrast(wear.accent, wear.bar) >= ACCENT);
    }
}
