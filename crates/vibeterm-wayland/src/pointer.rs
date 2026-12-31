use std::{collections::HashMap, env, sync::Arc};

use parking_lot::Mutex;
use wayland_client::{
    Connection, EventQueue, delegate_noop,
    globals::GlobalList,
    protocol::{wl_pointer::WlPointer, wl_shm::WlShm, wl_surface::WlSurface},
};
use wayland_cursor::{CursorImageBuffer, CursorTheme};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

use crate::window::SCALE_ONE;

const DEFAULT_THEME: &str = "default";
const DEFAULT_SIZE: u32 = 24;

#[derive(Debug)]
struct Shm;

delegate_noop!(Shm: ignore WlShm);

#[derive(Debug)]
struct Shelf {
    queue: EventQueue<Shm>,
    shm: Option<WlShm>,
    by_scale: HashMap<u32, Option<CursorTheme>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Themes {
    shelf: Arc<Mutex<Shelf>>,
}

impl Themes {
    pub fn at(connection: &Connection) -> Self {
        Self {
            shelf: Arc::new(Mutex::new(Shelf {
                queue: connection.new_event_queue(),
                shm: None,
                by_scale: HashMap::new(),
            })),
        }
    }

    pub fn prepare(&self, globals: &GlobalList) -> bool {
        let mut shelf = self.shelf.lock();

        if shelf.shm.is_none() {
            shelf.shm = globals
                .bind::<WlShm, _, _>(&shelf.queue.handle(), 1..=2, ())
                .ok();
        }

        shelf.shm.is_some()
    }

    fn image(
        &self,
        connection: &Connection,
        shape: Shape,
        scale: u32,
    ) -> Option<CursorImageBuffer> {
        let mut shelf = self.shelf.lock();

        let _ = shelf.queue.dispatch_pending(&mut Shm);

        let shm = shelf.shm.clone()?;
        let theme = shelf.by_scale.entry(scale).or_insert_with(|| {
            let (name, size) = configured_theme();
            let scaled = size.saturating_mul(scale).max(1);

            CursorTheme::load_from_name(connection, shm, &name, scaled).ok()
        });

        first_image(theme.as_mut()?, shape)
    }
}

#[derive(Debug)]
pub(crate) struct Pointer {
    themes: Themes,
    surface: WlSurface,
}

impl Pointer {
    pub fn new(themes: Themes, surface: WlSurface) -> Self {
        Self { themes, surface }
    }

    pub fn show(
        &mut self,
        connection: &Connection,
        pointer: &WlPointer,
        serial: u32,
        shape: Shape,
        scale: u32,
    ) {
        let Some(image) = self.themes.image(connection, shape, scale) else {
            return;
        };
        let Some((buffer_scale, hotspot_x, hotspot_y)) =
            buffer_layout(image.dimensions(), image.hotspot(), scale)
        else {
            return;
        };
        let (width, height) = image.dimensions();

        self.surface.set_buffer_scale(buffer_scale);
        self.surface.attach(Some(&image), 0, 0);
        self.surface
            .damage_buffer(0, 0, width as i32, height as i32);
        self.surface.commit();
        pointer.set_cursor(serial, Some(&self.surface), hotspot_x, hotspot_y);
    }

    pub fn release(self) {
        self.surface.destroy();
    }
}

pub(crate) fn scale_factor_of(scale: u32) -> u32 {
    scale.max(SCALE_ONE).div_ceil(SCALE_ONE)
}

pub(crate) fn names_for(shape: Shape) -> &'static [&'static str] {
    match shape {
        Shape::Default => &["default", "left_ptr"],
        Shape::ContextMenu => &["context-menu", "default", "left_ptr"],
        Shape::Help => &[
            "help",
            "question_arrow",
            "left_ptr_help",
            "default",
            "left_ptr",
        ],
        Shape::Pointer => &["pointer", "hand2", "hand1", "default", "left_ptr"],
        Shape::Progress => &[
            "progress",
            "left_ptr_watch",
            "half-busy",
            "default",
            "left_ptr",
        ],
        Shape::Wait => &["wait", "watch", "default", "left_ptr"],
        Shape::Cell => &["cell", "plus", "default", "left_ptr"],
        Shape::Crosshair => &["crosshair", "cross", "tcross", "default", "left_ptr"],
        Shape::Text => &["text", "xterm", "ibeam", "default", "left_ptr"],
        Shape::VerticalText => &["vertical-text", "text", "xterm", "default", "left_ptr"],
        Shape::Alias => &["alias", "dnd-link", "link", "default", "left_ptr"],
        Shape::Copy => &["copy", "dnd-copy", "default", "left_ptr"],
        Shape::Move => &["move", "dnd-move", "fleur", "default", "left_ptr"],
        Shape::NoDrop => &[
            "no-drop",
            "dnd-no-drop",
            "forbidden",
            "crossed_circle",
            "default",
            "left_ptr",
        ],
        Shape::NotAllowed => &[
            "not-allowed",
            "crossed_circle",
            "forbidden",
            "default",
            "left_ptr",
        ],
        Shape::Grab => &["grab", "openhand", "hand1", "default", "left_ptr"],
        Shape::Grabbing => &["grabbing", "closedhand", "dnd-none", "default", "left_ptr"],
        Shape::EResize => &[
            "e-resize",
            "right_side",
            "sb_h_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::NResize => &[
            "n-resize",
            "top_side",
            "sb_v_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::NeResize => &["ne-resize", "top_right_corner", "default", "left_ptr"],
        Shape::NwResize => &["nw-resize", "top_left_corner", "default", "left_ptr"],
        Shape::SResize => &[
            "s-resize",
            "bottom_side",
            "sb_v_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::SeResize => &["se-resize", "bottom_right_corner", "default", "left_ptr"],
        Shape::SwResize => &["sw-resize", "bottom_left_corner", "default", "left_ptr"],
        Shape::WResize => &[
            "w-resize",
            "left_side",
            "sb_h_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::EwResize => &[
            "ew-resize",
            "sb_h_double_arrow",
            "h_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::NsResize => &[
            "ns-resize",
            "sb_v_double_arrow",
            "v_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::NeswResize => &[
            "nesw-resize",
            "fd_double_arrow",
            "size_bdiag",
            "default",
            "left_ptr",
        ],
        Shape::NwseResize => &[
            "nwse-resize",
            "bd_double_arrow",
            "size_fdiag",
            "default",
            "left_ptr",
        ],
        Shape::ColResize => &[
            "col-resize",
            "split_h",
            "sb_h_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::RowResize => &[
            "row-resize",
            "split_v",
            "sb_v_double_arrow",
            "default",
            "left_ptr",
        ],
        Shape::AllScroll => &["all-scroll", "fleur", "move", "default", "left_ptr"],
        Shape::ZoomIn => &["zoom-in", "default", "left_ptr"],
        Shape::ZoomOut => &["zoom-out", "default", "left_ptr"],
        _ => &["default", "left_ptr"],
    }
}

fn first_image(theme: &mut CursorTheme, shape: Shape) -> Option<CursorImageBuffer> {
    for name in names_for(shape) {
        if let Some(cursor) = theme.get_cursor(name)
            && cursor.image_count() > 0
        {
            return Some(cursor[0].clone());
        }
    }

    None
}

fn configured_theme() -> (String, u32) {
    let name = env::var("XCURSOR_THEME")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_THEME.to_owned());
    let size = env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|size| size.parse::<u32>().ok())
        .filter(|size| *size > 0)
        .unwrap_or(DEFAULT_SIZE);

    (name, size)
}

fn buffer_layout(
    dimensions: (u32, u32),
    hotspot: (u32, u32),
    scale: u32,
) -> Option<(i32, i32, i32)> {
    let (width, height) = dimensions;

    if width == 0 || height == 0 {
        return None;
    }

    let scale = scale.max(1);
    let buffer_scale = if width.is_multiple_of(scale) && height.is_multiple_of(scale) {
        scale
    } else {
        1
    };
    let hotspot_x = (hotspot.0 / buffer_scale) as i32;
    let hotspot_y = (hotspot.1 / buffer_scale) as i32;

    Some((buffer_scale as i32, hotspot_x, hotspot_y))
}

#[cfg(test)]
mod tests {
    use vibeterm_core::NamedPointer;
    use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

    use super::{buffer_layout, names_for, scale_factor_of};
    use crate::{PointerShape, SCALE_ONE, Sides};

    const ALL_SHAPES: [Shape; 34] = [
        Shape::Default,
        Shape::ContextMenu,
        Shape::Help,
        Shape::Pointer,
        Shape::Progress,
        Shape::Wait,
        Shape::Cell,
        Shape::Crosshair,
        Shape::Text,
        Shape::VerticalText,
        Shape::Alias,
        Shape::Copy,
        Shape::Move,
        Shape::NoDrop,
        Shape::NotAllowed,
        Shape::Grab,
        Shape::Grabbing,
        Shape::EResize,
        Shape::NResize,
        Shape::NeResize,
        Shape::NwResize,
        Shape::SResize,
        Shape::SeResize,
        Shape::SwResize,
        Shape::WResize,
        Shape::EwResize,
        Shape::NsResize,
        Shape::NeswResize,
        Shape::NwseResize,
        Shape::ColResize,
        Shape::RowResize,
        Shape::AllScroll,
        Shape::ZoomIn,
        Shape::ZoomOut,
    ];

    #[test]
    fn every_pointer_shape_finds_a_name_and_ends_on_the_arrow() {
        let edges = [
            Sides {
                left: true,
                ..Sides::default()
            },
            Sides {
                right: true,
                ..Sides::default()
            },
            Sides {
                top: true,
                ..Sides::default()
            },
            Sides {
                bottom: true,
                ..Sides::default()
            },
            Sides {
                left: true,
                top: true,
                ..Sides::default()
            },
            Sides {
                right: true,
                top: true,
                ..Sides::default()
            },
            Sides {
                left: true,
                bottom: true,
                ..Sides::default()
            },
            Sides {
                right: true,
                bottom: true,
                ..Sides::default()
            },
        ];

        let mut shapes = vec![PointerShape::Arrow, PointerShape::Text, PointerShape::Hand];

        shapes.extend(edges.into_iter().map(PointerShape::Resize));
        shapes.extend(ALL_SHAPES.into_iter().map(PointerShape::Named));

        for pointer_shape in shapes {
            let shape = pointer_shape.shape().expect("a visible shape");
            let names = names_for(shape);

            assert!(!names.is_empty(), "{pointer_shape:?}");
            assert!(
                names.ends_with(&["default", "left_ptr"]),
                "{pointer_shape:?}: {names:?}"
            );
        }

        assert_eq!(PointerShape::Hidden.shape(), None);

        for (pointer, expected) in NamedPointer::ALL.into_iter().zip(ALL_SHAPES) {
            assert_eq!(
                PointerShape::named(pointer.name()),
                Some(PointerShape::Named(expected)),
                "{pointer:?}"
            );
            assert_eq!(
                PointerShape::from(pointer),
                PointerShape::Named(expected),
                "{pointer:?}"
            );
        }
    }

    #[test]
    fn a_fractional_scale_rounds_up_to_a_whole_buffer_scale() {
        assert_eq!(scale_factor_of(0), 1);
        assert_eq!(scale_factor_of(SCALE_ONE), 1);
        assert_eq!(scale_factor_of(SCALE_ONE + 30), 2);
        assert_eq!(scale_factor_of(SCALE_ONE * 2), 2);
        assert_eq!(scale_factor_of(SCALE_ONE * 2 + 1), 3);
    }

    #[test]
    fn an_image_whose_size_is_not_a_multiple_of_the_scale_falls_back_to_scale_one() {
        assert_eq!(buffer_layout((48, 48), (10, 14), 2), Some((2, 5, 7)));
        assert_eq!(buffer_layout((32, 32), (10, 14), 3), Some((1, 10, 14)));
        assert_eq!(buffer_layout((0, 24), (0, 0), 1), None);
    }
}
