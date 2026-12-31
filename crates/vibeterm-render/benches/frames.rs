use std::{
    env,
    num::{NonZeroU16, NonZeroU32},
    sync::Arc,
    time::{Duration, Instant},
};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_font::{Fonts, Lettering, Prose};
use vibeterm_render::{CursorLook, Hand, Marks, Renderer, Scene, Screen};
use vibeterm_theme::{Catalog, DEFAULT};
use vibeterm_ui::{Rect, Wear};
use vibeterm_vk::{Instance, Painter, Wanted};
use vibeterm_vt::{Colours, CursorShape, Settings, Terminal, View};

const HARNESS: &[u8] = include_bytes!("../../vibeterm-vt/tests/recorded/claude-code.bytes");
const SOURCE: &str = include_str!("../src/renderer.rs");
const SIZE: GridSize = GridSize {
    columns: NonZeroU16::new(120).unwrap(),
    rows: NonZeroU16::new(36).unwrap(),
};
const PIXELS: f32 = 16.0;
const INSET: f32 = 8.0;
const LASTS: Duration = Duration::from_millis(700);
const WARMING: usize = 64;

struct Sample {
    name: &'static str,
    before: Vec<u8>,
    each: Vec<Vec<u8>>,
    joins: bool,
}

struct Stand {
    renderer: Renderer,
    terminal: Terminal,
    view: View,
    wear: Wear,
    size: (u32, u32),
}

pub fn main() {
    let wanted = env::args().skip(1).find(|said| !said.starts_with("--"));

    if !can_draw() {
        println!("nothing to draw with");
        return;
    }

    let fonts = Arc::new(Fonts::installed());

    for sample in samples().into_iter().filter(|sample| {
        wanted
            .as_ref()
            .is_none_or(|wanted| sample.name.contains(wanted.as_str()))
    }) {
        if let Some(stand) = Stand::of(&fonts, sample.joins) {
            println!("{}: {:.1} µs a frame", sample.name, stand.pace_of(&sample));
        }
    }
}

pub fn can_draw() -> bool {
    Fonts::installed().monospace().is_ok() && opened().is_some()
}

fn opened() -> Option<Painter> {
    let wanted = Wanted {
        named: env::var("VIBETERM_GPU").ok(),
        ..Wanted::default()
    };

    Instance::open()
        .and_then(|instance| Painter::off_screen(instance, (64, 64), &wanted))
        .ok()
}

fn samples() -> Vec<Sample> {
    let plain: Vec<Vec<u8>> = SOURCE
        .lines()
        .map(|line| format!("{line}\r\n").into_bytes())
        .collect();
    let coloured: Vec<Vec<u8>> = SOURCE.lines().map(coloured).collect();
    let scripts: Vec<Vec<u8>> = (0..64)
        .map(|line| {
            format!(
                "{line} héllo wörld 你好 世界 → λx Ж ñandú 日本語 │ ✓ ──── ▄▀ • Привет, мир\r\n"
            )
            .into_bytes()
        })
        .collect();

    let typed: Vec<Vec<u8>> = (0..64_u8)
        .flat_map(|letter| [vec![b'a' + letter % 26], b"\x08".to_vec()])
        .collect();

    let sample = |name, before: &[Vec<u8>], each: &[Vec<u8>], joins| Sample {
        name,
        before: before.concat(),
        each: each.to_vec(),
        joins,
    };

    vec![
        sample("a letter typed", &coloured[..200], &typed, false),
        sample("plain lines", &plain[..200], &plain, false),
        sample("coloured lines", &coloured[..200], &coloured, false),
        sample("coloured lines, joined", &coloured[..200], &coloured, true),
        sample("other scripts", &scripts, &scripts, false),
        sample("a harness", &[], &[HARNESS.to_vec()], false),
    ]
}

fn coloured(line: &str) -> Vec<u8> {
    let mut said = String::new();

    for (place, word) in line.split_inclusive(' ').enumerate() {
        said.push_str(&format!("\x1b[38;5;{}m{word}", 1 + place * 7 % 200));
    }

    said.push_str("\x1b[m\r\n");
    said.into_bytes()
}

impl Stand {
    fn of(fonts: &Arc<Fonts>, joins: bool) -> Option<Self> {
        let typeface = fonts.monospace().ok()?;
        let hand = Hand {
            interface: Arc::new(Prose::new(
                fonts.interface().unwrap_or_else(|| typeface.clone()),
            )),
            typeface,
            lettering: Lettering::of(PIXELS),
            joins,
            scale: 1.0,
        };
        let renderer = Renderer::new(opened()?, fonts, &hand);
        let cell: CellSize = renderer.metrics().cell;
        let catalog = Catalog::shipped();
        let theme = catalog.theme(DEFAULT).ok()?;

        let settings = Settings {
            size: SIZE,
            cell,
            scrollback_lines: 10_000,
            cursor: CursorShape::Block,
            cursor_blinks: false,
        };
        let colours = Colours {
            foreground: theme.foreground,
            background: theme.background,
            cursor: theme.cursor,
            selection_background: theme.selection,
            selection_foreground: None,
            indexed: std::array::from_fn(|index| theme.indexed(index as u8)),
        };
        let side = |cells: NonZeroU16, cell: NonZeroU32| {
            u32::from(cells.get()) * cell.get() + 2 * INSET as u32
        };

        Some(Self {
            renderer,
            terminal: Terminal::new(settings, colours),
            view: View::new(SIZE, cell),
            wear: Wear::of(theme),
            size: (side(SIZE.columns, cell.width), side(SIZE.rows, cell.height)),
        })
    }

    fn pace_of(mut self, sample: &Sample) -> f64 {
        self.write(&sample.before);

        let mut each = sample.each.iter().cycle();

        for bytes in each.by_ref().take(WARMING) {
            self.write(bytes);
            self.draw();
        }

        let begun = Instant::now();
        let mut taken = Vec::new();

        while begun.elapsed() < LASTS {
            for bytes in each.by_ref().take(WARMING) {
                self.write(bytes);
                taken.push(self.draw());
            }
        }

        taken.sort_unstable();
        taken[taken.len() / 2].as_secs_f64() * 1e6
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut left = bytes;

        while !left.is_empty() {
            left = &left[self.terminal.read(left).length..];
        }

        self.terminal.take_replies();
        self.terminal.take_events();
    }

    fn draw(&mut self) -> Duration {
        self.renderer.painter().wait().expect("a frame that ends");

        let begun = Instant::now();
        let whole = Rect::new(0.0, 0.0, self.size.0 as f32, self.size.1 as f32);

        self.terminal.look(&mut self.view, None);
        self.renderer
            .paint(&Scene {
                size: self.size,
                window: whole,
                radius: 0.0,
                shadow: 0.0,
                opacity: 1.0,
                carded: 0.0,
                wear: &self.wear,
                screens: &[Screen {
                    view: &self.view,
                    on: whole.inset(INSET),
                    within: whole,
                    shown: whole,
                    moved: (0.0, 0.0),
                    veil: 0.0,
                    dim: 0.0,
                    lit: 0.0,
                    together: 0.0,
                    is_over: false,
                    cursor: CursorLook::Solid,
                    cursor_path: None,
                    marks: Some(Marks { margin: INSET }),
                    composing: "",
                }],
                shapes: &[],
            })
            .expect("a frame");

        begun.elapsed()
    }
}
