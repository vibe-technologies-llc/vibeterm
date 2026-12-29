use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use vibeterm_vk::{Instance, Primed, Result, Wanted};
use vibeterm_wayland::Canvas;

struct Place {
    canvas: Canvas,
    wanted: Wanted,
}

pub struct Making {
    place: Option<Sender<Place>>,
    primed: Receiver<Result<Primed>>,
}

impl Making {
    pub fn begun() -> Self {
        let (place, places) = channel::<Place>();
        let (made, primed) = channel();

        thread::spawn(move || {
            let instance = Instance::open().inspect(|instance| {
                let _ = instance.adapters();
            });

            if let Ok(Place { canvas, wanted }) = places.recv() {
                let _ = made.send(instance.and_then(|instance| prime(instance, &canvas, &wanted)));
            }
        });

        Self {
            place: Some(place),
            primed,
        }
    }

    pub fn go_on_with(&self, canvas: Canvas, wanted: Wanted) {
        if let Some(place) = &self.place {
            let _ = place.send(Place { canvas, wanted });
        }
    }

    pub fn primed(&self, canvas: &Canvas, wanted: &Wanted) -> Result<Primed> {
        self.primed
            .recv()
            .unwrap_or_else(|_| prime(Instance::open()?, canvas, wanted))
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        self.place = None;

        let _ = self.primed.recv();
    }
}

fn prime(instance: Instance, canvas: &Canvas, wanted: &Wanted) -> Result<Primed> {
    Primed::for_a_window(instance, canvas.connection(), canvas.surface(), wanted)
}
