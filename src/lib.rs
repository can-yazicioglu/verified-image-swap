//! Exchange of two firmware images in flash, written so that it survives power cuts.
#![no_std]
#![forbid(unsafe_code)]

mod flash;
#[cfg(verus_only)]
mod model;
mod prelude;

pub use flash::Flash;
