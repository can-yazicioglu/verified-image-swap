//! What every module needs. A normal build sees only the macro that removes the proofs. The names for
//! the prover stand here one by one, so that none can come in that hides a name of the language, and
//! those of `vstd` come together.
#[cfg(not(verus_only))]
pub use verus_builtin_macros::verus;

#[cfg(verus_only)]
pub use crate::model::{
    content, cut_in_erase, cut_in_program, erased, image, in_place, is_ones, is_zeros,
    only_image_changed, only_sector_changed, programmed, Contract, Memory, Run, Sector, Unit,
};
#[cfg(verus_only)]
pub use vstd::prelude::*;
