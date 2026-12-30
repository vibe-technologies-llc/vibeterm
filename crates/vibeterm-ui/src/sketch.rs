use std::{
    any::type_name,
    hash::{DefaultHasher, Hash, Hasher},
};

use vibeterm_core::Rgb;

use crate::{
    Along, Coming, Entrance, Glider, Icon, Measure, Moving, Rect, Shape, Size, Tint, Wear, mixed,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub colour: Rgb,
    pub behind: Rgb,
    pub size: Size,
    pub is_bold: bool,
}

#[derive(Debug)]
pub struct Sketch<'a> {
    pub wear: &'a Wear,
    pub measure: &'a Measure,
    pub shapes: Vec<Shape>,
    pub clip: Option<Rect>,
    pub composing: &'a str,
    pub typed_at: Option<Rect>,
}

impl Ink {
    pub const fn of(colour: Rgb, behind: Rgb) -> Self {
        Self {
            colour,
            behind,
            size: Size::Plain,
            is_bold: false,
        }
    }

    pub const fn small(self) -> Self {
        self.sized(Size::Small)
    }

    pub const fn sized(self, size: Size) -> Self {
        Self { size, ..self }
    }

    pub const fn bold(self) -> Self {
        self.bold_if(true)
    }

    pub const fn bold_if(self, is_bold: bool) -> Self {
        Self { is_bold, ..self }
    }
}

impl<'a> Sketch<'a> {
    pub fn new(wear: &'a Wear, measure: &'a Measure) -> Self {
        Self {
            wear,
            measure,
            shapes: Vec::new(),
            clip: None,
            composing: "",
            typed_at: None,
        }
    }

    pub fn of(&self, length: f32) -> f32 {
        self.measure.of(length)
    }

    pub fn thin(&self) -> f32 {
        self.of(1.0).max(1.0)
    }

    pub fn fill(&mut self, rect: Rect, colour: Rgb, radius: f32) {
        self.faded(rect, colour, 1.0, radius);
    }

    pub fn faded(&mut self, rect: Rect, colour: Rgb, opacity: f32, radius: f32) {
        self.shapes.push(Shape::Fill {
            rect,
            tint: Tint::solid(colour).faded(opacity),
            radius,
        });
    }

    pub fn border(&mut self, rect: Rect, colour: Rgb, radius: f32, width: f32) {
        self.shapes.push(Shape::Border {
            rect,
            tint: Tint::solid(colour),
            radius,
            width,
        });
    }

    pub fn ring(&mut self, who: Glider, rect: Rect, radius: f32) {
        let away = self.of(3.0);

        self.moving(Moving::Ring {
            who,
            rect: rect.inset(-away),
            tint: Tint::solid(self.wear.accent_ink),
            radius: if radius > 0.0 { radius + away } else { 0.0 },
            width: self.of(2.0).max(1.0),
        });
    }

    pub fn glow(&mut self, who: impl Hash, rect: Rect, colour: Rgb, radius: f32, is_on: bool) {
        self.moving(Moving::Glow {
            who: named(who),
            rect,
            tint: Tint::solid(colour),
            radius,
            is_on,
        });
    }

    pub fn shade(&mut self, rect: Rect, reach: f32, opacity: f32) {
        self.shapes.push(Shape::Shadow {
            rect,
            reach,
            tint: Tint {
                colour: Rgb::new(0, 0, 0),
                opacity,
            },
        });
    }

    pub fn card(&mut self, rect: Rect, colour: Rgb, radius: f32) {
        self.shade(rect, self.of(22.0), 0.4);
        self.fill(rect, colour, radius);
        self.border(rect, self.wear.line, radius, self.thin());
    }

    fn width_of(&self, text: &str, ink: Ink) -> f32 {
        self.measure.width_as(ink.size, ink.is_bold, text)
    }

    pub fn left(&mut self, rect: Rect, text: &str, ink: Ink) -> f32 {
        let fitted = self
            .measure
            .fitted_as(ink.size, ink.is_bold, text, rect.width);
        let y = self
            .measure
            .letters(ink.size)
            .top_within(rect.y, rect.height);

        self.write(rect.x, y, &fitted, ink);
        self.width_of(&fitted, ink)
    }

    pub fn middle(&mut self, rect: Rect, text: &str, ink: Ink) {
        let width = self.width_of(text, ink).min(rect.width);
        let left = (rect.x + (rect.width - width) / 2.0).round();

        self.left(
            Rect {
                x: left,
                width: width.ceil(),
                ..rect
            },
            text,
            ink,
        );
    }

    pub fn right(&mut self, rect: Rect, text: &str, ink: Ink) -> f32 {
        let width = self.width_of(text, ink).min(rect.width);

        self.left(
            Rect {
                x: rect.right() - width,
                width: width.ceil(),
                ..rect
            },
            text,
            ink,
        )
    }

    pub fn icon(&mut self, rect: Rect, icon: Icon, colour: Rgb, behind: Rgb) {
        self.shapes.push(Shape::Icon {
            rect,
            icon,
            tint: Tint::solid(colour),
            behind,
        });
    }

    pub fn icon_within(&mut self, rect: Rect, side: f32, icon: Icon, colour: Rgb, behind: Rgb) {
        let side = self.of(side);

        self.icon(rect.centered(side, side), icon, colour, behind);
    }

    pub fn dot(&mut self, within: Rect, side: f32, colour: Rgb) {
        let side = self.of(side);

        self.fill(within.centered(side, side), colour, side / 2.0);
    }

    pub fn clip_within(&mut self, rect: Rect) -> Option<Rect> {
        let outer = self.clip;

        self.clip_to(Some(outer.map_or(rect, |outer| rect.shared_with(&outer))));
        outer
    }

    pub fn clip_to(&mut self, rect: Option<Rect>) {
        self.clip = rect;
        self.shapes.push(Shape::ClipTo(rect));
    }

    pub fn moving(&mut self, moving: Moving) {
        self.shapes.push(Shape::Moving(moving));
    }

    pub fn gliding(&mut self, who: Glider, along: Along, rect: Rect, colour: Rgb, radius: f32) {
        self.moving(Moving::Gliding {
            who,
            along,
            rect,
            tint: Tint::solid(colour),
            radius,
            is_held: false,
        });
    }

    pub fn scrolled(&mut self, who: &str, view: Rect, (scrolled, most): (f32, f32), is_held: bool) {
        if most <= 0.0 {
            return;
        }

        let width = self.of(4.0);
        let height = (view.height * view.height / (view.height + most)).max(self.of(24.0));
        let top = view.y + (view.height - height) * scrolled / most;

        self.moving(Moving::Gliding {
            who: Glider::Of(named(("scrolled", who))),
            along: Along::Down,
            rect: Rect::new(
                view.right() - width - self.of(2.0),
                top.round(),
                width,
                height.round(),
            ),
            tint: Tint::solid(mixed(self.wear.ground, self.wear.text, 0.3)),
            radius: width / 2.0,
            is_held,
        });
    }

    pub fn enter(&mut self, who: Entrance, from: (f32, f32)) {
        let from = (self.of(from.0), self.of(from.1));

        self.come(Coming::from(who, from));
    }

    pub fn come(&mut self, coming: Coming) {
        self.moving(Moving::Enter(coming));
    }

    pub fn entered(&mut self) {
        self.moving(Moving::Entered);
    }

    pub fn write(&mut self, x: f32, y: f32, text: &str, ink: Ink) {
        if text.is_empty() {
            return;
        }

        self.shapes.push(Shape::Text {
            x: x.round(),
            y: y.round(),
            text: text.to_owned(),
            size: ink.size,
            tint: Tint::solid(ink.colour),
            behind: ink.behind,
            is_bold: ink.is_bold,
        });
    }
}

pub fn named<Who: Hash>(who: Who) -> u64 {
    let mut hasher = DefaultHasher::new();

    type_name::<Who>().hash(&mut hasher);
    who.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::named;

    #[derive(Hash)]
    struct OfATab(u64);

    #[derive(Hash)]
    struct OfAPane(u64);

    #[test]
    fn two_kinds_of_things_with_the_same_number_have_names_of_their_own() {
        assert_eq!(named((OfATab(1), "work")), named((OfATab(1), "work")));
        assert_ne!(named((OfATab(1), "work")), named((OfATab(2), "work")));
        assert_ne!(named((OfATab(1), "work")), named((OfAPane(1), "work")));
    }
}
