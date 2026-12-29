mod config;
mod error;
mod font_size;
mod migration;

pub use crate::{
    config::{Config, Cursor, CursorShape, Font, Terminal, Window},
    error::{Error, Result},
    font_size::FontSize,
};
