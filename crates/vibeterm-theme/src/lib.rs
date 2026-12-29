mod catalog;
mod error;
mod palette;
mod theme;

pub use crate::{
    catalog::{Catalog, DEFAULT},
    error::{Error, Result},
    theme::{Appearance, Theme},
};
