//! Exchange of two firmware images in flash, written so that it survives power cuts.
#![no_std]
#![forbid(unsafe_code)]

mod copy;
mod flash;
pub mod marks;
#[cfg(verus_only)]
mod model;
mod prelude;
mod slots;
mod swap;
#[cfg(verus_only)]
mod theorems;
#[cfg(verus_only)]
mod witness;

pub use flash::Flash;
pub use slots::Slots;
pub use swap::{Boot, Swap};
