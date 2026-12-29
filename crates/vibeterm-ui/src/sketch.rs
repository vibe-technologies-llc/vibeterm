use vibeterm_core::Rgb;

use crate::{Along, Entrance, Glider, Icon, Measure, Moving, Rect, Shape, Size, Tint, Wear};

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

    pub fn ring(&mut self, rect: Rect, radius: f32) {
        let away = self.of(3.0);

        self.border(
            rect.inset(-away),
            self.wear.accent_ink,
            if radius > 0.0 { radius + away } else { 0.0 },
            self.of(2.0).max(1.0),
        );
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

    pub fn clip_to(&mut self, rect: Option<Rect>) {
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
            lifted: None,
        });
    }

    pub fn enter(&mut self, who: Entrance, from: (f32, f32)) {
        let from = (self.of(from.0), self.of(from.1));

        self.moving(Moving::Enter { who, from });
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
