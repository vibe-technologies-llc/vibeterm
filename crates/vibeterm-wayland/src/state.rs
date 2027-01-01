use std::{
    fs::File,
    os::unix::fs::FileExt,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

use vibeterm_core::{Modifiers, Stroke};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop,
    globals::GlobalListContents,
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_data_device_manager::WlDataDeviceManager,
        wl_data_source::{self, WlDataSource},
        wl_keyboard::{self, WlKeyboard},
        wl_output::WlOutput,
        wl_pointer::{self, Axis, AxisSource, ButtonState, WlPointer},
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
        wl_surface::{self, WlSurface},
        wl_touch::{self, WlTouch},
    },
};
use wayland_protocols::{
    ext::background_effect::v1::client::{
        ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
        ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    },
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
        primary_selection::zv1::client::zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1,
        text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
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
        system_bell::v1::client::xdg_system_bell_v1::XdgSystemBellV1,
        toplevel_drag::v1::client::{
            xdg_toplevel_drag_manager_v1::XdgToplevelDragManagerV1,
            xdg_toplevel_drag_v1::XdgToplevelDragV1,
        },
    },
};

use crate::{
    Arrived, Can, Carried, Carrier, Configured, Event, Pointed, PointerButton, Sides, States,
    Waker,
    carrying::OfATab,
    clerk::Clerk,
    keyboard::{Keys, SetTo, Weights},
    touch::Touch,
    window::SCALE_ONE,
};

const STEP: f64 = 120.0;
pub const PIXELS_A_LINE: f64 = 15.0;
pub const LINES_A_NOTCH: f64 = 3.0;
const LARGEST_KEYMAP: u32 = 16 << 20;
const DEFAULT_REPEAT_DELAY: Duration = Duration::from_millis(600);

#[derive(Debug)]
struct Repeat {
    code: u32,
    next: Instant,
}

#[derive(Debug)]
pub(crate) struct Repeater {
    held: Option<Repeat>,
    every: Option<Duration>,
    delay: Duration,
}

impl Default for Repeater {
    fn default() -> Self {
        Self {
            held: None,
            every: None,
            delay: DEFAULT_REPEAT_DELAY,
        }
    }
}

impl Repeater {
    pub fn set(&mut self, rate: i32, delay: i32) {
        self.every = u32::try_from(rate)
            .ok()
            .filter(|rate| *rate > 0)
            .map(|rate| Duration::from_secs(1) / rate);
        self.delay = Duration::from_millis(u64::try_from(delay).unwrap_or(0));

        if self.every.is_none() {
            self.held = None;
        }
    }

    pub fn press(&mut self, code: u32, now: Instant) {
        if self.every.is_some() {
            self.held = Some(Repeat {
                code,
                next: now + self.delay,
            });
        }
    }

    pub fn release(&mut self, code: u32) {
        if self.held.as_ref().is_some_and(|held| held.code == code) {
            self.held = None;
        }
    }

    pub fn stop(&mut self) {
        self.held = None;
    }

    pub fn next(&self) -> Option<Instant> {
        self.every?;
        self.held.as_ref().map(|held| held.next)
    }

    pub fn due(&mut self, now: Instant) -> Option<u32> {
        let (Some(held), Some(every)) = (&mut self.held, self.every) else {
            return None;
        };

        if now < held.next {
            return None;
        }

        let code = held.code;

        held.next = (held.next + every).max(now);
        Some(code)
    }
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
pub(crate) struct Pointing {
    pub(crate) is_over: bool,
    pub(crate) entered: u32,
    scrolled: Scrolled,
    held: Vec<PointerButton>,
}

impl Pointing {
    fn enter(&mut self, serial: u32, x: f64, y: f64, is_ours: bool) -> Option<Pointed> {
        self.is_over = is_ours;

        if !is_ours {
            return None;
        }

        self.entered = serial;
        Some(Pointed::Moved { x, y })
    }

    fn leave(&mut self, is_ours: bool) -> Option<Pointed> {
        if !is_ours {
            return None;
        }

        self.is_over = false;
        self.held.clear();
        Some(Pointed::Left)
    }

    fn button(&mut self, button: PointerButton, is_pressed: bool, at: u32) -> Pointed {
        if is_pressed {
            if !self.held.contains(&button) {
                self.held.push(button);
            }

            Pointed::Pressed { button, at }
        } else {
            self.held.retain(|held| *held != button);
            Pointed::Released { button }
        }
    }

    fn lose(&mut self) -> Vec<Pointed> {
        let mut events: Vec<Pointed> = self
            .held
            .drain(..)
            .map(|button| Pointed::Released { button })
            .collect();

        if self.is_over {
            events.push(Pointed::Left);
        }

        self.is_over = false;
        self.entered = 0;
        self.scrolled = Scrolled::default();
        events
    }
}

#[derive(Debug, Default)]
pub(crate) struct Carrying {
    pub(crate) has_dropped: bool,
    is_wanted: bool,
}

impl Carrying {
    pub fn start(&mut self) {
        self.has_dropped = false;
        self.is_wanted = false;
    }

    pub fn target(&mut self, mime_type: Option<&str>) {
        self.is_wanted = mime_type.is_some_and(|kind| !kind.is_empty());
    }

    pub fn dropped(&mut self) -> Option<Carried> {
        self.has_dropped = true;
        self.is_wanted.then_some(Carried::Taken)
    }

    pub fn ended(&mut self) -> Carried {
        self.has_dropped = false;
        self.is_wanted = false;
        Carried::Over
    }
}

fn lose_keyboard(has_the_keys: &mut bool, repeater: &mut Repeater, keys: &mut Keys) -> Vec<Event> {
    repeater.stop();
    keys.forget_what_is_composed();

    let had_modifiers = keys.forget_what_is_held();
    let mut events = Vec::new();

    if std::mem::take(has_the_keys) {
        if had_modifiers {
            events.push(Event::Held(Modifiers::NONE));
        }

        events.push(Event::Focused(false));
    }

    events
}

#[derive(Debug)]
pub struct State {
    pub(crate) events: Vec<Event>,
    pub(crate) surface: Option<WlSurface>,
    pub(crate) activation: Option<XdgActivationV1>,
    pub(crate) keyboard: Option<WlKeyboard>,
    pub(crate) keys: Keys,
    pub(crate) repeater: Repeater,
    pub(crate) pointer: Option<WlPointer>,
    pub(crate) touch: Option<WlTouch>,
    pub(crate) shapes: Option<WpCursorShapeManagerV1>,
    pub(crate) shape: Option<WpCursorShapeDeviceV1>,
    pub(crate) pointing: Pointing,
    pub(crate) serial: u32,
    pub(crate) scale: u32,
    pub(crate) has_fractional_scale: bool,
    pub(crate) is_configured: bool,
    pub(crate) main_device: Option<u64>,
    pub(crate) clerk: Clerk,
    pub(crate) arrived: Sender<Arrived>,
    pub(crate) waker: Waker,
    pending: Configured,
    touched: Touch,
    pub(crate) pressed: u32,
    pub(crate) carrier: Option<Carrier>,
    pub(crate) carrying: Carrying,
    has_the_keys: bool,
}

impl State {
    pub fn new(arrived: Sender<Arrived>, waker: Waker, set_to: SetTo, clerk: Clerk) -> Self {
        Self {
            events: Vec::new(),
            surface: None,
            activation: None,
            keyboard: None,
            keys: Keys::read_by(set_to),
            repeater: Repeater::default(),
            pointer: None,
            touch: None,
            shapes: None,
            shape: None,
            pointing: Pointing::default(),
            serial: 0,
            scale: SCALE_ONE,
            has_fractional_scale: false,
            is_configured: false,
            main_device: None,
            clerk,
            arrived,
            waker,
            pending: Configured::default(),
            touched: Touch::default(),
            pressed: 0,
            carrier: None,
            carrying: Carrying::default(),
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

        if let Some(touch) = self.touch.take() {
            touch.release();
        }

        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
        }

        if let Some(activation) = self.activation.take() {
            activation.destroy();
        }

        if let Some(surface) = &self.surface {
            self.clerk.forget_the_window(surface);
        }
    }

    fn is_ours(&self, surface: &WlSurface) -> bool {
        self.surface.as_ref() == Some(surface)
    }

    pub fn repeat_what_is_held(&mut self, now: Instant) {
        if let Some(code) = self.repeater.due(now) {
            self.stroke(code, Stroke::Repeat);
        }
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
        surface: &WlSurface,
        event: wl_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event
            && state.is_ours(surface)
            && !state.has_fractional_scale
        {
            let scale = factor.max(1) as u32 * SCALE_ONE;

            state.scale = scale;
            state.events.push(Event::Scaled(scale));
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
            state.scale = scale;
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
            state.events.extend(lose_keyboard(
                &mut state.has_the_keys,
                &mut state.repeater,
                &mut state.keys,
            ));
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
            state
                .events
                .extend(state.pointing.lose().into_iter().map(Event::Pointer));
        }

        if has.contains(wl_seat::Capability::Touch) {
            if state.touch.is_none() {
                state.touch = Some(seat.get_touch(queue, ()));
            }
        } else if let Some(touch) = state.touch.take() {
            if let Some(cancelled) = state.touched.cancel() {
                state.events.push(Event::Touch(cancelled));
            }

            touch.release();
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
                state.repeater.stop();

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
                    state.repeater.release(key);
                    state.stroke(key, Stroke::Release);
                    return;
                }

                let repeats = state.keys.once_read().is_some_and(|keys| keys.repeats(key));

                if repeats {
                    state.repeater.press(key, Instant::now());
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
                state.repeater.set(rate, delay);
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
                let is_ours = state.is_ours(&surface);

                if let Some(event) = state.pointing.enter(serial, surface_x, surface_y, is_ours) {
                    state.events.push(Event::Pointer(event));
                }
            }

            wl_pointer::Event::Leave { surface, .. } => {
                let is_ours = state.is_ours(&surface);

                if let Some(event) = state.pointing.leave(is_ours) {
                    state.events.push(Event::Pointer(event));
                }
            }

            _ if !state.pointing.is_over => {}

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
                let is_pressed = pressed == ButtonState::Pressed;

                state.serial = serial;

                if is_pressed {
                    state.pressed = serial;
                }

                let event = state.pointing.button(button, is_pressed, time);

                state.events.push(Event::Pointer(event));
            }

            wl_pointer::Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } => {
                state.pointing.scrolled.has_moved = true;

                match axis {
                    Axis::HorizontalScroll => state.pointing.scrolled.across += value,
                    _ => state.pointing.scrolled.down += value,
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
                    Axis::HorizontalScroll => state.pointing.scrolled.steps_across += steps,
                    _ => state.pointing.scrolled.steps_down += steps,
                }
            }

            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
            } => match axis {
                Axis::HorizontalScroll => {
                    state.pointing.scrolled.steps_across += f64::from(discrete);
                }

                _ => state.pointing.scrolled.steps_down += f64::from(discrete),
            },

            wl_pointer::Event::AxisSource {
                axis_source: WEnum::Value(source),
            } => {
                state.pointing.scrolled.is_smooth =
                    matches!(source, AxisSource::Finger | AxisSource::Continuous);
                state.pointing.scrolled.is_by_a_finger = source == AxisSource::Finger;
            }

            wl_pointer::Event::AxisStop {
                axis: WEnum::Value(Axis::VerticalScroll),
                ..
            } => state.pointing.scrolled.has_stopped = true,

            wl_pointer::Event::Frame => state.scroll(),
            _ => {}
        }
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down {
                serial,
                time,
                surface,
                id,
                x,
                y,
            } => {
                let is_ours = state.is_ours(&surface);

                if is_ours {
                    state.serial = serial;
                    state.pressed = serial;
                }

                state.touched.down(id, x, y, time, is_ours);
            }

            wl_touch::Event::Up { serial, id, .. } => {
                if state.touched.up(id) {
                    state.serial = serial;
                }
            }

            wl_touch::Event::Motion { id, x, y, .. } => {
                state.touched.moved(id, x, y);
            }

            wl_touch::Event::Frame => {
                state
                    .events
                    .extend(state.touched.frame().into_iter().map(Event::Touch));
            }

            wl_touch::Event::Cancel => {
                if let Some(cancelled) = state.touched.cancel() {
                    state.events.push(Event::Touch(cancelled));
                }
            }

            _ => {}
        }
    }
}

impl State {
    fn scroll(&mut self) {
        let scrolled = std::mem::take(&mut self.pointing.scrolled);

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
                state.carrying.target(mime_type.as_deref());
            }

            wl_data_source::Event::DndDropPerformed => {
                if let Some(carried) = state.carrying.dropped() {
                    state.events.push(Event::Carried(carried));
                }
            }

            wl_data_source::Event::DndFinished | wl_data_source::Event::Cancelled => {
                if let Some(carrier) = state.carrier.take() {
                    carrier.let_go();
                }

                state.events.push(Event::Carried(state.carrying.ended()));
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
delegate_noop!(State: XdgSystemBellV1);
delegate_noop!(State: WpAlphaModifierV1);
delegate_noop!(State: WpAlphaModifierSurfaceV1);
delegate_noop!(State: ExtBackgroundEffectSurfaceV1);
delegate_noop!(State: XdgToplevelDragManagerV1);
delegate_noop!(State: XdgToplevelDragV1);
delegate_noop!(State: ignore ExtBackgroundEffectManagerV1);
delegate_noop!(State: ignore WpPresentation);
delegate_noop!(State: ignore ZwpLinuxDmabufV1);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlOutput);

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

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use kbvm::xkb::{
        Context,
        diagnostic::{Diagnostic, DiagnosticHandler, DiagnosticKind},
        rmlvo::Group,
    };
    use vibeterm_core::{Modifiers, Stroke};

    use super::{Carrying, Pointing, Repeat, Repeater, lose_keyboard};
    use crate::{
        Carried, Event, Pointed, PointerButton,
        keyboard::{Keys, Weights},
    };

    struct Silent;

    impl DiagnosticHandler for Silent {
        fn filter(&self, _: DiagnosticKind, _: bool) -> bool {
            false
        }

        fn handle(&mut self, _: Diagnostic) {}
    }

    fn keymap(layout: &str, variant: &str) -> Option<Vec<u8>> {
        let context = Context::default();
        let groups = [Group { layout, variant }];

        let keymap = context.keymap_from_names(Silent, None, None, Some(&groups), None);

        keymap.keys().next()?;

        Some(format!("{}", keymap.format()).into_bytes())
    }

    #[test]
    fn a_repeat_rate_of_zero_forgets_the_held_key_and_stops_waiting() {
        let now = Instant::now();
        let mut repeater = Repeater::default();

        repeater.set(20, 300);
        repeater.press(30, now);

        assert_eq!(repeater.next(), Some(now + Duration::from_millis(300)));

        repeater.set(0, 300);

        assert_eq!(repeater.next(), None);
        assert_eq!(repeater.due(now + Duration::from_secs(1)), None);
    }

    #[test]
    fn waiting_time_never_comes_from_a_repeat_without_a_rate() {
        let now = Instant::now();
        let repeater = Repeater {
            held: Some(Repeat {
                code: 30,
                next: now,
            }),
            every: None,
            delay: Duration::from_millis(300),
        };

        assert_eq!(repeater.next(), None);
    }

    #[test]
    fn a_new_rate_while_a_key_is_held_keeps_repeating_at_the_new_pace() {
        let start = Instant::now();
        let mut repeater = Repeater::default();

        repeater.set(10, 300);
        repeater.press(30, start);
        repeater.set(25, 300);

        let first = start + Duration::from_millis(300);

        assert_eq!(repeater.due(first), Some(30));
        assert_eq!(repeater.next(), Some(first + Duration::from_millis(40)));
    }

    #[test]
    fn a_lost_pointer_releases_held_buttons_and_leaves_the_window() {
        let mut pointing = Pointing::default();

        assert_eq!(
            pointing.enter(7, 10.0, 20.0, true),
            Some(Pointed::Moved { x: 10.0, y: 20.0 })
        );
        assert_eq!(
            pointing.button(PointerButton::Left, true, 100),
            Pointed::Pressed {
                button: PointerButton::Left,
                at: 100,
            }
        );

        let lost = pointing.lose();

        assert_eq!(
            lost,
            [
                Pointed::Released {
                    button: PointerButton::Left,
                },
                Pointed::Left,
            ]
        );
        assert!(!pointing.is_over);
        assert_eq!(pointing.entered, 0);
        assert!(pointing.lose().is_empty());
    }

    #[test]
    fn a_button_whose_release_a_drag_took_is_forgotten_as_the_pointer_leaves() {
        let mut pointing = Pointing::default();

        pointing.enter(7, 10.0, 20.0, true);
        pointing.button(PointerButton::Left, true, 100);

        assert_eq!(pointing.leave(true), Some(Pointed::Left));
        assert!(pointing.lose().is_empty());
    }

    #[test]
    fn a_lost_keyboard_stops_repeat_forgets_compose_and_modifiers_and_unfocuses() {
        let Some(keymap) = keymap("us", "intl") else {
            return;
        };
        let now = Instant::now();
        let mut keys = Keys::read_by(|read| read());
        let mut repeater = Repeater::default();
        let mut has_the_keys = true;

        keys.begin_to_read(keymap);

        let _ = keys.once_read();
        let _ = keys.once_read().unwrap().stroked(40, Stroke::Press);
        let _ = keys.hold(Weights {
            pressed: 1 << 2,
            latched: 0,
            locked: 0,
            group: 0,
        });

        repeater.set(20, 300);
        repeater.press(30, now);

        let events = lose_keyboard(&mut has_the_keys, &mut repeater, &mut keys);

        assert!(!has_the_keys);
        assert_eq!(repeater.next(), None);
        assert_eq!(
            events,
            [Event::Held(Modifiers::NONE), Event::Focused(false)]
        );

        let after = keys
            .once_read()
            .unwrap()
            .stroked(30, Stroke::Press)
            .unwrap();

        assert_eq!(after.text, "a");
        assert_eq!(after.modifiers, Modifiers::NONE);
        assert!(lose_keyboard(&mut has_the_keys, &mut repeater, &mut keys).is_empty());
    }

    #[test]
    fn a_new_tab_drag_forgets_whether_the_previous_one_was_wanted() {
        let mut carrying = Carrying::default();

        carrying.start();
        carrying.target(Some("application/x-vibeterm-tab-1"));

        assert_eq!(carrying.dropped(), Some(Carried::Taken));
        assert!(carrying.has_dropped);
        assert_eq!(carrying.ended(), Carried::Over);
        assert!(!carrying.has_dropped);

        carrying.start();

        assert_eq!(carrying.dropped(), None);
        assert!(carrying.has_dropped);
        assert_eq!(carrying.ended(), Carried::Over);
        assert!(!carrying.has_dropped);

        carrying.target(Some("application/x-vibeterm-tab-1"));
        carrying.start();

        assert_eq!(carrying.dropped(), None);
    }
}
