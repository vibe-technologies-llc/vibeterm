mod device;
mod error;
mod instance;
mod layers;
mod memory;
mod painter;
mod pipeline;
mod quad;
mod srgb;
mod surface;
mod swapchain;
mod version;

#[cfg(feature = "faults")]
pub use crate::error::Fault;
pub use crate::{
    error::{Error, Op, Result},
    instance::{Adapter, Instance, Kind, Wanted},
    layers::leave_out_a_layer_by,
    painter::{Painted, Painter, Patch, Primed, Sheet, Texels},
    quad::{Batch, Clip, Look, Paint, PictureId, Quad},
    version::{BASELINE, Version},
};
