//! The lowest version that may run. A power cut never makes it go down.
//!
//! These are the two logs and the pointer of L3 without the marks. A new number goes into the log that
//! does not count, and only when it is complete the pointer turns.
use crate::flash::Flash;
use crate::marks::*;
use crate::prelude::*;

verus! {

/// The lowest version that may run. A boot loader raises it to the version of the image that is kept, and
/// before it starts an image it asks whether this one is allowed.
///
/// It consists of two sectors for the number and one for the pointer. The function `new` makes one and
/// checks that these sectors fit the flash. It cannot see whether something else uses them.
pub struct Floor {
    pub marks: TwoLogs,
}

impl Floor {
    /// The largest version that can be kept.
    pub const LARGEST: u32 = u32::MAX - 1;

    pub open spec fn fits<const W: usize>(&self, m: Memory<W>) -> bool {
        &&& self.marks.steps == u32::MAX
        &&& Marks::<W>::fits(&self.marks, m)
    }

    /// The number that the flash holds, and 0 if there is none yet.
    pub open spec fn version<const W: usize>(&self, m: Memory<W>) -> int {
        match Marks::<W>::job(&self.marks, m) {
            None => 0,
            Some(version) => version,
        }
    }

    /// Prepares the sectors before the first use. Afterwards every version may run.
    pub fn format<const W: usize, F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            only_changed_in(old(flash)@, final(flash)@, Marks::<W>::sectors(&self.marks)),
            self.fits(final(flash)@),
            r is Ok ==> self.version(final(flash)@) == 0,
    {
        Marks::<W>::format(&self.marks, flash)
    }

    /// The lowest version that may run.
    pub fn get<const W: usize, F: Flash<W>>(&self, flash: &mut F) -> (r: Result<u32, F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash)@ == old(flash)@,
            final(flash).run().after(old(flash).run(), r is Ok),
            r matches Ok(version) ==> version == self.version(old(flash)@),
    {
        match Marks::<W>::load(&self.marks, flash)? {
            None => Ok(0),
            Some(version) => Ok(version),
        }
    }

    /// Whether an image of this version may run. The largest number of all is no version, because an erased
    /// sector reads like that.
    pub fn allows<const W: usize, F: Flash<W>>(&self, flash: &mut F, version: u32) -> (r: Result<
        bool,
        F::Error,
    >)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash)@ == old(flash)@,
            final(flash).run().after(old(flash).run(), r is Ok),
            r matches Ok(yes) ==> yes == (self.version(old(flash)@) <= version <= Self::LARGEST),
    {
        let lowest = self.get(flash)?;
        Ok(lowest <= version && version <= Self::LARGEST)
    }

    /// From now on no version below this one may run. If this is cut, it counts or it does not. Nothing
    /// changes if the version is not higher than the present one, or if it is the largest number of all.
    pub fn raise<const W: usize, F: Flash<W>>(&self, flash: &mut F, version: u32) -> (r: Result<
        (),
        F::Error,
    >)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            only_changed_in(old(flash)@, final(flash)@, Marks::<W>::sectors(&self.marks)),
            self.fits(final(flash)@),
            ({
                let (before, after) = (self.version(old(flash)@), self.version(final(flash)@));
                if before < version <= Self::LARGEST {
                    after == version || (r is Err && after == before)
                } else {
                    after == before
                }
            }),
    {
        if version > Self::LARGEST || version <= self.get(flash)? {
            return Ok(());
        }
        self.marks.jump(flash, version)
    }

    /// `None` if these sectors do not fit the flash. All proofs count on this check.
    pub fn new<const W: usize, F: Flash<W>>(flash: &F, records: [u32; 2], pointer: u32) -> (r:
        Option<Self>)
        ensures
            r matches Some(floor) ==> floor.fits(flash@) && floor.uses(records, pointer),
            r is None ==> forall|floor: Self| #[trigger]
                floor.fits(flash@) ==> !floor.uses(records, pointer),
    {
        let units = flash.units_per_sector();
        let sectors = flash.sectors();
        let marks = TwoLogs { logs: records, pointer, steps: u32::MAX, units };
        assert(shaped(flash@, sectors, units));
        if Marks::<W>::fits_in(&marks, sectors, units) {
            Some(Floor { marks })
        } else {
            None
        }
    }

    pub open spec fn uses(&self, records: [u32; 2], pointer: u32) -> bool {
        self.marks.logs == records && self.marks.pointer == pointer
    }
}

} // verus!
