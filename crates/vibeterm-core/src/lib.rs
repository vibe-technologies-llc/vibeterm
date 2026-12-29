mod colour;
mod error;
mod extent;

pub use crate::{
    colour::Rgb,
    error::{Error, Result},
    extent::{CellSize, GridSize, PixelSize, Position},
};
