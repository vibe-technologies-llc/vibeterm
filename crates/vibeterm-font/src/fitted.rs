use std::sync::Arc;

use skrifa::{
    GlyphId, MetadataProvider,
    instance::Size,
    outline::{
        DrawSettings, Engine, HintingInstance, HintingOptions, OutlinePen, SmoothMode, Target,
    },
};
use swash::zeno::{Command, Mask, Origin, Placement, Transform, Vector};

use crate::Face;

const MOST_FITTERS: usize = 8;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Hinting {
    None,
    #[default]
    Slight,
    Full,
    Strong,
}

struct Fitter {
    face: Arc<Face>,
    pixels: u32,
    upright: HintingInstance,
    across: Option<HintingInstance>,
}

#[derive(Default)]
pub struct Fitters {
    ready: Vec<Fitter>,
}

#[derive(Default)]
struct Path(Vec<Command>);

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::MoveTo(Vector::new(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::LineTo(Vector::new(x, y)));
    }

    fn quad_to(&mut self, by_x: f32, by_y: f32, x: f32, y: f32) {
        self.0
            .push(Command::QuadTo(Vector::new(by_x, by_y), Vector::new(x, y)));
    }

    fn curve_to(&mut self, one_x: f32, one_y: f32, two_x: f32, two_y: f32, x: f32, y: f32) {
        self.0.push(Command::CurveTo(
            Vector::new(one_x, one_y),
            Vector::new(two_x, two_y),
            Vector::new(x, y),
        ));
    }

    fn close(&mut self) {
        self.0.push(Command::Close);
    }
}

impl Fitters {
    pub fn drawn(
        &mut self,
        face: &Arc<Face>,
        glyph: u16,
        pixels: f32,
        aside: f32,
        hinting: Hinting,
    ) -> Option<(Vec<u8>, Placement)> {
        let place = self.place_of(face, pixels, hinting)?;
        let fitter = &self.ready[place];

        let outline = face
            .outlines()?
            .outline_glyphs()
            .get(GlyphId::from(glyph))?;
        let drawn = |hinting: &HintingInstance| {
            let mut path = Path::default();

            outline
                .draw(DrawSettings::hinted(hinting, false), &mut path)
                .ok()
                .map(|_| path.0)
        };

        let upright = drawn(&fitter.upright)?;
        let fitted = match &fitter.across {
            Some(across) => fitted(&drawn(across)?, &upright)?,
            None => upright.clone(),
        };

        if fitted.is_empty() || !is_of_a_size_to_draw(&fitted, pixels) {
            return None;
        }

        let moved = (middle(&upright) - middle(&fitted)).round();

        let mut pixels = Vec::new();

        let placement = Mask::new(&fitted[..])
            .origin(Origin::BottomLeft)
            .transform(Some(Transform::translation(moved + aside, 0.0)))
            .inspect(|format, width, height| pixels.resize(format.buffer_size(width, height), 0))
            .render_into(&mut pixels, None);

        Some((pixels, placement))
    }

    pub fn clear(&mut self) {
        self.ready.clear();
    }

    fn place_of(&mut self, face: &Arc<Face>, pixels: f32, hinting: Hinting) -> Option<usize> {
        let is_ready =
            |fitter: &Fitter| Arc::ptr_eq(&fitter.face, face) && fitter.pixels == pixels.to_bits();

        if let Some(place) = self.ready.iter().position(is_ready) {
            return Some(place);
        }

        if self.ready.len() == MOST_FITTERS {
            self.ready.remove(0);
        }

        self.ready.push(Fitter::of(face, pixels, hinting)?);

        Some(self.ready.len() - 1)
    }
}

impl Fitter {
    fn of(face: &Arc<Face>, pixels: f32, hinting: Hinting) -> Option<Self> {
        let font = face.outlines()?;
        let outlines = font.outline_glyphs();
        let size = Size::new(pixels);
        let location = font
            .axes()
            .location(face.weight.map(|weight| ("wght", weight)));

        if hinting == Hinting::Slight {
            let by_its_heights = HintingOptions {
                engine: Engine::Auto(None),
                target: SmoothMode::Light.into(),
            };

            return Some(Self {
                face: Arc::clone(face),
                pixels: pixels.to_bits(),
                upright: HintingInstance::new(&outlines, size, &location, by_its_heights).ok()?,
                across: None,
            });
        }

        let by_the_font = HintingOptions {
            engine: Engine::AutoFallback,
            target: Target::Smooth {
                mode: SmoothMode::Lcd,
                symmetric_rendering: false,
                preserve_linear_metrics: true,
            },
        };
        let by_its_stems = HintingOptions {
            engine: Engine::Auto(None),
            target: if hinting == Hinting::Strong {
                Target::Mono
            } else {
                Target::Smooth {
                    mode: SmoothMode::Normal,
                    symmetric_rendering: false,
                    preserve_linear_metrics: false,
                }
            },
        };

        Some(Self {
            face: Arc::clone(face),
            pixels: pixels.to_bits(),
            upright: HintingInstance::new(&outlines, size, &location, by_the_font).ok()?,
            across: Some(HintingInstance::new(&outlines, size, &location, by_its_stems).ok()?),
        })
    }
}

fn fitted(across: &[Command], upright: &[Command]) -> Option<Vec<Command>> {
    let joined = |across: &Vector, upright: &Vector| Vector::new(across.x, upright.y);

    if across.len() != upright.len() {
        return None;
    }

    across
        .iter()
        .zip(upright)
        .map(|pair| {
            Some(match pair {
                (Command::MoveTo(a), Command::MoveTo(b)) => Command::MoveTo(joined(a, b)),
                (Command::LineTo(a), Command::LineTo(b)) => Command::LineTo(joined(a, b)),
                (Command::Close, Command::Close) => Command::Close,

                (Command::QuadTo(a, to_a), Command::QuadTo(b, to_b)) => {
                    Command::QuadTo(joined(a, b), joined(to_a, to_b))
                }

                (Command::CurveTo(a, c, to_a), Command::CurveTo(b, d, to_b)) => {
                    Command::CurveTo(joined(a, b), joined(c, d), joined(to_a, to_b))
                }

                _ => return None,
            })
        })
        .collect()
}

pub fn is_within_reach(at: Vector, pixels: f32) -> bool {
    const MOST_TIMES_THE_SIZE: f32 = 16.0;

    let farthest = pixels * MOST_TIMES_THE_SIZE;

    at.x.abs() <= farthest && at.y.abs() <= farthest
}

fn is_of_a_size_to_draw(path: &[Command], pixels: f32) -> bool {
    path.iter().all(|command| match command {
        Command::MoveTo(to) | Command::LineTo(to) => is_within_reach(*to, pixels),

        Command::QuadTo(by, to) => [by, to].iter().all(|at| is_within_reach(**at, pixels)),

        Command::CurveTo(one, two, to) => [one, two, to]
            .iter()
            .all(|at| is_within_reach(**at, pixels)),

        Command::Close => true,
    })
}

fn middle(path: &[Command]) -> f32 {
    let mut least = f32::MAX;
    let mut most = f32::MIN;

    for command in path {
        let (Command::MoveTo(to)
        | Command::LineTo(to)
        | Command::QuadTo(_, to)
        | Command::CurveTo(_, _, to)) = command
        else {
            continue;
        };

        least = least.min(to.x);
        most = most.max(to.x);
    }

    (least + most) / 2.0
}
