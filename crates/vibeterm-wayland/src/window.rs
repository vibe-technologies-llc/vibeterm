use std::{
    io,
    os::fd::BorrowedFd,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use vibeterm_core::NamedPointer;
use wayland_client::{
    Connection, EventQueue,
    backend::WaylandError,
    globals::{GlobalList, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor,
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    wp::{
        alpha_modifier::v1::client::wp_alpha_modifier_v1::WpAlphaModifierV1,
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::Shape, wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
        presentation_time::client::wp_presentation::WpPresentation,
        primary_selection::zv1::client::zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
        text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        viewporter::client::wp_viewporter::WpViewporter,
    },
    xdg::{
        activation::v1::client::xdg_activation_v1::XdgActivationV1,
        shell::client::{
            xdg_toplevel::{ResizeEdge, XdgToplevel},
            xdg_wm_base::XdgWmBase,
        },
        system_bell::v1::client::xdg_system_bell_v1::XdgSystemBellV1,
        toplevel_drag::v1::client::xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1,
    },
};

use crate::{
    Arrived, Canvas, Carrier, Clipboard, Error, Event, Hung, Result, Sides, Waker,
    carrying::{OfATab, kind_of_a_tab},
    clerk::{Addressee, Clerk},
    keyboard::SetTo,
    pointer::{Pointer, Themes, scale_factor_of},
    state::State,
};

pub const SCALE_ONE: u32 = 120;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerShape {
    #[default]
    Arrow,
    Text,
    Hand,
    Resize(Sides),
    Hidden,
    Named(Shape),
}

impl PointerShape {
    pub fn named(name: &str) -> Option<Self> {
        NamedPointer::named(name).map(Self::from)
    }

    pub(crate) fn shape(self) -> Option<Shape> {
        Some(match self {
            Self::Hidden => return None,
            Self::Arrow => Shape::Default,
            Self::Text => Shape::Text,
            Self::Hand => Shape::Pointer,
            Self::Named(shape) => shape,

            Self::Resize(sides) => match edge_of(sides) {
                ResizeEdge::Top => Shape::NResize,
                ResizeEdge::Bottom => Shape::SResize,
                ResizeEdge::Left => Shape::WResize,
                ResizeEdge::Right => Shape::EResize,
                ResizeEdge::TopLeft => Shape::NwResize,
                ResizeEdge::TopRight => Shape::NeResize,
                ResizeEdge::BottomLeft => Shape::SwResize,
                ResizeEdge::BottomRight => Shape::SeResize,
                _ => Shape::Default,
            },
        })
    }
}

impl From<NamedPointer> for PointerShape {
    fn from(pointer: NamedPointer) -> Self {
        Self::Named(match pointer {
            NamedPointer::Default => Shape::Default,
            NamedPointer::ContextMenu => Shape::ContextMenu,
            NamedPointer::Help => Shape::Help,
            NamedPointer::Pointer => Shape::Pointer,
            NamedPointer::Progress => Shape::Progress,
            NamedPointer::Wait => Shape::Wait,
            NamedPointer::Cell => Shape::Cell,
            NamedPointer::Crosshair => Shape::Crosshair,
            NamedPointer::Text => Shape::Text,
            NamedPointer::VerticalText => Shape::VerticalText,
            NamedPointer::Alias => Shape::Alias,
            NamedPointer::Copy => Shape::Copy,
            NamedPointer::Move => Shape::Move,
            NamedPointer::NoDrop => Shape::NoDrop,
            NamedPointer::NotAllowed => Shape::NotAllowed,
            NamedPointer::Grab => Shape::Grab,
            NamedPointer::Grabbing => Shape::Grabbing,
            NamedPointer::EResize => Shape::EResize,
            NamedPointer::NResize => Shape::NResize,
            NamedPointer::NeResize => Shape::NeResize,
            NamedPointer::NwResize => Shape::NwResize,
            NamedPointer::SResize => Shape::SResize,
            NamedPointer::SeResize => Shape::SeResize,
            NamedPointer::SwResize => Shape::SwResize,
            NamedPointer::WResize => Shape::WResize,
            NamedPointer::EwResize => Shape::EwResize,
            NamedPointer::NsResize => Shape::NsResize,
            NamedPointer::NeswResize => Shape::NeswResize,
            NamedPointer::NwseResize => Shape::NwseResize,
            NamedPointer::ColResize => Shape::ColResize,
            NamedPointer::RowResize => Shape::RowResize,
            NamedPointer::AllScroll => Shape::AllScroll,
            NamedPointer::ZoomIn => Shape::ZoomIn,
            NamedPointer::ZoomOut => Shape::ZoomOut,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Wire {
    connection: Connection,
    set_to: SetTo,
    clerk: Clerk,
    themes: Themes,
}

#[derive(Debug, Default)]
pub struct Opening<'a> {
    pub app_id: &'a str,
    pub title: &'a str,
    pub token: Option<String>,
    pub hung: Option<Hung>,
    pub begins: Begins,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Begins {
    #[default]
    Ordinary,
    Maximized,
    FullScreen,
}

impl Wire {
    pub fn reached(set_to: SetTo) -> Result<Self> {
        Connection::connect_to_env()
            .map(|connection| Self {
                clerk: Clerk::at(&connection),
                themes: Themes::at(&connection),
                connection,
                set_to,
            })
            .map_err(|source| Error::NoCompositor { source })
    }
}

pub struct Window {
    queue: EventQueue<State>,
    state: State,
    canvas: Canvas,
    top: XdgToplevel,
    seat: WlSeat,
    data_manager: WlDataDeviceManager,
    mailed: Receiver<Event>,
    primary: Option<ZwpPrimarySelectionDeviceManagerV1>,
    themes: Themes,
    pointer: Option<Pointer>,
    pointer_shape: Option<(PointerShape, u32, u32)>,
    arriving: Receiver<Arrived>,
    connection: Connection,
    carriers: Option<XdgToplevelDragManagerV1>,
    bell: Option<XdgSystemBellV1>,
    farewell: Vec<Box<dyn FnOnce()>>,
}

impl Window {
    pub fn open(wire: &Wire, opening: Opening<'_>) -> Result<Self> {
        let Opening {
            app_id,
            title,
            token,
            hung,
            begins,
        } = opening;
        let connection = wire.connection.clone();
        let mut farewell: Vec<Box<dyn FnOnce()>> = Vec::new();

        let (globals, mut queue) = registry_queue_init::<State>(&connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let (arrived, arriving) = channel();
        let mut state = State::new(arrived, Waker::new()?, wire.set_to, wire.clerk.clone());

        let compositor: WlCompositor = globals
            .bind(&handle, 4..=6, ())
            .map_err(|_| missing("wl_compositor"))?;
        let base: XdgWmBase = globals
            .bind(&handle, 1..=6, ())
            .map_err(|_| missing("xdg_wm_base"))?;

        state.shapes = globals
            .bind::<WpCursorShapeManagerV1, _, _>(&handle, 1..=1, ())
            .ok();

        let pointer = (state.shapes.is_none() && wire.themes.prepare(&globals))
            .then(|| Pointer::new(wire.themes.clone(), compositor.create_surface(&handle, ())));

        let seat: WlSeat = globals
            .bind(&handle, 5..=9, ())
            .map_err(|_| missing("wl_seat"))?;
        let data_manager: WlDataDeviceManager = globals
            .bind(&handle, 3..=3, ())
            .map_err(|_| missing("wl_data_device_manager"))?;

        let surface = compositor.create_surface(&handle, ());
        let window = base.get_xdg_surface(&surface, &handle, ());
        let top = window.get_toplevel(&handle, ());

        top.set_app_id(app_id.to_owned());
        top.set_title(title.to_owned());

        if let Some(hung) = hung {
            hung.from.hang(&top, hung.at);
        }

        let viewport = globals
            .bind::<WpViewporter, _, _>(&handle, 1..=1, ())
            .ok()
            .map(|viewporter| {
                let viewport = viewporter.get_viewport(&surface, &handle, ());

                viewporter.destroy();
                viewport
            });

        if viewport.is_some()
            && let Ok(scales) = globals.bind::<WpFractionalScaleManagerV1, _, _>(&handle, 1..=1, ())
        {
            let scale = scales.get_fractional_scale(&surface, &handle, ());

            farewell.push(Box::new(move || {
                scale.destroy();
                scales.destroy();
            }));
            state.has_fractional_scale = true;
        }

        if let Ok(buffers) = globals.bind::<ZwpLinuxDmabufV1, _, _>(&handle, 4..=4, ()) {
            let feedback = buffers.get_default_feedback(&handle, ());

            farewell.push(Box::new(move || {
                feedback.destroy();
                buffers.destroy();
            }));
        }

        let veil = globals
            .bind::<WpAlphaModifierV1, _, _>(&handle, 1..=1, ())
            .ok()
            .map(|modifier| {
                let veil = modifier.get_surface(&surface, &handle, ());

                farewell.push(Box::new(move || modifier.destroy()));
                veil
            });

        let background_effect = globals
            .bind::<ExtBackgroundEffectManagerV1, _, _>(&handle, 1..=1, ())
            .ok()
            .map(|manager| {
                let effect = manager.get_background_effect(&surface, &handle, ());

                farewell.push(Box::new(move || manager.destroy()));
                effect
            });

        let primary = globals
            .bind::<ZwpPrimarySelectionDeviceManagerV1, _, _>(&handle, 1..=1, ())
            .ok();
        let inputs = globals
            .bind::<ZwpTextInputManagerV3, _, _>(&handle, 1..=1, ())
            .ok();

        let carriers = globals
            .bind::<XdgToplevelDragManagerV1, _, _>(&handle, 1..=1, ())
            .ok();
        let bell = globals
            .bind::<XdgSystemBellV1, _, _>(&handle, 1..=1, ())
            .ok();

        farewell.push(Box::new(move || base.destroy()));
        state.activation = bound_activation(&globals, &queue);

        if let (Some(activation), Some(token)) = (&state.activation, token) {
            activation.activate(token, &surface);
        }

        let canvas = Canvas {
            connection: connection.clone(),
            surface: surface.clone(),
            window,
            viewport,
            presentation: globals
                .bind::<WpPresentation, _, _>(&handle, 1..=1, ())
                .ok(),
            veil,
            background_effect,
            compositor,
            queue: handle,
            acknowledged: None,
            blurred: None,
            is_under_kwin: is_offered_by_kwin(&globals),
            told: None,
        };

        let (mail, mailed) = channel();

        wire.clerk.serve(
            Addressee {
                surface: surface.clone(),
                mail,
                arrived: state.arrived.clone(),
                waker: state.waker.clone(),
            },
            &seat,
            &data_manager,
            primary.as_ref(),
            inputs.as_ref(),
        );

        if let Some(inputs) = inputs {
            inputs.destroy();
        }

        match begins {
            Begins::Ordinary => {}
            Begins::Maximized => top.set_maximized(),
            Begins::FullScreen => top.set_fullscreen(None),
        }

        surface.commit();
        state.surface = Some(surface);

        while !state.is_configured {
            queue
                .blocking_dispatch(&mut state)
                .map_err(|source| Error::NotUnderstood {
                    source: Box::new(source),
                })?;
        }

        Ok(Self {
            queue,
            state,
            canvas,
            top,
            seat,
            data_manager,
            mailed,
            primary,
            themes: wire.themes.clone(),
            pointer,
            pointer_shape: None,
            arriving,
            connection,
            carriers,
            bell,
            farewell,
        })
    }

    pub fn canvas(&self) -> Canvas {
        self.canvas.clone()
    }

    pub fn wire(&self) -> Wire {
        Wire {
            connection: self.connection.clone(),
            set_to: self.state.keys.set_to,
            clerk: self.state.clerk.clone(),
            themes: self.themes.clone(),
        }
    }

    pub fn waker(&self) -> Waker {
        self.state.waker.clone()
    }

    pub fn main_device(&self) -> Option<u64> {
        self.state.main_device
    }

    pub fn can_tell_the_time(&self) -> bool {
        self.canvas.presentation.is_some()
    }

    pub fn wait(&mut self, until: Option<Instant>) -> Result<Vec<Event>> {
        self.dispatch()?;

        if self.state.events.is_empty() {
            self.sleep(until)?;
            self.dispatch()?;
        }

        if let Some((shape, entered, factor)) = self.pointer_shape
            && self.state.shape.is_none()
            && self.state.pointing.is_over
            && entered == self.state.pointing.entered
            && factor != scale_factor_of(self.state.scale)
        {
            self.point_with(shape);
        }

        let now = Instant::now();

        self.state.repeat_what_is_held(now);

        let (composed, others): (Vec<Event>, Vec<Event>) =
            self.mailed.try_iter().partition(Event::is_composed);

        self.state.events.splice(..0, composed);
        self.state.events.extend(others);
        self.state
            .events
            .extend(self.arriving.try_iter().map(Event::Arrived));
        self.flush()?;

        Ok(std::mem::take(&mut self.state.events))
    }

    fn sleep(&mut self, until: Option<Instant>) -> Result<()> {
        self.flush()?;

        let Some(reading) = self.queue.prepare_read() else {
            return Ok(());
        };

        if self.state.clerk.has_work() {
            return Ok(());
        }

        let next = [until, self.state.repeater.next()]
            .into_iter()
            .flatten()
            .min();
        let longest = next.map(|next| {
            let left = next.saturating_duration_since(Instant::now());

            as_timespec(left)
        });

        let waker = self.state.waker.clone();
        let connection: BorrowedFd<'_> = reading.connection_fd();

        let mut watched = [
            PollFd::from_borrowed_fd(connection, PollFlags::IN),
            PollFd::from_borrowed_fd(waker.fd(), PollFlags::IN),
        ];

        match poll(&mut watched, longest.as_ref()) {
            Ok(_) | Err(Errno::INTR) => {}

            Err(error) => {
                return Err(Error::Waiting {
                    source: error.into(),
                });
            }
        }

        let has_come = !watched[0].revents().is_empty();
        let is_woken = !watched[1].revents().is_empty();

        if is_woken {
            waker.sleep_again();
        }

        if !has_come {
            return Ok(());
        }

        match reading.read() {
            Ok(_) => Ok(()),
            Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(source) => Err(Error::ConnectionLost { source }),
        }
    }

    fn dispatch(&mut self) -> Result<()> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map(|_| ())
            .map_err(|source| Error::NotUnderstood {
                source: Box::new(source),
            })?;
        self.state.clerk.work()
    }

    fn flush(&self) -> Result<()> {
        match self.connection.flush() {
            Ok(()) => Ok(()),
            Err(WaylandError::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => Ok(()),
            Err(source) => Err(Error::ConnectionLost { source }),
        }
    }

    pub fn set_title(&self, title: &str) {
        const LONGEST: usize = 1024;

        let end = (0..=title.len().min(LONGEST))
            .rev()
            .find(|place| title.is_char_boundary(*place))
            .unwrap_or(0);

        self.top.set_title(title[..end].to_owned());
    }

    pub fn can_carry_windows(&self) -> bool {
        self.carriers.is_some()
    }

    pub fn carry_a_tab(&mut self, hangs_itself_at: Option<(i32, i32)>) -> Carrier {
        let handle = self.queue.handle();
        let source = self.data_manager.create_data_source(&handle, OfATab);

        source.offer(kind_of_a_tab());
        source.set_actions(DndAction::Move);

        let carrier = Carrier {
            window: self
                .carriers
                .as_ref()
                .map(|carriers| carriers.get_xdg_toplevel_drag(&source, &handle, ())),
            source,
        };

        if let Some(at) = hangs_itself_at {
            carrier.hang(&self.top, at);
        }

        self.state
            .clerk
            .start_a_drag(&carrier.source, self.surface(), self.state.pressed);
        self.state.carrying.start();
        self.state.carrier = Some(carrier.clone());
        carrier
    }

    pub fn accept_the_drag(&mut self, accepts: bool) {
        self.state.clerk.accept_the_drag(self.surface(), accepts);
    }

    pub fn set_least_size(&self, width: u32, height: u32) {
        self.top.set_min_size(width as i32, height as i32);
    }

    pub fn start_moving(&self) {
        self.top._move(&self.seat, self.state.pressed);
    }

    pub fn start_resizing(&self, sides: Sides) {
        self.top
            .resize(&self.seat, self.state.pressed, edge_of(sides));
    }

    pub fn show_menu(&self, x: i32, y: i32) {
        self.top
            .show_window_menu(&self.seat, self.state.pressed, x, y);
    }

    pub fn minimize(&self) {
        self.top.set_minimized();
    }

    pub fn maximize(&self, on: bool) {
        if on {
            self.top.set_maximized();
        } else {
            self.top.unset_maximized();
        }
    }

    pub fn fill_the_screen(&self, on: bool) {
        if on {
            self.top.set_fullscreen(None);
        } else {
            self.top.unset_fullscreen();
        }
    }

    pub fn point_with(&mut self, shape: PointerShape) {
        let entered = self.state.pointing.entered;
        let factor = scale_factor_of(self.state.scale);

        if self.pointer_shape == Some((shape, entered, factor)) {
            return;
        }

        self.pointer_shape = Some((shape, entered, factor));

        match (shape.shape(), &self.state.shape, &self.state.pointer) {
            (None, _, Some(pointer)) => pointer.set_cursor(entered, None, 0, 0),
            (Some(shape), Some(device), _) => device.set_shape(entered, shape),

            (Some(shape), None, Some(pointer)) => {
                if let Some(fallback) = &mut self.pointer {
                    fallback.show(&self.connection, pointer, entered, shape, factor);
                }
            }

            _ => {}
        }
    }

    pub fn copy(&mut self, clipboard: Clipboard, text: &str) {
        let State { clerk, serial, .. } = &self.state;

        match (clipboard, &self.primary) {
            (Clipboard::Clipboard, _) => clerk.copy(&self.data_manager, text, *serial),
            (Clipboard::Primary, Some(manager)) => clerk.copy_as_primary(manager, text, *serial),
            (Clipboard::Primary, None) => {}
        }
    }

    pub fn paste(&mut self, clipboard: Clipboard) -> Option<String> {
        let State {
            clerk,
            arrived,
            waker,
            ..
        } = &self.state;

        clerk.paste(clipboard, arrived, waker)
    }

    pub fn compose_at(&self, x: i32, y: i32, width: i32, height: i32) {
        self.state
            .clerk
            .compose_at(self.surface(), (x, y, width, height));
    }

    pub fn ask_for_attention(&self) {
        if let Some(activation) = &self.state.activation {
            let token = activation.get_activation_token(&self.queue.handle(), ());

            token.set_surface(self.surface());
            token.commit();
        }
    }

    pub fn can_ring(&self) -> bool {
        self.bell.is_some()
    }

    pub fn ring(&self) {
        if let Some(bell) = &self.bell {
            bell.ring(Some(self.surface()));
        }
    }

    pub fn come_forward(&self, token: String) {
        if let Some(activation) = &self.state.activation {
            activation.activate(token, self.surface());
        }
    }

    fn surface(&self) -> &WlSurface {
        &self.canvas.surface
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if let Some(carrier) = self.state.carrier.take()
            && self.state.carrying.has_dropped
        {
            carrier.let_go();
        }

        if let Some(viewport) = &self.canvas.viewport {
            viewport.destroy();
        }

        if let Some(presentation) = &self.canvas.presentation {
            presentation.destroy();
        }

        if let Some(veil) = &self.canvas.veil {
            veil.destroy();
        }

        if let Some(effect) = &self.canvas.background_effect {
            effect.destroy();
        }

        if let Some(manager) = &self.primary {
            manager.destroy();
        }

        if let Some(carriers) = &self.carriers {
            carriers.destroy();
        }

        if let Some(bell) = &self.bell {
            bell.destroy();
        }

        if let Some(pointer) = self.pointer.take() {
            pointer.release();
        }

        self.top.destroy();
        self.canvas.window.destroy();
        self.surface().destroy();
        self.state.release();
        self.seat.release();

        for last in self.farewell.drain(..) {
            last();
        }

        let _ = self.connection.flush();
    }
}

fn is_offered_by_kwin(globals: &GlobalList) -> bool {
    globals.contents().with_list(|offered| {
        offered
            .iter()
            .any(|global| global.interface == "org_kde_kwin_server_decoration_palette_manager")
    })
}

fn bound_activation(globals: &GlobalList, queue: &EventQueue<State>) -> Option<XdgActivationV1> {
    globals.bind(&queue.handle(), 1..=1, ()).ok()
}

const fn missing(interface: &'static str) -> Error {
    Error::NotOffered { interface }
}

const fn edge_of(sides: Sides) -> ResizeEdge {
    match sides {
        Sides {
            left: true,
            top: true,
            ..
        } => ResizeEdge::TopLeft,
        Sides {
            right: true,
            top: true,
            ..
        } => ResizeEdge::TopRight,
        Sides {
            left: true,
            bottom: true,
            ..
        } => ResizeEdge::BottomLeft,
        Sides {
            right: true,
            bottom: true,
            ..
        } => ResizeEdge::BottomRight,
        Sides { left: true, .. } => ResizeEdge::Left,
        Sides { right: true, .. } => ResizeEdge::Right,
        Sides { top: true, .. } => ResizeEdge::Top,
        Sides { bottom: true, .. } => ResizeEdge::Bottom,
        _ => ResizeEdge::None,
    }
}

fn as_timespec(left: Duration) -> Timespec {
    Timespec {
        tv_sec: i64::try_from(left.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: left.subsec_nanos().into(),
    }
}
