//! The flash driver that the swap needs, and what it has to promise.
#![cfg_attr(verus_only, verus::trusted)]

use crate::prelude::*;

verus! {

/// A flash with sectors of equal size. A sector is made of write units of `W` bytes.
///
/// A power cut is an operation that fails: it leaves the unit or sector it was working on in any
/// state, and the flash cannot be used again before the next power-on. A driver that reports an
/// error is treated in exactly the same way.
pub trait Flash<const W: usize>: Sized {
    type Error;

    /// The contents of the flash.
    spec fn view(&self) -> Memory<W>;

    /// The state of this run.
    spec fn run(&self) -> Run;

    fn sectors(&self) -> (n: u32)
        ensures
            n == self@.len(),
    ;

    fn units_per_sector(&self) -> (n: u32)
        ensures
            forall|s: int| 0 <= s < self@.len() ==> (#[trigger] self@[s]).len() == n,
    ;

    fn read(&mut self, sector: u32, unit: u32) -> (r: Result<[u8; W], Self::Error>)
        requires
            old(self).run().on,
            sector < old(self)@.len(),
            unit < old(self)@[sector as int].len(),
        ensures
            final(self)@ == old(self)@,
            final(self).run().after(old(self).run(), r is Ok),
            final(self).run().erases == old(self).run().erases,
            r matches Ok(data) ==> data == old(self)@[sector as int][unit as int].data,
    ;

    fn erase(&mut self, sector: u32) -> (r: Result<(), Self::Error>)
        requires
            old(self).run().on,
            sector < old(self)@.len(),
        ensures
            final(self).run().after(old(self).run(), r is Ok),
            final(self).run().erases <= old(self).run().erases + 1,
            r is Ok ==> erased(old(self)@, sector as int, final(self)@),
            r is Err ==> {
                ||| final(self)@ == old(self)@
                ||| cut_in_erase(old(self)@, sector as int, final(self)@)
                ||| erased(old(self)@, sector as int, final(self)@)
            },
    ;

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; W]) -> (r: Result<(), Self::Error>)
        requires
            old(self).run().on,
            sector < old(self)@.len(),
            unit < old(self)@[sector as int].len(),
            old(self).run().contract.allows(old(self)@[sector as int][unit as int], *data),
        ensures
            final(self).run().after(old(self).run(), r is Ok),
            final(self).run().erases == old(self).run().erases,
            r is Ok ==> programmed(old(self)@, sector as int, unit as int, *data, final(self)@),
            r is Err ==> {
                ||| final(self)@ == old(self)@
                ||| cut_in_program(old(self)@, sector as int, unit as int, final(self)@)
                ||| programmed(old(self)@, sector as int, unit as int, *data, final(self)@)
            },
    ;
}

/// A flash whose power can be switched on again after a cut. Only the theorems need it.
#[cfg(verus_only)]
pub trait Device<const W: usize>: Flash<W> {
    fn power_on(&mut self)
        ensures
            final(self)@ == old(self)@,
            final(self).run() == (Run { on: true, ..old(self).run() }),
    ;
}

} // verus!
