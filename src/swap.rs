//! The swap: ask for it, and carry it out at the next boot, however often that is interrupted.
use crate::copy::copy_sector;
use crate::flash::Flash;
use crate::marks::*;
use crate::prelude::*;
use crate::slots::Slots;

verus! {

/// Two slots, a scratch sector and a way to keep the progress. The functions `with_...` make one and
/// check that the sectors fit the flash. All proofs count on that. The fields are public only because
/// the specifications speak of them.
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

#[cfg(verus_only)]
impl<const W: usize> Meaning<W> {
    /// The meaning after a request.
    pub open spec fn asked(self) -> Meaning<W> {
        Meaning { due: true, ..self }
    }

    /// The meaning after a swap.
    pub open spec fn swapped(self) -> Meaning<W> {
        Meaning { a: self.b, b: self.a, due: false, ..self }
    }
}

impl<const W: usize, M: Marks<W>> Swap<W, M> {
    pub open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& self.slots.fit(m.len() as int)
        &&& self.marks.steps() == self.slots.steps()
        &&& self.marks.fits(m)
        &&& forall|s: int| #[trigger]
            self.slots.owns(s) ==> m[s].len() == self.units && !self.marks.sectors().contains(s)
    }

    /// What every boot and every request needs, and what every cut leaves behind. This is the crash
    /// invariant.
    pub open spec fn recoverable(&self, m: Memory<W>) -> bool {
        self.fits(m) && self.marks.legible(m)
    }

    /// Two images and whether they are to change places. This is the abstraction function. With nothing
    /// to do both images are in their slots, as before the first step.
    pub open spec fn meaning(&self, m: Memory<W>) -> Meaning<W> {
        let k = match self.marks.job(m) {
            Some(k) => k,
            None => 0,
        };
        Meaning {
            elsewhere: self.elsewhere(m),
            a: self.slots.image_a(m, k),
            b: self.slots.image_b(m, k),
            due: self.marks.job(m) is Some,
        }
    }

    /// No part of the two images is in a sector with a unit that was cut.
    pub open spec fn images_are_whole(&self, m: Memory<W>) -> bool {
        self.slots.homes_are_whole(
            m,
            match self.marks.job(m) {
                Some(k) => k,
                None => 0,
            },
        )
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

    /// How many steps are done. A device with nothing to do has done them all.
    pub open spec fn progress(&self, m: Memory<W>) -> int {
        match self.marks.job(m) {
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
            self.slots.homes_are_whole(after, k) == self.slots.homes_are_whole(before, k),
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
            self.marks.job(after) == self.marks.job(before),
            forall|pen: M::Pen|
                self.marks.in_hand(pen, before) == #[trigger] self.marks.in_hand(pen, after),
            self.slots.image_a(after, k) == self.slots.image_a(before, k),
            self.slots.image_b(after, k) == self.slots.image_b(before, k),
            self.slots.homes_are_whole(after, k) == self.slots.homes_are_whole(before, k),
    {
        assert(self.slots.owns(self.slots.target(k)));
        self.marks.in_range(before);
        self.marks.own_sectors_are_enough(before, after);
        self.slots.homes_are_enough(before, after, k);
        assert(self.elsewhere(after) =~= self.elsewhere(before));
    }

    /// `None` exactly if `fits` does not hold, for example because sectors overlap or do not exist, or
    /// because the marks have no room.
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

    /// The application may write to slot B while nothing is due, completely or in part. Then the other
    /// image, the marks and all other sectors are as they were, and still nothing is due.
    pub proof fn a_new_image_may_come(&self, before: Memory<W>, after: Memory<W>)
        requires
            self.recoverable(before),
            !self.meaning(before).due,
            only_image_changed(before, after, self.slots.b, self.slots.len),
        ensures
            self.recoverable(after),
            self.meaning(after) == (Meaning {
                b: image(after, self.slots.b, self.slots.len),
                ..self.meaning(before)
            }),
    {
        let Slots { a, b, len, .. } = self.slots;
        self.marks.in_range(before);
        assert forall|s: int| self.marks.sectors().contains(s) implies #[trigger] after[s]
            == before[s] by {
            assert(!self.slots.owns(s));
        }
        self.marks.own_sectors_are_enough(before, after);
        assert forall|s: int| #[trigger] self.slots.owns(s) implies after[s].len()
            == self.units by {}
        assert forall|i: int| 0 <= i < len implies #[trigger] after[a + i] == before[a + i] by {
            assert(self.slots.owns(a + i));
        }
        assert(image(after, a, len) =~= image(before, a, len));
        self.slots.first_and_last(before);
        self.slots.first_and_last(after);
        assert(self.elsewhere(after) =~= self.elsewhere(before)) by {
            assert forall|s: int|
                0 <= s < before.len() && b <= s < b + len implies #[trigger] self.slots.owns(
                s,
            ) by {}
        }
    }

    /// Prepares the marks before the first boot. Repeat this until it returns without an error. The
    /// device cannot tell afterwards whether it was cut, and a boot would take what is left for marks.
    /// So never call it again later. A swap that is due would be forgotten as well, perhaps half-way.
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
            self.slots.homes_are_whole(final(flash)@, 0) == self.slots.homes_are_whole(
                old(flash)@,
                0,
            ),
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
                after == before.asked() || (r is Err && after == before)
            }),
            self.meaning(old(flash)@).due ==> final(flash)@ == old(flash)@,
            !self.meaning(old(flash)@).due && self.meaning(final(flash)@).due ==> self.progress(
                final(flash)@,
            ) == 0,
            self.images_are_whole(old(flash)@) ==> self.images_are_whole(final(flash)@),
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
    /// If this is cut, the swap is still due and can go on from there, or it is complete. After an
    /// error slot A can hold parts of both images. It may only start once a boot has got through.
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
                    Ok(Boot::NothingToDo) => !before.due && final(flash)@ == old(flash)@
                        && final(flash).run().erases == old(flash).run().erases,
                    Ok(Boot::Swapped) => before.due && after == before.swapped(),
                    Err(_) => after == before || (before.due && after == before.swapped()),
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
            self.images_are_whole(old(flash)@) ==> self.images_are_whole(final(flash)@),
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
                self.marks.job(flash@) == Some(done as int),
                self.marks.in_hand(pen, flash@),
                0 <= start <= done < self.slots.steps(),
                start == self.progress(old(flash)@),
                before == self.meaning(old(flash)@),
                before.due,
                before == self.meaning(flash@),
                self.images_are_whole(old(flash)@) ==> self.images_are_whole(flash@),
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
                self.slots.a_step_reads_a_home(flash@, step);
                // No copy reads a unit that was cut.
                assert(self.images_are_whole(old(flash)@) ==> crate::slots::whole(
                    flash@[source as int],
                ));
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
