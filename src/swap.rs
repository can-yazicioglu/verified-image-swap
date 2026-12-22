//! The swap: ask for it, and carry it out at the next boot, however often that is interrupted.
use crate::copy::copy_sector;
use crate::flash::Flash;
use crate::marks::*;
use crate::prelude::*;
use crate::slots::Slots;

verus! {

/// Two slots, a scratch sector and a way to keep the progress.
pub struct Swap<const W: usize, M> {
    pub slots: Slots,
    pub marks: M,
    /// Write units in each sector.
    pub units: u32,
}

/// What a boot did when it was not interrupted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boot {
    NothingToDo,
    Swapped,
}

/// What the flash means as a whole: two complete images, and whether they are to change places.
/// Half-finished states mean the images they are made from.
#[cfg(verus_only)]
pub struct Meaning<const W: usize> {
    /// What all other sectors hold. Nothing here ever changes them.
    pub elsewhere: Seq<Option<Sector<W>>>,
    pub a: Seq<Seq<[u8; W]>>,
    pub b: Seq<Seq<[u8; W]>>,
    pub due: bool,
}

impl<const W: usize, M: Marks<W>> Swap<W, M> {
    pub open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& self.slots.fit(m.len() as int)
        &&& self.marks.steps() == self.slots.steps()
        &&& self.marks.fits(m)
        &&& forall|s: int| #[trigger]
            self.slots.owns(s) ==> m[s].len() == self.units && !self.marks.sectors().contains(s)
    }

    /// Every state that a cut can leave behind.
    pub open spec fn recoverable(&self, m: Memory<W>) -> bool {
        self.fits(m) && self.marks.legible(m)
    }

    pub open spec fn meaning(&self, m: Memory<W>) -> Meaning<W> {
        let k = match self.marks.done(m) {
            Some(k) => k,
            None => 0,
        };
        Meaning {
            elsewhere: self.elsewhere(m),
            a: self.slots.image_a(m, k),
            b: self.slots.image_b(m, k),
            due: self.marks.done(m) is Some,
        }
    }

    pub open spec fn elsewhere(&self, m: Memory<W>) -> Seq<Option<Sector<W>>> {
        Seq::new(
            m.len(),
            |s: int|
                if self.slots.owns(s) || self.marks.sectors().contains(s) {
                    None
                } else {
                    Some(m[s])
                },
        )
    }

    /// The meaning after a request.
    pub open spec fn asked(before: Meaning<W>) -> Meaning<W> {
        Meaning { due: true, ..before }
    }

    /// The meaning after a swap.
    pub open spec fn swapped(before: Meaning<W>) -> Meaning<W> {
        Meaning { a: before.b, b: before.a, due: false, ..before }
    }

    /// How many steps are done. A device with nothing to do has done them all.
    pub open spec fn progress(&self, m: Memory<W>) -> int {
        match self.marks.done(m) {
            Some(k) => k,
            None => self.slots.steps(),
        }
    }

    /// The erases that `steps` steps need: one for the copy, and those for the mark.
    pub open spec fn price(&self, steps: int) -> int {
        (1 + self.marks.mark_cost()) * steps
    }

    pub proof fn prices_add_up(&self, done: int, more: int)
        ensures
            self.price(done + more) == self.price(done) + self.price(more),
            self.price(1) == 1 + self.marks.mark_cost(),
            self.price(0) == 0,
    {
        let each = 1 + self.marks.mark_cost();
        assert(each * (done + more) == each * done + each * more) by (nonlinear_arith);
    }

    /// A change of the marks leaves the images alone.
    proof fn only_marks_changed(&self, before: Memory<W>, after: Memory<W>, k: int)
        requires
            self.fits(before),
            self.marks.fits(after),
            0 <= k <= self.slots.steps(),
            only_changed_in(before, after, self.marks.sectors()),
        ensures
            self.fits(after),
            self.elsewhere(after) == self.elsewhere(before),
            self.slots.image_a(after, k) == self.slots.image_a(before, k),
            self.slots.image_b(after, k) == self.slots.image_b(before, k),
    {
        self.slots.homes_are_enough(before, after, k);
        assert(self.elsewhere(after) =~= self.elsewhere(before));
    }

    /// The target of step `k` holds neither marks nor anything that is still needed.
    proof fn only_target_changed(&self, before: Memory<W>, after: Memory<W>, k: int)
        requires
            self.fits(before),
            0 <= k < self.slots.steps(),
            only_sector_changed(before, after, self.slots.target(k)),
        ensures
            self.fits(after),
            self.elsewhere(after) == self.elsewhere(before),
            self.marks.legible(after) == self.marks.legible(before),
            self.marks.done(after) == self.marks.done(before),
            forall|pen: M::Pen|
                self.marks.in_hand(pen, before) == #[trigger] self.marks.in_hand(pen, after),
            self.slots.image_a(after, k) == self.slots.image_a(before, k),
            self.slots.image_b(after, k) == self.slots.image_b(before, k),
    {
        assert(self.slots.owns(self.slots.target(k)));
        self.marks.in_range(before);
        self.marks.own_sectors_are_enough(before, after);
        self.slots.homes_are_enough(before, after, k);
        assert(self.elsewhere(after) =~= self.elsewhere(before));
    }

    /// `None` if and only if sectors overlap or do not exist, or are too small for the marks.
    fn checked<F: Flash<W>>(flash: &F, slots: Slots, marks: M) -> (r: Option<Self>)
        requires
            marks.steps() == slots.steps(),
        ensures
            r matches Some(swap) ==> swap.fits(flash@) && swap.slots == slots && swap.marks
                == marks,
            r is None ==> forall|swap: Self| #[trigger]
                swap.fits(flash@) ==> swap.slots != slots || swap.marks != marks,
    {
        let sectors = flash.sectors();
        let units = flash.units_per_sector();
        assert(shaped(flash@, sectors, units));
        // The three calls of `avoid` below cover exactly the sectors that the slots own.
        assert(forall|s: int|
            #![trigger marks.sectors().contains(s)]
            #![trigger slots.owns(s)]
            slots.owns(s) <==> slots.a <= s < slots.a + slots.len || slots.b <= s < slots.b
                + slots.len || slots.scratch <= s < slots.scratch + 1);
        if slots.fit_in(sectors) && marks.fits_in(sectors, units) && marks.avoid(slots.a, slots.len)
            && marks.avoid(slots.b, slots.len) && marks.avoid(slots.scratch, 1) {
            Some(Swap { slots, marks, units })
        } else {
            None
        }
    }

    /// Prepares the marks once, before the first use. If this is cut, do it again.
    pub fn format<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.fits(final(flash)@),
            final(flash).run().erases <= old(flash).run().erases + self.marks.format_cost(),
            in_place(old(flash)@, final(flash)@, self.slots.a, self.slots.b, self.slots.len),
            self.elsewhere(final(flash)@) == self.elsewhere(old(flash)@),
            r is Ok ==> self.recoverable(final(flash)@) && !self.meaning(final(flash)@).due,
    {
        let formatted = self.marks.format(flash);
        proof {
            self.only_marks_changed(old(flash)@, flash@, 0);
            self.slots.first_and_last(old(flash)@);
            self.slots.first_and_last(flash@);
        }
        formatted
    }

    /// Asks for a swap at the next boot. If one is due already, nothing changes. If the request is
    /// cut, it counts in full or not at all.
    pub fn request<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.recoverable(old(flash)@),
            self.marks.holds_under(old(flash).run().contract),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + self.marks.request_cost(),
            self.recoverable(final(flash)@),
            ({
                let before = self.meaning(old(flash)@);
                let after = self.meaning(final(flash)@);
                after == Self::asked(before) || (r is Err && after == before)
            }),
            self.meaning(old(flash)@).due ==> final(flash)@ == old(flash)@,
            !self.meaning(old(flash)@).due && self.meaning(final(flash)@).due ==> self.progress(
                final(flash)@,
            ) == 0,
    {
        if self.marks.load(flash)?.is_some() {
            return Ok(());
        }
        let asked = self.marks.request(flash);
        proof {
            self.only_marks_changed(old(flash)@, flash@, 0);
        }
        asked
    }

    /// Carries out a swap that is due, from its start or from where a power cut has left it.
    ///
    /// If this is cut, the swap is still due and can go on from there, or it is complete.
    pub fn boot<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<Boot, F::Error>)
        requires
            old(flash).run().on,
            self.recoverable(old(flash)@),
            self.marks.holds_under(old(flash).run().contract),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.recoverable(final(flash)@),
            ({
                let before = self.meaning(old(flash)@);
                let after = self.meaning(final(flash)@);
                match r {
                    Ok(Boot::NothingToDo) => !before.due && final(flash)@ == old(flash)@,
                    Ok(Boot::Swapped) => before.due && after == Self::swapped(before),
                    Err(_) => after == before || (before.due && after == Self::swapped(before)),
                }
            }),
            // No cut throws the progress back, and it costs at most the step it has hit.
            ({
                let steps = self.progress(final(flash)@) - self.progress(old(flash)@);
                let lost = if r is Ok {
                    0
                } else {
                    self.price(1)
                };
                &&& steps >= 0
                &&& final(flash).run().erases <= old(flash).run().erases + self.marks.resume_cost()
                    + self.price(steps) + lost
            }),
    {
        proof {
            self.marks.in_range(flash@);
            self.prices_add_up(0, 0);
        }
        let mut done = match self.marks.load(flash)? {
            None => return Ok(Boot::NothingToDo),
            Some(done) => done,
        };
        let ghost start = done as int;
        let ghost before = self.meaning(flash@);
        let resumed = self.marks.resume(flash, done);
        proof {
            self.only_marks_changed(old(flash)@, flash@, done as int);
        }
        let mut pen = resumed?;
        loop
            invariant
                flash.run().after(old(flash).run(), true),
                self.recoverable(flash@),
                self.marks.holds_under(flash.run().contract),
                self.marks.done(flash@) == Some(done as int),
                self.marks.in_hand(pen, flash@),
                0 <= start <= done < self.slots.steps(),
                start == self.progress(old(flash)@),
                before == self.meaning(old(flash)@),
                before.due,
                before == self.meaning(flash@),
                flash.run().erases <= old(flash).run().erases + self.marks.resume_cost()
                    + self.price(done - start),
            decreases self.slots.steps() - done,
        {
            let ghost step = done as int;
            let (source, target) = self.slots.step(done);
            proof {
                assert(self.slots.owns(source as int));
                assert(self.slots.owns(target as int));
                self.prices_add_up(step - start, 1);
            }
            let ghost m = flash@;
            let copied = copy_sector(flash, source, target, self.units);
            proof {
                self.only_target_changed(m, flash@, step);
            }
            copied?;
            proof {
                self.slots.homes_move(flash@, step);
            }
            let ghost m = flash@;
            let marked = self.marks.advance(flash, pen, done);
            proof {
                self.only_marks_changed(m, flash@, step);
                self.only_marks_changed(m, flash@, step + 1);
                self.slots.first_and_last(flash@);
            }
            pen = marked?;
            done += 1;
            if done == 3 * self.slots.len {
                return Ok(Boot::Swapped);
            }
        }
    }
}

impl<const W: usize> Swap<W, FlagAndMarks> {
    /// Layout L1. Holds under C1. `None` if these sectors do not fit the flash.
    pub fn with_flag_and_marks<F: Flash<W>>(flash: &F, slots: Slots, marks: u32, flag: u32) -> (r:
        Option<Self>)
        ensures
            r matches Some(swap) ==> swap.fits(flash@) && swap.uses(slots, marks, flag),
            r is None ==> forall|swap: Self| #[trigger]
                swap.fits(flash@) ==> !swap.uses(slots, marks, flag),
    {
        let steps = slots.len.checked_mul(3)?;
        Self::checked(flash, slots, FlagAndMarks { marks, flag, steps })
    }

    pub open spec fn uses(&self, slots: Slots, marks: u32, flag: u32) -> bool {
        self.slots == slots && self.marks.marks == marks && self.marks.flag == flag
    }
}

impl<const W: usize> Swap<W, RotatingRecords> {
    /// Layout L2. Holds under C1 and C2. `None` if these sectors do not fit the flash.
    pub fn with_rotating_records<F: Flash<W>>(flash: &F, slots: Slots, records: [u32; 3]) -> (r:
        Option<Self>)
        ensures
            r matches Some(swap) ==> swap.fits(flash@) && swap.uses(slots, records),
            r is None ==> forall|swap: Self| #[trigger]
                swap.fits(flash@) ==> !swap.uses(slots, records),
    {
        let steps = slots.len.checked_mul(3)?;
        Self::checked(flash, slots, RotatingRecords { records, steps })
    }

    pub open spec fn uses(&self, slots: Slots, records: [u32; 3]) -> bool {
        self.slots == slots && self.marks.records == records
    }
}

impl<const W: usize> Swap<W, TwoLogs> {
    /// Layout L3. Holds under C1 and C2. `None` if these sectors do not fit the flash.
    pub fn with_two_logs<F: Flash<W>>(flash: &F, slots: Slots, logs: [u32; 2], pointer: u32) -> (r:
        Option<Self>)
        ensures
            r matches Some(swap) ==> swap.fits(flash@) && swap.uses(slots, logs, pointer),
            r is None ==> forall|swap: Self| #[trigger]
                swap.fits(flash@) ==> !swap.uses(slots, logs, pointer),
    {
        let steps = slots.len.checked_mul(3)?;
        let units = flash.units_per_sector();
        Self::checked(flash, slots, TwoLogs { logs, pointer, steps, units })
    }

    pub open spec fn uses(&self, slots: Slots, logs: [u32; 2], pointer: u32) -> bool {
        self.slots == slots && self.marks.logs == logs && self.marks.pointer == pointer
    }
}

} // verus!
