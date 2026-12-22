//! What every module needs. A normal build sees only the macro that removes the proofs.
#[cfg(not(verus_only))]
pub use verus_builtin_macros::verus;

#[cfg(verus_only)]
pub use crate::model::*;
#[cfg(verus_only)]
pub use vstd::prelude::*;
