//! Exchange of two firmware images in flash, written so that it survives power cuts.
#![no_std]
#![forbid(unsafe_code)]

mod flash;
pub mod marks;
#[cfg(verus_only)]
mod model;
mod prelude;

pub use flash::Flash;
