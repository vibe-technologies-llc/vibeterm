use std::{
    collections::HashMap,
    fs::File,
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::FileExt,
    },
    sync::{Arc, mpsc::Sender},
    time::{Duration, Instant},
};

use vibeterm_core::Stroke;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::GlobalListContents,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
        wl_keyboard::{self, WlKeyboard},
        wl_output::WlOutput,
        wl_pointer::{self, Axis, AxisSource, ButtonState, WlPointer},
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
        wl_surface::{self, WlSurface},
    },
};
use wayland_protocols::{
    wp::{
        alpha_modifier::v1::client::{
            wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1,
            wp_alpha_modifier_v1::WpAlphaModifierV1,
        },
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::WpCursorShapeDeviceV1,
            wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::{
            wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            wp_fractional_scale_v1::{self, WpFractionalScaleV1},
        },
        linux_dmabuf::zv1::client::{
            zwp_linux_dmabuf_feedback_v1::{self, ZwpLinuxDmabufFeedbackV1},
            zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
        },
        presentation_time::client::{
            wp_presentation::WpPresentation,
            wp_presentation_feedback::{self, WpPresentationFeedback},
        },
        primary_selection::zv1::client::{
            zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
            zwp_primary_selection_device_v1::{self, ZwpPrimarySelectionDeviceV1},
            zwp_primary_selection_offer_v1::{self, ZwpPrimarySelectionOfferV1},
            zwp_primary_selection_source_v1::{self, ZwpPrimarySelectionSourceV1},
        },
        text_input::zv3::client::{
            zwp_text_input_manager_v3::ZwpTextInputManagerV3,
            zwp_text_input_v3::{self, ZwpTextInputV3},
        },
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    xdg::{
        activation::v1::client::{
            xdg_activation_token_v1::{self, XdgActivationTokenV1},
            xdg_activation_v1::XdgActivationV1,
        },
        shell::client::{
            xdg_surface::{self, XdgSurface},
            xdg_toplevel::{self, XdgToplevel},
            xdg_wm_base::{self, XdgWmBase},
        },
        toplevel_drag::v1::client::{
            xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1,
            xdg_toplevel_drag_v1::XdgToplevelDragV1,
        },
    },
};

use crate::{
    Arrived, Can, Carried, Carrier, Clipboard, Configured, Dragged, Event, Pointed, PointerButton,
    Sides, States, Waker,
    carrying::{OfATab, kind_of_a_tab},
    keyboard::{Keys, SetTo, Weights},
    transfer::{self, FILES, Source, TEXT},
    window::SCALE_ONE,
};

const STEP: f64 = 120.0;
pub const PIXELS_A_LINE: f64 = 15.0;
pub const LINES_A_NOTCH: f64 = 3.0;
const LARGEST_KEYMAP: u32 = 16 << 20;
const TERMINAL: zwp_text_input_v3::ContentPurpose = zwp_text_input_v3::ContentPurpose::Terminal;

#[derive(Debug)]
pub(crate) struct Repeat {
    pub code: u32,
    pub next: Instant,
}

#[derive(Debug, Default)]
struct Scrolled {
    across: f64,
    down: f64,
    steps_across: f64,
    steps_down: f64,
    is_smooth: bool,
    is_by_a_finger: bool,
    has_moved: bool,
    has_stopped: bool,
}

#[derive(Debug, Default)]
struct Composing {
    text: Option<String>,
    committed: Option<String>,
    shown: String,
}

#[derive(Debug)]
pub(crate) struct Offered {
    pub kinds: Vec<String>,
}

#[derive(Debug)]
pub struct State {
    pub(crate) events: Vec<Event>,
    pub(crate) surface: Option<WlSurface>,
    pub(crate) activation: Option<XdgActivationV1>,
    pub(crate) keyboard: Option<WlKeyboard>,
    pub(crate) keys: Keys,
    pub(crate) repeat: Option<Repeat>,
    pub(crate) every: Option<Duration>,
    pub(crate) delay: Duration,
    pub(crate) pointer: Option<WlPointer>,
    pub(crate) shapes: Option<WpCursorShapeManagerV1>,
    pub(crate) shape: Option<WpCursorShapeDeviceV1>,
    pub(crate) entered: u32,
    pub(crate) serial: u32,
    pub(crate) has_fractional_scale: bool,
    pub(crate) is_configured: bool,
    pub(crate) main_device: Option<u64>,
    pub(crate) copied: HashMap<Clipboard, Arc<str>>,
    pub(crate) offers: HashMap<Clipboard, (AnyOffer, Offered)>,
    pub(crate) arrived: Sender<Arrived>,
    pub(crate) waker: Waker,
    pub(crate) has_input_method: bool,
    pub(crate) composes_at: Option<(i32, i32, i32, i32)>,
    pending: Configured,
    scrolled: Scrolled,
    composing: Composing,
    data_offers: HashMap<u32, Offered>,
    drop: Option<Drop>,
    pub(crate) pressed: u32,
    pub(crate) carrier: Option<Carrier>,
    pub(crate) has_dropped: bool,
    is_wanted: bool,
    is_pointed_at: bool,
    has_the_keys: bool,
}

#[derive(Debug)]
struct Drop {
    offer: WlDataOffer,
    serial: u32,
    at: (f64, f64),
    is_a_tab: bool,
    is_accepted: bool,
    is_wanted: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum AnyOffer {
    Data(WlDataOffer),
    Primary(ZwpPrimarySelectionOfferV1),
}

impl AnyOffer {
    pub fn receive(&self, kind: String, into: &OwnedFd) {
        match self {
            Self::Data(offer) => offer.receive(kind, into.as_fd()),
            Self::Primary(offer) => offer.receive(kind, into.as_fd()),
        }
    }

    fn destroy(&self) {
        match self {
            Self::Data(offer) => offer.destroy(),
            Self::Primary(offer) => offer.destroy(),
        }
    }
}

impl State {
    pub fn new(arrived: Sender<Arrived>, waker: Waker, set_to: SetTo) -> Self {
        Self {
            events: Vec::new(),
            surface: None,
            activation: None,
            keyboard: None,
            keys: Keys::read_by(set_to),
            repeat: None,
            every: None,
            delay: Duration::from_millis(600),
            pointer: None,
            shapes: None,
            shape: None,
            entered: 0,
            serial: 0,
            has_fractional_scale: false,
            is_configured: false,
            main_device: None,
            copied: HashMap::new(),
            offers: HashMap::new(),
            arrived,
            waker,
            has_input_method: false,
            composes_at: None,
            pending: Configured::default(),
            scrolled: Scrolled::default(),
            composing: Composing::default(),
            data_offers: HashMap::new(),
            drop: None,
            pressed: 0,
            carrier: None,
            has_dropped: false,
            is_wanted: false,
            is_pointed_at: false,
            has_the_keys: false,
        }
    }

    pub fn release(&mut self) {
        if let Some(shape) = self.shape.take() {
            shape.destroy();
        }

        if let Some(shapes) = self.shapes.take() {
            shapes.destroy();
        }

        if let Some(pointer) = self.pointer.take() {
            pointer.release();
        }

        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
        }

        if let Some(activation) = self.activation.take() {
            activation.destroy();
        }

        for (offer, _) in self.offers.values() {
            offer.destroy();
        }
    }

    fn is_ours(&self, surface: &WlSurface) -> bool {
        self.surface.as_ref() == Some(surface)
    }

    pub fn accept_the_drag(&mut self, accepts: bool) {
        let Some(drop) = self
            .drop
            .as_mut()
            .filter(|drop| drop.is_a_tab && drop.is_accepted != accepts)
        else {
            return;
        };
        let actions = if accepts {
            DndAction::Move
        } else {
            DndAction::None
        };

        drop.is_accepted = accepts;
        drop.offer.accept(drop.serial, accepts.then(kind_of_a_tab));
        drop.offer.set_actions(actions, actions);
    }

    pub fn repeat_what_is_held(&mut self, now: Instant) {
        let (Some(repeat), Some(every)) = (&mut self.repeat, self.every) else {
            return;
        };

        if now < repeat.next {
            return;
        }

        let code = repeat.code;

        repeat.next = (repeat.next + every).max(now);
        self.stroke(code, Stroke::Repeat);
    }

    fn stroke(&mut self, code: u32, stroke: Stroke) {
        if let Some(event) = self
            .keys
            .once_read()
            .and_then(|keys| keys.stroked(code, stroke))
        {
            self.events.push(Event::Key(event));
        }
    }

    fn compose(&mut self, text: String) {
        if text != self.composing.shown {
            self.composing.shown.clone_from(&text);
            self.events.push(Event::Composing { text });
        }
    }

    fn offer(&mut self, clipboard: Clipboard, offer: Option<(AnyOffer, Offered)>) {
        let before = match offer {
            Some(offer) => self.offers.insert(clipboard, offer),
            None => self.offers.remove(&clipboard),
        };

        if let Some((before, _)) = before {
            before.destroy();
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        base: &XdgWmBase,
        event: xdg_wm_base::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            state.is_configured = true;
            state.pending.serial = serial;
            state.events.push(Event::Configured(state.pending));
        }
    }
}

impl Dispatch<XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                let length = |length: i32| u32::try_from(length).ok().filter(|length| *length > 0);

                state.pending.width = length(width);
                state.pending.height = length(height);
                state.pending.states = states_in(&states);
            }

            xdg_toplevel::Event::WmCapabilities { capabilities } => {
                let has = |wanted: xdg_toplevel::WmCapabilities| {
                    numbers(&capabilities).any(|number| number == wanted as u32)
                };

                state.pending.can = Can {
                    maximize: has(xdg_toplevel::WmCapabilities::Maximize),
                    minimize: has(xdg_toplevel::WmCapabilities::Minimize),
                    show_a_menu: has(xdg_toplevel::WmCapabilities::WindowMenu),
                };
            }

            xdg_toplevel::Event::Close => state.events.push(Event::CloseAsked),
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event
            && !state.has_fractional_scale
        {
            state
                .events
                .push(Event::Scaled(factor.max(1) as u32 * SCALE_ONE));
        }
    }
}

impl Dispatch<WpFractionalScaleV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.events.push(Event::Scaled(scale));
        }
    }
}

impl Dispatch<WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.events.push(Event::Seen);
        }
    }
}

impl Dispatch<WpPresentationFeedback, ()> for State {
    fn event(
        state: &mut Self,
        _: &WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_presentation_feedback::Event::Presented {
            tv_sec_hi,
            tv_sec_lo,
            tv_nsec,
            ..
        } = event
        {
            let seconds = u64::from(tv_sec_hi) << 32 | u64::from(tv_sec_lo);

            state.events.push(Event::Presented {
                nanoseconds: seconds * 1_000_000_000 + u64::from(tv_nsec),
            });
        }
    }
}

impl Dispatch<ZwpLinuxDmabufFeedbackV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpLinuxDmabufFeedbackV1,
        event: zwp_linux_dmabuf_feedback_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_linux_dmabuf_feedback_v1::Event::MainDevice { device } = event {
            state.main_device = device.try_into().ok().map(u64::from_ne_bytes);
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };

        if has.contains(wl_seat::Capability::Keyboard) {
            if state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(queue, ()));
            }
        } else if let Some(keyboard) = state.keyboard.take() {
            keyboard.release();
            state.repeat = None;
        }

        if has.contains(wl_seat::Capability::Pointer) {
            if state.pointer.is_none() {
                let pointer = seat.get_pointer(queue, ());

                state.shape = state
                    .shapes
                    .as_ref()
                    .map(|shapes| shapes.get_pointer(&pointer, queue, ()));
                state.pointer = Some(pointer);
            }
        } else if let Some(pointer) = state.pointer.take() {
            if let Some(shape) = state.shape.take() {
                shape.destroy();
            }

            pointer.release();
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } if size <= LARGEST_KEYMAP => {
                let mut keymap = vec![0; size as usize];

                if File::from(fd).read_exact_at(&mut keymap, 0).is_ok() {
                    if keymap.last() == Some(&0) {
                        keymap.pop();
                    }

                    state.keys.begin_to_read(keymap);
                }
            }

            wl_keyboard::Event::Enter {
                serial, surface, ..
            } => {
                state.has_the_keys = state.is_ours(&surface);

                if !state.has_the_keys {
                    return;
                }

                state.serial = serial;
                state.events.push(Event::Focused(true));
            }

            wl_keyboard::Event::Leave { surface, .. } if state.is_ours(&surface) => {
                state.has_the_keys = false;
                state.repeat = None;

                state.keys.forget_what_is_composed();
                state.events.push(Event::Focused(false));
            }

            wl_keyboard::Event::Key {
                serial,
                key,
                state: WEnum::Value(pressed),
                ..
            } if state.has_the_keys => {
                state.serial = serial;

                if pressed == wl_keyboard::KeyState::Released {
                    if state.repeat.as_ref().is_some_and(|held| held.code == key) {
                        state.repeat = None;
                    }

                    state.stroke(key, Stroke::Release);
                    return;
                }

                let repeats = state.keys.once_read().is_some_and(|keys| keys.repeats(key));

                if repeats && state.every.is_some() {
                    state.repeat = Some(Repeat {
                        code: key,
                        next: Instant::now() + state.delay,
                    });
                }

                state.stroke(key, Stroke::Press);
            }

            wl_keyboard::Event::Modifiers {
                serial,
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
            } => {
                let held = state.keys.hold(Weights {
                    pressed: mods_depressed,
                    latched: mods_latched,
                    locked: mods_locked,
                    group,
                });

                if state.has_the_keys {
                    state.serial = serial;
                    state.events.extend(held.map(Event::Held));
                }
            }

            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                state.every = u32::try_from(rate)
                    .ok()
                    .filter(|rate| *rate > 0)
                    .map(|rate| Duration::from_secs(1) / rate);
                state.delay = Duration::from_millis(u64::try_from(delay).unwrap_or(0));
            }

            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                surface,
            } => {
                state.is_pointed_at = state.is_ours(&surface);

                if !state.is_pointed_at {
                    return;
                }

                state.entered = serial;
                state.events.push(Event::Pointer(Pointed::Moved {
                    x: surface_x,
                    y: surface_y,
                }));
            }

            wl_pointer::Event::Leave { surface, .. } => {
                if state.is_ours(&surface) {
                    state.is_pointed_at = false;
                    state.events.push(Event::Pointer(Pointed::Left));
                }
            }

            _ if !state.is_pointed_at => {}

            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.events.push(Event::Pointer(Pointed::Moved {
                    x: surface_x,
                    y: surface_y,
                }));
            }

            wl_pointer::Event::Button {
                serial,
                time,
                button,
                state: WEnum::Value(pressed),
            } => {
                let Some(button) = button_of(button) else {
                    return;
                };

                state.serial = serial;

                if pressed == ButtonState::Pressed {
                    state.pressed = serial;
                }

                state
                    .events
                    .push(Event::Pointer(if pressed == ButtonState::Pressed {
                        Pointed::Pressed { button, at: time }
                    } else {
                        Pointed::Released { button }
                    }));
            }

            wl_pointer::Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } => {
                state.scrolled.has_moved = true;

                match axis {
                    Axis::HorizontalScroll => state.scrolled.across += value,
                    _ => state.scrolled.down += value,
                }

                if pointer.version() < 5 {
                    state.scroll();
                }
            }

            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(axis),
                value120,
            } => {
                let steps = f64::from(value120) / STEP;

                match axis {
                    Axis::HorizontalScroll => state.scrolled.steps_across += steps,
                    _ => state.scrolled.steps_down += steps,
                }
            }

            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
            } => match axis {
                Axis::HorizontalScroll => state.scrolled.steps_across += f64::from(discrete),
                _ => state.scrolled.steps_down += f64::from(discrete),
            },

            wl_pointer::Event::AxisSource {
                axis_source: WEnum::Value(source),
            } => {
                state.scrolled.is_smooth =
                    matches!(source, AxisSource::Finger | AxisSource::Continuous);
                state.scrolled.is_by_a_finger = source == AxisSource::Finger;
            }

            wl_pointer::Event::AxisStop {
                axis: WEnum::Value(Axis::VerticalScroll),
                ..
            } => state.scrolled.has_stopped = true,

            wl_pointer::Event::Frame => state.scroll(),
            _ => {}
        }
    }
}

impl State {
    fn scroll(&mut self) {
        let scrolled = std::mem::take(&mut self.scrolled);

        if scrolled.has_stopped && scrolled.is_by_a_finger {
            self.events.push(Event::Pointer(Pointed::Lifted));
        }

        if !scrolled.has_moved && scrolled.steps_across == 0.0 && scrolled.steps_down == 0.0 {
            return;
        }

        let lines = |steps: f64, moved: f64| {
            if steps == 0.0 {
                moved / PIXELS_A_LINE
            } else {
                steps * LINES_A_NOTCH
            }
        };
        let across = lines(scrolled.steps_across, scrolled.across);
        let down = lines(scrolled.steps_down, scrolled.down);

        if across != 0.0 || down != 0.0 {
            self.events.push(Event::Pointer(Pointed::Scrolled {
                across,
                down,
                is_smooth: scrolled.is_smooth,
            }));
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);

    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state
                    .data_offers
                    .insert(id.id().protocol_id(), Offered { kinds: Vec::new() });
            }

            wl_data_device::Event::Selection { id } => {
                let offer = id.and_then(|offer| {
                    let offered = state.data_offers.remove(&offer.id().protocol_id())?;

                    Some((AnyOffer::Data(offer), offered))
                });

                state.offer(Clipboard::Clipboard, offer);
            }

            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } => {
                if !state.is_ours(&surface) {
                    state.data_offers.remove(&offer.id().protocol_id());
                    offer.destroy();
                    return;
                }

                let kinds = state
                    .data_offers
                    .get(&offer.id().protocol_id())
                    .map(|offered| offered.kinds.as_slice())
                    .unwrap_or_default();
                let is_a_tab = kinds.contains(&kind_of_a_tab());

                let is_wanted = !is_a_tab && transfer::preferred_for_a_drop(kinds).is_some();

                if is_a_tab {
                    state.events.push(Event::Dragged(Dragged::Over { x, y }));
                } else {
                    let kind = transfer::preferred_for_a_drop(kinds);

                    if kind.is_some() {
                        offer.set_actions(DndAction::Copy | DndAction::Move, DndAction::Copy);
                        state.events.push(Event::Offered { at: Some((x, y)) });
                    }

                    offer.accept(serial, kind.map(str::to_owned));
                }

                state.drop = Some(Drop {
                    offer,
                    serial,
                    at: (x, y),
                    is_a_tab,
                    is_accepted: false,
                    is_wanted,
                });
            }

            wl_data_device::Event::Motion { x, y, .. } => {
                let Some(drop) = &mut state.drop else {
                    return;
                };

                drop.at = (x, y);

                if drop.is_a_tab {
                    state.events.push(Event::Dragged(Dragged::Over { x, y }));
                } else if drop.is_wanted {
                    state.events.push(Event::Offered { at: Some((x, y)) });
                }
            }

            wl_data_device::Event::Leave => {
                if let Some(Drop {
                    offer, is_a_tab, ..
                }) = state.drop.take()
                {
                    state.data_offers.remove(&offer.id().protocol_id());
                    offer.destroy();

                    state.events.push(if is_a_tab {
                        Event::Dragged(Dragged::Left)
                    } else {
                        Event::Offered { at: None }
                    });
                }
            }

            wl_data_device::Event::Drop => state.take_the_drop(),
            _ => {}
        }
    }
}

impl State {
    fn take_the_drop(&mut self) {
        let Some(Drop {
            offer,
            at: (x, y),
            is_a_tab,
            is_accepted,
            ..
        }) = self.drop.take()
        else {
            return;
        };

        let offered = self.data_offers.remove(&offer.id().protocol_id());

        if is_a_tab {
            if is_accepted {
                offer.finish();
            }

            offer.destroy();
            self.events.push(Event::Dragged(if is_accepted {
                Dragged::Dropped
            } else {
                Dragged::Left
            }));
            return;
        }

        self.events.push(Event::Offered { at: None });

        let kind = offered
            .as_ref()
            .and_then(|offered| transfer::preferred_for_a_drop(&offered.kinds));

        if let Some(kind) = kind
            && let Some((from, into)) = transfer::pipe()
        {
            offer.receive(kind.to_owned(), into.as_fd());
            transfer::receive(
                from,
                kind == FILES,
                Source::Dropped {
                    x: x as i32,
                    y: y as i32,
                },
                self.arrived.clone(),
                self.waker.clone(),
                move || {
                    offer.finish();
                    offer.destroy();
                },
            );
        } else {
            offer.destroy();
        }
    }
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && let Some(offered) = state.data_offers.get_mut(&offer.id().protocol_id())
        {
            offered.kinds.push(mime_type);
        }
    }
}

impl Dispatch<WlDataSource, Arc<str>> for State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        text: &Arc<str>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } if is_text(&mime_type) => {
                transfer::send(Arc::clone(text), fd);
            }

            wl_data_source::Event::Cancelled => {
                state.forget_copied(Clipboard::Clipboard, text);
                source.destroy();
            }

            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, OfATab> for State {
    fn event(
        state: &mut Self,
        _: &WlDataSource,
        event: wl_data_source::Event,
        _: &OfATab,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Target { mime_type } => {
                state.is_wanted = mime_type.is_some_and(|kind| !kind.is_empty());
            }

            wl_data_source::Event::DndDropPerformed => {
                state.has_dropped = true;

                if state.is_wanted {
                    state.events.push(Event::Carried(Carried::Taken));
                }
            }

            wl_data_source::Event::DndFinished | wl_data_source::Event::Cancelled => {
                if let Some(carrier) = state.carrier.take() {
                    carrier.let_go();
                }

                state.events.push(Event::Carried(Carried::Over));
            }

            _ => {}
        }
    }
}

impl State {
    fn forget_copied(&mut self, clipboard: Clipboard, text: &Arc<str>) {
        if self
            .copied
            .get(&clipboard)
            .is_some_and(|copied| Arc::ptr_eq(copied, text))
        {
            self.copied.remove(&clipboard);
        }
    }
}

impl Dispatch<ZwpPrimarySelectionDeviceV1, ()> for State {
    event_created_child!(State, ZwpPrimarySelectionDeviceV1, [
        zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (ZwpPrimarySelectionOfferV1, ()),
    ]);

    fn event(
        state: &mut Self,
        _: &ZwpPrimarySelectionDeviceV1,
        event: zwp_primary_selection_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_device_v1::Event::DataOffer { offer } => {
                state
                    .data_offers
                    .insert(offer.id().protocol_id(), Offered { kinds: Vec::new() });
            }

            zwp_primary_selection_device_v1::Event::Selection { id } => {
                let offer = id.and_then(|offer| {
                    let offered = state.data_offers.remove(&offer.id().protocol_id())?;

                    Some((AnyOffer::Primary(offer), offered))
                });

                state.offer(Clipboard::Primary, offer);
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpPrimarySelectionOfferV1, ()> for State {
    fn event(
        state: &mut Self,
        offer: &ZwpPrimarySelectionOfferV1,
        event: zwp_primary_selection_offer_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = event
            && let Some(offered) = state.data_offers.get_mut(&offer.id().protocol_id())
        {
            offered.kinds.push(mime_type);
        }
    }
}

impl Dispatch<ZwpPrimarySelectionSourceV1, Arc<str>> for State {
    fn event(
        state: &mut Self,
        source: &ZwpPrimarySelectionSourceV1,
        event: zwp_primary_selection_source_v1::Event,
        text: &Arc<str>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_primary_selection_source_v1::Event::Send { mime_type, fd }
                if is_text(&mime_type) =>
            {
                transfer::send(Arc::clone(text), fd);
            }

            zwp_primary_selection_source_v1::Event::Cancelled => {
                state.forget_copied(Clipboard::Primary, text);
                source.destroy();
            }

            _ => {}
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn event(
        state: &mut Self,
        input: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::Enter { surface } if state.is_ours(&surface) => {
                state.has_input_method = true;
                state.composes_at = None;
                input.enable();
                input.set_content_type(zwp_text_input_v3::ContentHint::None, TERMINAL);
                input.commit();
            }

            zwp_text_input_v3::Event::Leave { surface } if state.is_ours(&surface) => {
                state.has_input_method = false;
                input.disable();
                input.commit();
                state.compose(String::new());
            }

            _ if !state.has_input_method => {}

            zwp_text_input_v3::Event::PreeditString { text, .. } => {
                state.composing.text = text;
            }

            zwp_text_input_v3::Event::CommitString { text } => {
                state.composing.committed = text;
            }

            zwp_text_input_v3::Event::Done { .. } => {
                let text = state.composing.text.take().unwrap_or_default();

                if let Some(text) = state.composing.committed.take() {
                    state.events.push(Event::Committed { text });
                }

                state.compose(text);
            }

            _ => {}
        }
    }
}

impl Dispatch<XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        asked: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            if let (Some(activation), Some(surface)) = (&state.activation, &state.surface) {
                activation.activate(token, surface);
            }

            asked.destroy();
        }
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlRegion);
delegate_noop!(State: WlDataDeviceManager);
delegate_noop!(State: WpViewporter);
delegate_noop!(State: WpViewport);
delegate_noop!(State: WpFractionalScaleManagerV1);
delegate_noop!(State: WpCursorShapeManagerV1);
delegate_noop!(State: WpCursorShapeDeviceV1);
delegate_noop!(State: ZwpPrimarySelectionDeviceManagerV1);
delegate_noop!(State: ZwpTextInputManagerV3);
delegate_noop!(State: XdgActivationV1);
delegate_noop!(State: WpAlphaModifierV1);
delegate_noop!(State: WpAlphaModifierSurfaceV1);
delegate_noop!(State: XdgToplevelDragManagerV1);
delegate_noop!(State: XdgToplevelDragV1);
delegate_noop!(State: ignore WpPresentation);
delegate_noop!(State: ignore ZwpLinuxDmabufV1);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlOutput);

fn is_text(kind: &str) -> bool {
    TEXT.contains(&kind)
}

fn numbers(bytes: &[u8]) -> impl Iterator<Item = u32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|number| u32::from_ne_bytes([number[0], number[1], number[2], number[3]]))
}

fn states_in(bytes: &[u8]) -> States {
    let has = |wanted: xdg_toplevel::State| numbers(bytes).any(|number| number == wanted as u32);

    States {
        is_maximized: has(xdg_toplevel::State::Maximized),
        is_full_screen: has(xdg_toplevel::State::Fullscreen),
        is_active: has(xdg_toplevel::State::Activated),
        is_suspended: has(xdg_toplevel::State::Suspended),
        tiled: Sides {
            left: has(xdg_toplevel::State::TiledLeft),
            right: has(xdg_toplevel::State::TiledRight),
            top: has(xdg_toplevel::State::TiledTop),
            bottom: has(xdg_toplevel::State::TiledBottom),
        },
    }
}

const fn button_of(code: u32) -> Option<PointerButton> {
    match code {
        0x110 => Some(PointerButton::Left),
        0x111 => Some(PointerButton::Right),
        0x112 => Some(PointerButton::Middle),
        0x113 | 0x116 => Some(PointerButton::Back),
        0x114 | 0x115 => Some(PointerButton::Forward),
        _ => None,
    }
}
