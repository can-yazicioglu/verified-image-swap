//! The flash driver that the swap needs, and what it has to promise.
#![cfg_attr(verus_only, verus::trusted)]

use crate::prelude::*;

verus! {

/// A flash with sectors of equal size. A sector is made of write units of `W` bytes.
///
/// A power cut is an operation that fails: it leaves the unit or sector it was working on in any
/// state, and the flash cannot be used again before the next power-on. A driver that reports an
/// error is treated in exactly the same way.
///
/// A unit that was cut has to read the same every time until it is erased or programmed again. If a
/// read fails because the check bits of the unit are wrong, the driver must not pass this error on,
/// or no later boot gets past this unit. It returns a fixed content instead. But a unit that was erased
/// has to read as all ones, also if its check bits are wrong, see docs/contracts.md.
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

    /// The promise of steady reads: each read gives what the flash holds, also in a unit that was cut.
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

    /// The promise of no other damage: a cut can leave anything in this sector, but it changes no other.
    fn erase(&mut self, sector: u32) -> (r: Result<(), Self::Error>)
        requires
            old(self).run().on,
            sector < old(self)@.len(),
        ensures
            final(self).run().after(old(self).run(), r is Ok),
            final(self).run().erases == old(self).run().erases + 1,
            r is Ok ==> erased(old(self)@, sector as int, final(self)@),
            r is Err ==> {
                ||| final(self)@ == old(self)@
                ||| cut_in_erase(old(self)@, sector as int, final(self)@)
                ||| erased(old(self)@, sector as int, final(self)@)
            },
    ;

    /// The same promise for a program step: a cut changes no other unit. The contract says when a step on
    /// this unit may begin.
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

/// What happens around the library. Only the theorems need it.
#[cfg(verus_only)]
pub trait Device<const W: usize>: Flash<W> {
    /// The power comes on again after a cut.
    fn power_on(&mut self)
        ensures
            final(self)@ == old(self)@,
            final(self).run() == (Run { on: true, ..old(self).run() }),
    ;

    /// The application writes what it likes to the sectors of one image: a new image, a part of one or
    /// nothing at all.
    fn write_image(&mut self, first: u32, len: u32)
        ensures
            final(self).run() == old(self).run(),
            only_image_changed(old(self)@, final(self)@, first, len),
    ;
}

} // verus!
