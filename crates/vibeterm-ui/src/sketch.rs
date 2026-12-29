use vibeterm_core::Rgb;

use crate::{Icon, Measure, Rect, Shape, Tint, Wear};

#[derive(Debug)]
pub struct Sketch<'a> {
    pub wear: &'a Wear,
    pub measure: &'a Measure,
    pub shapes: Vec<Shape>,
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

    pub fn fill(&mut self, rect: Rect, colour: Rgb, radius: f32) {
        self.shapes.push(Shape::Fill {
            rect,
            tint: Tint::solid(colour),
            radius,
        });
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

    pub fn card(&mut self, rect: Rect, colour: Rgb, radius: f32) {
        let reach = self.of(18.0);

        self.shapes.push(Shape::Shadow {
            rect,
            reach,
            tint: Tint {
                colour: Rgb::new(0, 0, 0),
                opacity: 0.35,
            },
        });
        self.fill(rect, colour, radius);
        self.border(rect, self.wear.line, radius, self.of(1.0).max(1.0));
    }

    pub fn text(&mut self, x: f32, y: f32, text: &str, colour: Rgb, behind: Rgb) {
        self.write(x, y, text, colour, behind, false);
    }

    pub fn heading(&mut self, x: f32, y: f32, text: &str, colour: Rgb, behind: Rgb) {
        self.write(x, y, text, colour, behind, true);
    }

    pub fn text_within(&mut self, rect: Rect, text: &str, colour: Rgb, behind: Rgb) {
        let fitted = self.measure.fitted(text, rect.width);
        let y = (rect.y + (rect.height - self.measure.letter_height) / 2.0).round();

        self.text(rect.x, y, &fitted, colour, behind);
    }

    pub fn text_centered(&mut self, rect: Rect, text: &str, colour: Rgb, behind: Rgb) {
        let width = self.measure.width_of(text).min(rect.width);
        let within = rect.centered(width.ceil(), rect.height);

        self.text_within(within, text, colour, behind);
    }

    pub fn icon(&mut self, rect: Rect, icon: Icon, colour: Rgb, behind: Rgb) {
        self.shapes.push(Shape::Icon {
            rect,
            icon,
            tint: Tint::solid(colour),
            behind,
        });
    }

    pub fn clip_to(&mut self, rect: Option<Rect>) {
        self.shapes.push(Shape::ClipTo(rect));
    }

    fn write(&mut self, x: f32, y: f32, text: &str, colour: Rgb, behind: Rgb, is_bold: bool) {
        if text.is_empty() {
            return;
        }

        self.shapes.push(Shape::Text {
            x: x.round(),
            y: y.round(),
            text: text.to_owned(),
            tint: Tint::solid(colour),
            behind,
            is_bold,
        });
    }
}
