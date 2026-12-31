mod drawing;
mod faults;

use std::{
    env,
    num::{NonZeroU16, NonZeroU32},
    sync::Arc,
};

use vibeterm_core::{CellSize, GridSize, Rgb};
use vibeterm_font::{Fonts, Lettering, Prose};
use vibeterm_render::{CursorLook, CursorPath, Hand, Marks, Renderer, Scene, Screen};
use vibeterm_theme::{Catalog, DEFAULT};
use vibeterm_ui::{Rect, Shape, Wear};
use vibeterm_vk::{Instance, Painted, Painter, Wanted};
use vibeterm_vt::{Colours, CursorShape, Settings, Terminal, View};

const COLUMNS: u16 = 40;
const ROWS: u16 = 12;
const PIXELS: f32 = 16.0;
const INSET: f32 = 6.0;

struct Stand {
    renderer: Renderer,
    fonts: Arc<Fonts>,
    hand: Hand,
    terminal: Terminal,
    view: View,
    wear: Wear,
    selection: Rgb,
    cell: CellSize,
    size: (u32, u32),
    cursor_path: Option<CursorPath>,
    shown: Option<Rect>,
    moved: (f32, f32),
    veil: f32,
    lit: f32,
    carded: f32,
    opacity: f32,
    composing: String,
}

impl Stand {
    fn found() -> Option<Self> {
        let is_required =
            |variable: &str| env::var_os(variable).is_some_and(|said| said == "required");
        let fonts = Arc::new(Fonts::installed());
        let wanted = Wanted {
            named: Some("llvmpipe".to_owned()),
            ..Wanted::default()
        };
        let opened = Instance::open_checked()
            .and_then(|instance| Painter::off_screen(instance, (64, 64), &wanted));

        if opened.is_err() && !is_required("VIBETERM_VULKAN_TESTS")
            || fonts.monospace().is_err() && !is_required("VIBETERM_FONT_TESTS")
        {
            return None;
        }

        let typeface = fonts.monospace().unwrap();
        let hand = Hand {
            interface: Arc::new(Prose::new(
                fonts.interface().unwrap_or_else(|| typeface.clone()),
            )),
            typeface,
            lettering: Lettering::of(PIXELS),
            joins: true,
            scale: 1.0,
        };
        let renderer = Renderer::new(opened.unwrap(), &fonts, &hand);
        let cell = renderer.metrics().cell;
        let grid = GridSize {
            columns: NonZeroU16::new(COLUMNS).unwrap(),
            rows: NonZeroU16::new(ROWS).unwrap(),
        };

        let pixels = grid.in_pixels(cell);
        let catalog = Catalog::shipped();
        let theme = catalog.theme(DEFAULT).unwrap();
        let settings = Settings {
            size: grid,
            cell,
            scrollback_lines: 100,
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

        Some(Self {
            renderer,
            fonts,
            hand,
            terminal: Terminal::new(settings, colours),
            view: View::new(grid, cell),
            wear: Wear::of(theme),
            selection: theme.selection,
            cell,
            cursor_path: None,
            shown: None,
            moved: (0.0, 0.0),
            veil: 0.0,
            lit: 0.0,
            carded: 0.0,
            opacity: 1.0,
            composing: String::new(),
            size: (
                pixels.width + 2 * INSET as u32,
                pixels.height + 2 * INSET as u32,
            ),
        })
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut left = bytes;

        while !left.is_empty() {
            let read = self.terminal.read(left);

            left = &left[read.length..];

            if let Some(job) = read.job {
                self.terminal.take_picture(job.done());
            }
        }
    }

    fn write_in_a_larger_hand(&mut self, pixels: f32) {
        self.hand.lettering = Lettering::of(pixels);
        self.renderer.write_with(&self.fonts, &self.hand);
    }

    fn try_draw(&mut self, shapes: &[Shape]) -> vibeterm_render::Result<Vec<[u8; 4]>> {
        self.terminal.look(&mut self.view, None);

        let whole = Rect::new(0.0, 0.0, self.size.0 as f32, self.size.1 as f32);
        let painted = self.renderer.paint(&Scene {
            size: self.size,
            window: whole,
            radius: 0.0,
            shadow: 0.0,
            opacity: self.opacity,
            carded: self.carded,
            wear: &self.wear,
            screens: &[Screen {
                view: &self.view,
                on: whole.inset(INSET),
                within: whole,
                shown: self.shown.unwrap_or(whole),
                moved: self.moved,
                veil: self.veil,
                dim: 0.0,
                lit: self.lit,
                together: 0.0,
                is_over: false,
                cursor: CursorLook::Solid,
                cursor_path: self.cursor_path,
                marks: Some(Marks { margin: INSET }),
                composing: &self.composing,
            }],
            shapes,
        })?;
        let painter = self.renderer.painter();
        let pixels = painter.read_back()?.as_chunks::<4>().0.to_vec();

        assert_eq!(painted, Painted::Shown);
        assert_eq!(painter.complaints(), Vec::<String>::new());

        Ok(pixels)
    }

    fn draw(&mut self, shapes: &[Shape]) -> Vec<[u8; 4]> {
        self.try_draw(shapes).unwrap()
    }

    fn draw_whole(&mut self, shapes: &[Shape]) -> Vec<[u8; 4]> {
        self.renderer.draw_all_again();
        self.view.look_again_at_all();
        self.draw(shapes)
    }

    fn rebuild(&mut self) {
        let wanted = Wanted {
            named: Some("llvmpipe".to_owned()),
            ..Wanted::default()
        };
        let painter = Instance::open_checked()
            .and_then(|instance| Painter::off_screen(instance, self.size, &wanted))
            .unwrap();

        self.renderer = Renderer::new(painter, &self.fonts, &self.hand);
        self.view.look_again_at_all();
    }

    fn middle_of(&self, pixels: &[[u8; 4]], row: u32, column: u32) -> Rgb {
        let middle =
            |cell: NonZeroU32, place: u32| INSET as u32 + place * cell.get() + cell.get() / 2;
        let x = middle(self.cell.width, column);
        let y = middle(self.cell.height, row);

        let [red, green, blue, _] = pixels[(y * self.size.0 + x) as usize];

        Rgb::new(red, green, blue)
    }
}
