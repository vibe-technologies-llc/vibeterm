mod device;
mod error;
mod instance;
mod memory;
mod painter;
mod pipeline;
mod quad;
mod surface;
mod swapchain;
mod version;

#[cfg(feature = "faults")]
pub use crate::error::Fault;
pub use crate::{
    error::{Error, Op, Result},
    instance::{Adapter, Instance, Kind, Wanted},
    painter::{Painted, Painter, Patch, Primed, Sheet},
    quad::{Batch, Clip, Look, Paint, PictureId, Quad},
    version::{BASELINE, Version},
};
