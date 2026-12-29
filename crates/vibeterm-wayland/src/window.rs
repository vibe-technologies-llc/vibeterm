use std::{
    io,
    os::fd::BorrowedFd,
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};
use wayland_client::{
    Connection, EventQueue,
    backend::WaylandError,
    globals::{GlobalList, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor,
        wl_data_device::WlDataDevice,
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::{
    wp::{
        alpha_modifier::v1::client::wp_alpha_modifier_v1::WpAlphaModifierV1,
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::Shape, wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
        presentation_time::client::wp_presentation::WpPresentation,
        primary_selection::zv1::client::{
            zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
            zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1,
        },
        text_input::zv3::client::{
            zwp_text_input_manager_v3::ZwpTextInputManagerV3, zwp_text_input_v3::ZwpTextInputV3,
        },
        viewporter::client::wp_viewporter::WpViewporter,
    },
    xdg::{
        activation::v1::client::xdg_activation_v1::XdgActivationV1,
        shell::client::{
            xdg_toplevel::{ResizeEdge, XdgToplevel},
            xdg_wm_base::XdgWmBase,
        },
        toplevel_drag::v1::client::xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1,
    },
};

use crate::{
    Arrived, Canvas, Carrier, Clipboard, Error, Event, Hung, Result, Sides, Waker,
    carrying::{OfATab, kind_of_a_tab},
    keyboard::SetTo,
    state::State,
    transfer::{self, FILES, Source, TEXT},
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
        Some(Self::Named(match name {
            "default" | "left_ptr" => Shape::Default,
            "context-menu" => Shape::ContextMenu,
            "help" => Shape::Help,
            "pointer" | "hand" => Shape::Pointer,
            "progress" => Shape::Progress,
            "wait" => Shape::Wait,
            "cell" => Shape::Cell,
            "crosshair" => Shape::Crosshair,
            "text" | "xterm" => Shape::Text,
            "vertical-text" => Shape::VerticalText,
            "alias" => Shape::Alias,
            "copy" => Shape::Copy,
            "move" => Shape::Move,
            "no-drop" => Shape::NoDrop,
            "not-allowed" => Shape::NotAllowed,
            "grab" => Shape::Grab,
            "grabbing" => Shape::Grabbing,
            "e-resize" => Shape::EResize,
            "n-resize" => Shape::NResize,
            "ne-resize" => Shape::NeResize,
            "nw-resize" => Shape::NwResize,
            "s-resize" => Shape::SResize,
            "se-resize" => Shape::SeResize,
            "sw-resize" => Shape::SwResize,
            "w-resize" => Shape::WResize,
            "ew-resize" => Shape::EwResize,
            "ns-resize" => Shape::NsResize,
            "nesw-resize" => Shape::NeswResize,
            "nwse-resize" => Shape::NwseResize,
            "col-resize" => Shape::ColResize,
            "row-resize" => Shape::RowResize,
            "all-scroll" => Shape::AllScroll,
            "zoom-in" => Shape::ZoomIn,
            "zoom-out" => Shape::ZoomOut,
            _ => return None,
        }))
    }

    fn shape(self) -> Option<Shape> {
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

#[derive(Clone, Debug)]
pub struct Wire {
    connection: Connection,
    set_to: SetTo,
}

#[derive(Debug, Default)]
pub struct Opening<'a> {
    pub app_id: &'a str,
    pub title: &'a str,
    pub token: Option<String>,
    pub hung: Option<Hung>,
}

impl Wire {
    pub fn reached(set_to: SetTo) -> Result<Self> {
        Connection::connect_to_env()
            .map(|connection| Self { connection, set_to })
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
    data: WlDataDevice,
    primary: Option<(
        ZwpPrimarySelectionDeviceManagerV1,
        ZwpPrimarySelectionDeviceV1,
    )>,
    input: Option<ZwpTextInputV3>,
    pointer_shape: Option<(PointerShape, u32)>,
    arriving: Receiver<Arrived>,
    connection: Connection,
    carriers: Option<XdgToplevelDragManagerV1>,
    farewell: Vec<Box<dyn FnOnce()>>,
}

impl Window {
    pub fn open(wire: &Wire, opening: Opening<'_>) -> Result<Self> {
        let Opening {
            app_id,
            title,
            token,
            hung,
        } = opening;
        let connection = wire.connection.clone();
        let mut farewell: Vec<Box<dyn FnOnce()>> = Vec::new();

        let (globals, mut queue) = registry_queue_init::<State>(&connection)
            .map_err(|source| Error::NoRegistry { source })?;
        let handle = queue.handle();
        let (arrived, arriving) = channel();
        let mut state = State::new(arrived, Waker::new()?, wire.set_to);

        let compositor: WlCompositor = globals
            .bind(&handle, 4..=6, ())
            .map_err(|_| missing("wl_compositor"))?;
        let base: XdgWmBase = globals
            .bind(&handle, 1..=6, ())
            .map_err(|_| missing("xdg_wm_base"))?;

        state.shapes = globals
            .bind::<WpCursorShapeManagerV1, _, _>(&handle, 1..=1, ())
            .ok();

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
            .map(|viewporter| viewporter.get_viewport(&surface, &handle, ()));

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

        let data = data_manager.get_data_device(&seat, &handle, ());
        let primary = globals
            .bind::<ZwpPrimarySelectionDeviceManagerV1, _, _>(&handle, 1..=1, ())
            .ok()
            .map(|manager| {
                let device = manager.get_device(&seat, &handle, ());

                (manager, device)
            });
        let input = globals
            .bind::<ZwpTextInputManagerV3, _, _>(&handle, 1..=1, ())
            .ok()
            .map(|manager| manager.get_text_input(&seat, &handle, ()));

        let carriers = globals
            .bind::<XdgToplevelDragManagerV1, _, _>(&handle, 1..=1, ())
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
            compositor,
            queue: handle,
            acknowledged: None,
        };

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
            data,
            primary,
            input,
            pointer_shape: None,
            arriving,
            connection,
            carriers,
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

        let now = Instant::now();

        self.state.repeat_what_is_held(now);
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

        let next = [until, self.state.repeat.as_ref().map(|held| held.next)]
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
            })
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

        self.data.start_drag(
            Some(&carrier.source),
            self.surface(),
            None,
            self.state.pressed,
        );
        self.state.has_dropped = false;
        self.state.carrier = Some(carrier.clone());
        carrier
    }

    pub fn accept_the_drag(&mut self, accepts: bool) {
        self.state.accept_the_drag(accepts);
    }

    pub fn set_least_size(&self, width: u32, height: u32) {
        self.top.set_min_size(width as i32, height as i32);
    }

    pub fn start_moving(&self) {
        self.top._move(&self.seat, self.state.serial);
    }

    pub fn start_resizing(&self, sides: Sides) {
        self.top
            .resize(&self.seat, self.state.serial, edge_of(sides));
    }

    pub fn show_menu(&self, x: i32, y: i32) {
        self.top
            .show_window_menu(&self.seat, self.state.serial, x, y);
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
        let entered = self.state.entered;

        if self.pointer_shape == Some((shape, entered)) {
            return;
        }

        self.pointer_shape = Some((shape, entered));

        match (shape.shape(), &self.state.shape, &self.state.pointer) {
            (Some(shape), Some(device), _) => device.set_shape(entered, shape),
            (None, _, Some(pointer)) => pointer.set_cursor(entered, None, 0, 0),
            _ => {}
        }
    }

    pub fn copy(&mut self, clipboard: Clipboard, text: &str) {
        let text: Arc<str> = Arc::from(text);
        let handle = self.queue.handle();
        let serial = self.state.serial;

        match clipboard {
            Clipboard::Clipboard => {
                let source = self
                    .data_manager
                    .create_data_source(&handle, Arc::clone(&text));

                for kind in TEXT {
                    source.offer(kind.to_owned());
                }

                self.data.set_selection(Some(&source), serial);
            }

            Clipboard::Primary => {
                let Some((manager, device)) = &self.primary else {
                    return;
                };
                let source = manager.create_source(&handle, Arc::clone(&text));

                for kind in TEXT {
                    source.offer(kind.to_owned());
                }

                device.set_selection(Some(&source), serial);
            }
        }

        self.state.copied.insert(clipboard, text);
    }

    pub fn paste(&mut self, clipboard: Clipboard) -> Option<String> {
        if let Some(text) = self.state.copied.get(&clipboard) {
            return Some(text.to_string());
        }

        let (offer, offered) = self.state.offers.get(&clipboard)?;
        let kind = transfer::preferred(&offered.kinds)?.to_owned();
        let (from, into) = transfer::pipe()?;

        offer.receive(kind.clone(), &into);
        transfer::receive(
            from,
            kind == FILES,
            Source::Pasted(clipboard),
            self.state.arrived.clone(),
            self.state.waker.clone(),
            || {},
        );

        None
    }

    pub fn compose_at(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let place = Some((x, y, width, height));

        if place == self.state.composes_at {
            return;
        }

        if let Some(input) = self.input.as_ref().filter(|_| self.state.has_input_method) {
            self.state.composes_at = place;
            input.set_cursor_rectangle(x, y, width, height);
            input.commit();
        }
    }

    pub fn ask_for_attention(&self) {
        if let Some(activation) = &self.state.activation {
            let token = activation.get_activation_token(&self.queue.handle(), ());

            token.set_surface(self.surface());
            token.commit();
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
            && self.state.has_dropped
        {
            carrier.let_go();
        }

        if let Some(viewport) = &self.canvas.viewport {
            viewport.destroy();
        }

        if let Some(veil) = &self.canvas.veil {
            veil.destroy();
        }

        if let Some(input) = &self.input {
            input.destroy();
        }

        if let Some((manager, device)) = &self.primary {
            device.destroy();
            manager.destroy();
        }

        if let Some(carriers) = &self.carriers {
            carriers.destroy();
        }

        self.top.destroy();
        self.canvas.window.destroy();
        self.surface().destroy();
        self.state.release();
        self.data.release();
        self.seat.release();

        for last in self.farewell.drain(..) {
            last();
        }

        let _ = self.connection.flush();
    }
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
