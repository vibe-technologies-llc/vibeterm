use wayland_client::{
    Connection, Proxy, QueueHandle,
    protocol::{wl_region::WlRegion, wl_surface::WlSurface},
};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    wp::{
        alpha_modifier::v1::client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1,
        presentation_time::client::wp_presentation::WpPresentation,
        viewporter::client::wp_viewport::WpViewport,
    },
    xdg::shell::client::xdg_surface::XdgSurface,
};

use crate::{state::State, window::SCALE_ONE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub serial: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub margins: Margins,
    pub grip: u32,
    pub scale: u32,
    pub is_opaque: bool,
    pub blur_radius: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BlurRect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    radius: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Margins {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Margins {
    pub fn all(length: u32) -> Self {
        Self {
            left: length,
            right: length,
            top: length,
            bottom: length,
        }
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct Canvas {
    pub(crate) connection: Connection,
    pub(crate) surface: WlSurface,
    pub(crate) window: XdgSurface,
    pub(crate) viewport: Option<WpViewport>,
    pub(crate) presentation: Option<WpPresentation>,
    pub(crate) veil: Option<WpAlphaModifierSurfaceV1>,
    pub(crate) background_effect: Option<ExtBackgroundEffectSurfaceV1>,
    pub(crate) compositor: wayland_client::protocol::wl_compositor::WlCompositor,
    pub(crate) queue: QueueHandle<State>,
    pub(crate) acknowledged: Option<u32>,
    pub(crate) blurred: Option<BlurRect>,
    pub(crate) is_under_kwin: bool,
    pub(crate) told: Option<Shown>,
}

impl Canvas {
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn surface(&self) -> &WlSurface {
        &self.surface
    }

    pub fn prepare(&mut self, shown: &Shown, wants_the_time: bool) {
        if self.told.as_ref() != Some(shown) {
            self.tell(shown);
            self.told = Some(*shown);
        }

        self.ask_when_seen(wants_the_time);
    }

    fn tell(&mut self, shown: &Shown) {
        let Margins {
            left,
            right,
            top,
            bottom,
        } = shown.margins;

        let whole = (shown.width + left + right, shown.height + top + bottom);

        self.window.set_window_geometry(
            left as i32,
            top as i32,
            shown.width as i32,
            shown.height as i32,
        );

        if let Some(serial) = shown.serial
            && self.acknowledged != shown.serial
        {
            self.window.ack_configure(serial);
            self.acknowledged = shown.serial;
        }

        match &self.viewport {
            Some(viewport) => viewport.set_destination(whole.0 as i32, whole.1 as i32),

            None if self.surface.version() >= 3 => {
                self.surface
                    .set_buffer_scale((shown.scale / SCALE_ONE).max(1) as i32);
            }

            None => {}
        }

        let touched = self.region();
        let grip = |margin: u32| margin.min(shown.grip);

        touched.add(
            (left - grip(left)) as i32,
            (top - grip(top)) as i32,
            (shown.width + grip(left) + grip(right)) as i32,
            (shown.height + grip(top) + grip(bottom)) as i32,
        );
        self.surface.set_input_region(Some(&touched));
        touched.destroy();

        if shown.is_opaque {
            let opaque = self.region();

            opaque.add(0, 0, whole.0 as i32, whole.1 as i32);
            self.surface.set_opaque_region(Some(&opaque));
            opaque.destroy();
        } else {
            self.surface.set_opaque_region(None);
        }

        if let Some(effect) = &self.background_effect {
            let wanted = shown.blur_radius.map(|radius| BlurRect {
                left: left as i32,
                top: top as i32,
                width: shown.width as i32,
                height: shown.height as i32,
                radius,
            });

            if wanted != self.blurred {
                match wanted {
                    Some(blur) => {
                        let region = self.region();

                        for (x, y, width, height) in rects_to_blur(blur, self.is_under_kwin) {
                            region.add(x, y, width, height);
                        }

                        effect.set_blur_region(Some(&region));
                        region.destroy();
                    }

                    None => effect.set_blur_region(None),
                }

                self.blurred = wanted;
            }
        }
    }

    pub fn show_through(&self, presence: f32) {
        if let Some(veil) = &self.veil {
            veil.set_multiplier((f64::from(presence.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32);
        }
    }

    pub fn ask_when_seen(&self, wants_the_time: bool) {
        self.surface.frame(&self.queue, ());

        if wants_the_time && let Some(presentation) = &self.presentation {
            presentation.feedback(&self.surface, &self.queue, ());
        }
    }

    fn region(&self) -> WlRegion {
        self.compositor.create_region(&self.queue, ())
    }
}

fn rects_to_blur(body: BlurRect, is_under_kwin: bool) -> Vec<(i32, i32, i32, i32)> {
    let rounded_at = |left, top| rounded_rects(left, top, body.width, body.height, body.radius);

    let mut rects = rounded_at(body.left, body.top);

    if is_under_kwin && (body.left, body.top) != (0, 0) {
        rects.extend(rounded_at(0, 0));
    }

    rects
}

fn rounded_rects(
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    radius: u32,
) -> Vec<(i32, i32, i32, i32)> {
    if width <= 0 || height <= 0 {
        return Vec::new();
    }

    let radius = (radius as i32).min(width / 2).min(height / 2);

    if radius <= 0 {
        return vec![(left, top, width, height)];
    }

    let mut rects = Vec::new();
    let r = f64::from(radius);

    for row in 0..radius {
        let dy = r - (f64::from(row) + 0.5);
        let dx = (r * r - dy * dy).max(0.0).sqrt();
        let inset = (r - dx).ceil() as i32;
        let span = width - 2 * inset;

        if span > 0 {
            rects.push((left + inset, top + row, span, 1));
            rects.push((left + inset, top + height - 1 - row, span, 1));
        }
    }

    let middle = height - 2 * radius;

    if middle > 0 {
        rects.push((left, top + radius, width, middle));
    }

    rects
}

#[cfg(test)]
mod tests {
    use super::{BlurRect, Margins, rects_to_blur, rounded_rects};

    const WIDTH: i32 = 200;
    const HEIGHT: i32 = 100;
    const RADIUS: i32 = 12;

    fn margins_of_windows() -> [Margins; 5] {
        let floating = Margins::all(24);

        [
            floating,
            Margins {
                left: 0,
                ..floating
            },
            Margins { top: 0, ..floating },
            Margins {
                right: 0,
                bottom: 0,
                ..floating
            },
            Margins::default(),
        ]
    }

    fn body_within(margins: Margins) -> BlurRect {
        BlurRect {
            left: margins.left as i32,
            top: margins.top as i32,
            width: WIDTH,
            height: HEIGHT,
            radius: RADIUS as u32,
        }
    }

    fn assert_straight_parts_are_covered(rects: &[(i32, i32, i32, i32)], origin: (i32, i32)) {
        for row in 0..HEIGHT {
            for column in 0..WIDTH {
                let is_in_a_corner = !(RADIUS..WIDTH - RADIUS).contains(&column)
                    && !(RADIUS..HEIGHT - RADIUS).contains(&row);
                let (x, y) = (origin.0 + column, origin.1 + row);

                let is_covered = rects.iter().any(|&(left, top, width, height)| {
                    (left..left + width).contains(&x) && (top..top + height).contains(&y)
                });

                assert!(is_in_a_corner || is_covered, "{column}, {row} of the body");
            }
        }
    }

    #[test]
    fn kwin_that_reads_the_region_from_the_frame_blurs_the_whole_body() {
        for margins in margins_of_windows() {
            let rects = rects_to_blur(body_within(margins), true);

            assert_straight_parts_are_covered(&rects, (0, 0));
        }
    }

    #[test]
    fn kwin_that_reads_the_region_from_the_surface_blurs_the_whole_body() {
        for margins in margins_of_windows() {
            let body = body_within(margins);
            let rects = rects_to_blur(body, true);

            assert_straight_parts_are_covered(&rects, (body.left, body.top));
        }
    }

    #[test]
    fn elsewhere_than_in_kwin_the_region_is_the_body_alone() {
        for margins in margins_of_windows() {
            let body = body_within(margins);

            assert_eq!(
                rects_to_blur(body, false),
                rounded_rects(body.left, body.top, WIDTH, HEIGHT, RADIUS as u32)
            );
        }
    }

    #[test]
    fn a_blur_region_never_leaves_the_surface() {
        for margins in margins_of_windows() {
            let wide = WIDTH + (margins.left + margins.right) as i32;
            let high = HEIGHT + (margins.top + margins.bottom) as i32;

            for is_under_kwin in [false, true] {
                let rects = rects_to_blur(body_within(margins), is_under_kwin);

                assert!(
                    rects.iter().all(|&(x, y, w, h)| {
                        x >= 0 && y >= 0 && x + w <= wide && y + h <= high
                    })
                );
            }
        }
    }

    #[test]
    fn a_square_blur_region_is_one_rectangle_over_the_body() {
        assert_eq!(rounded_rects(24, 24, 800, 500, 0), [(24, 24, 800, 500)]);
    }

    #[test]
    fn a_rounded_blur_region_trims_the_corners_and_stays_within_the_body() {
        let rects = rounded_rects(24, 24, 200, 100, 12);

        assert!(rects.len() > 1);
        assert!(rects.iter().all(|&(x, y, w, h)| {
            x >= 24 && y >= 24 && w > 0 && h > 0 && x + w <= 224 && y + h <= 124
        }));

        let top = rects.iter().find(|&&(_, y, _, _)| y == 24).unwrap();
        let middle = rects.iter().find(|&&(_, y, _, _)| y == 36).unwrap();
        let bottom = rects.iter().find(|&&(_, y, _, h)| y + h == 124).unwrap();

        assert!(top.0 > 24 && top.2 < 200);
        assert_eq!(*middle, (24, 36, 200, 76));
        assert_eq!((bottom.0, bottom.2), (top.0, top.2));
    }

    #[test]
    fn a_blur_region_clamps_a_radius_larger_than_half_the_body() {
        let rects = rounded_rects(0, 0, 10, 10, 20);

        assert!(!rects.is_empty());
        assert!(rects.iter().all(|&(x, y, w, h)| {
            x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= 10 && y + h <= 10
        }));
    }
}
