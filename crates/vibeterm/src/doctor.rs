use vibeterm_config::Config;
use vibeterm_core::CellSize;
use vibeterm_font::Fonts;
use vibeterm_pty::Program;
use vibeterm_render::metrics_at;
use vibeterm_vk::{BASELINE, Instance};
use vibeterm_wayland::{Compositor, Need, Protocol};

use crate::{
    app::lettering,
    error::{Error, Result},
};

pub const PIXELS_A_POINT: f32 = 96.0 / 72.0;

pub fn report(config: &Config) -> Result<()> {
    let checks = [compositor(), devices(), font(config)];
    let missing = checks.into_iter().filter(|passed| !passed).count();

    println!("Shell");
    println!("  {}", Program::shell_of_this_person(None).path.display());

    match missing {
        0 => Ok(()),
        missing => Err(Error::CannotRunHere { missing }),
    }
}

fn compositor() -> bool {
    println!("Wayland");

    let compositor = match Compositor::asked() {
        Ok(compositor) => compositor,
        Err(error) => return told_of(&error),
    };

    for protocol in Protocol::SPOKEN {
        let found = match (compositor.version_of(protocol), protocol.need) {
            (Some(version), _) => format!("version {version}"),
            (None, Need::Required) => "missing, and vibeterm needs it".to_owned(),
            (None, Need::Welcome) => "missing; vibeterm goes without".to_owned(),
        };

        println!("  {}: {found} ({})", protocol.interface, protocol.gives);
    }

    compositor.can_show_vibeterm()
}

fn devices() -> bool {
    println!("{BASELINE} or newer");

    let adapters = match Instance::open().and_then(|instance| instance.adapters()) {
        Ok(adapters) => adapters,
        Err(error) => return told_of(&error),
    };

    for adapter in &adapters {
        println!(
            "  {}: {}, {:?}{}",
            adapter.name,
            adapter.version,
            adapter.kind,
            if adapter.can_draw_vibeterm() {
                ""
            } else {
                ", too old"
            }
        );
    }

    if adapters.is_empty() {
        println!("  no device");
    }

    adapters.iter().any(|adapter| adapter.can_draw_vibeterm())
}

fn font(config: &Config) -> bool {
    println!("Font");

    let fonts = Fonts::installed();
    let found = match &config.font.family {
        Some(family) => fonts.family(family),
        None => fonts.monospace(),
    };

    match found {
        Ok(typeface) => {
            let lettering = lettering(&config.font, fonts.hinting(), 1.0, 1.0);
            let CellSize { width, height } = metrics_at(&typeface, lettering).cell;

            println!(
                "  {}: a cell is {width} by {height} pixels",
                typeface.family
            );
            println!(
                "  the interface is written in {}",
                super::app::interface_of(config, &fonts, &typeface, &mut Vec::new())
                    .typeface()
                    .family
            );
            println!("  the desktop asks for hinting {:?}", fonts.hinting());
            true
        }

        Err(error) => told_of(&error),
    }
}

fn told_of(error: &dyn std::error::Error) -> bool {
    println!("  {error}");
    false
}
