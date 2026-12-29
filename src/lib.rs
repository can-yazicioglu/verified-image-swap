//! Exchange of two firmware images in flash, sector by sector, that goes on after a power cut.
//!
//! What it can survive depends on what the flash promises about half-finished operations, and on how
//! the progress is kept. `docs/contracts.md` describes the contracts, and `docs/layouts.md` says which
//! layout is proved under which of them.
//!
//! 1. Implement [`Flash`] for the driver.
//! 2. Choose a layout and its sectors, for example with [`Swap::with_two_logs`].
//! 3. Call [`Swap::format`] before the first boot until it gets through, [`Swap::boot`] at every
//!    power-on, and [`Swap::request`] when a new image waits in slot B.
//!
//! [`Trial`] takes the place of [`Swap`] if a new image has to say that it works, and [`Floor`] keeps
//! the lowest version that may run.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(verus_only)]
mod calm;
mod copy;
mod flash;
mod floor;
#[cfg(verus_only)]
mod lemmas;
pub mod marks;
#[cfg(verus_only)]
mod model;
mod prelude;
mod slots;
mod swap;
#[cfg(verus_only)]
mod theorems;
mod trial;
#[cfg(verus_only)]
mod trial_lemmas;
#[cfg(verus_only)]
mod trial_theorems;
#[cfg(verus_only)]
mod unsteady;
#[cfg(verus_only)]
mod votes;
#[cfg(verus_only)]
mod witness;

pub use flash::Flash;
pub use floor::Floor;
pub use slots::Slots;
pub use swap::{Boot, Swap};
pub use trial::{Trial, Tried};
