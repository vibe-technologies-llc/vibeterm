use std::{
    fs::File,
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::WlDataOffer,
        wl_data_source::{self, WlDataSource},
        wl_pointer::{self, ButtonState, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::{self, XdgWmBase},
};

const FILES: &str = "text/uri-list";

pub const SIDE: i32 = 90;

pub struct Giver {
    is_done: Arc<AtomicBool>,
}

struct Giving {
    list: String,
    actions: DndAction,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    surface: WlSurface,
    buffer: WlBuffer,
    is_done: Arc<AtomicBool>,
}

impl Giver {
    pub fn of(list: &str, actions: DndAction, socket: &Path) -> Self {
        let connection = Connection::from_socket(UnixStream::connect(socket).unwrap()).unwrap();
        let (globals, mut queue) = registry_queue_init::<Giving>(&connection).unwrap();
        let handle = queue.handle();

        let compositor: WlCompositor = globals.bind(&handle, 4..=4, ()).unwrap();
        let memory: WlShm = globals.bind(&handle, 1..=1, ()).unwrap();
        let seat: WlSeat = globals.bind(&handle, 5..=5, ()).unwrap();
        let manager: WlDataDeviceManager = globals.bind(&handle, 3..=3, ()).unwrap();
        let base: XdgWmBase = globals.bind(&handle, 1..=1, ()).unwrap();

        let bytes = 4 * SIDE * SIDE;
        let mut pixels = File::from(memfd_create("giver", MemfdFlags::CLOEXEC).unwrap());

        pixels.write_all(&vec![0xff; bytes as usize]).unwrap();

        let surface = compositor.create_surface(&handle, ());
        let window = base.get_xdg_surface(&surface, &handle, ());

        window.get_toplevel(&handle, ());
        seat.get_pointer(&handle, ());
        surface.commit();

        let is_done = Arc::new(AtomicBool::new(false));
        let mut giving = Giving {
            list: list.to_owned(),
            actions,
            device: manager.get_data_device(&seat, &handle, ()),
            manager,
            buffer: memory
                .create_pool(pixels.as_fd(), bytes, &handle, ())
                .create_buffer(0, SIDE, SIDE, 4 * SIDE, Format::Xrgb8888, &handle, ()),
            surface,
            is_done: Arc::clone(&is_done),
        };

        thread::spawn(move || while queue.blocking_dispatch(&mut giving).is_ok() {});
        Self { is_done }
    }

    pub fn is_done(&self) -> bool {
        self.is_done.load(Ordering::Acquire)
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Giving {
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

impl Dispatch<XdgWmBase, ()> for Giving {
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

impl Dispatch<XdgSurface, ()> for Giving {
    fn event(
        giving: &mut Self,
        window: &XdgSurface,
        event: xdg_surface::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            window.ack_configure(serial);
            giving.surface.attach(Some(&giving.buffer), 0, 0);
            giving.surface.commit();
        }
    }
}

impl Dispatch<WlPointer, ()> for Giving {
    fn event(
        giving: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            serial,
            state: WEnum::Value(ButtonState::Pressed),
            ..
        } = event
        {
            let source = giving.manager.create_data_source(queue, ());

            source.offer(FILES.to_owned());
            source.set_actions(giving.actions);
            giving
                .device
                .start_drag(Some(&source), &giving.surface, None, serial);
        }
    }
}

impl Dispatch<WlDataSource, ()> for Giving {
    fn event(
        giving: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { fd, .. } => {
                File::from(fd).write_all(giving.list.as_bytes()).unwrap();
            }

            wl_data_source::Event::DndFinished => {
                giving.is_done.store(true, Ordering::Release);
                source.destroy();
            }

            _ => {}
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Giving {
    fn event(
        _: &mut Self,
        _: &WlDataDevice,
        _: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    wayland_client::event_created_child!(Giving, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

delegate_noop!(Giving: WlCompositor);
delegate_noop!(Giving: WlDataDeviceManager);
delegate_noop!(Giving: WlShmPool);
delegate_noop!(Giving: ignore WlBuffer);
delegate_noop!(Giving: ignore WlDataOffer);
delegate_noop!(Giving: ignore WlSeat);
delegate_noop!(Giving: ignore WlShm);
delegate_noop!(Giving: ignore WlSurface);
delegate_noop!(Giving: ignore XdgToplevel);
