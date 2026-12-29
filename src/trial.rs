//! The swap on trial: the new image has to confirm itself, or the next boot brings the old one back.
//!
//! This is one job of twice the length. The first half exchanges the images, the second half
//! exchanges them again. A boot stops between the two and starts the new image. From then on the way
//! back is due, and `confirm` ends the job early.
use crate::copy::copy_sector;
use crate::flash::Flash;
use crate::marks::*;
use crate::prelude::*;
use crate::slots::Slots;

verus! {

/// The swap on trial. If the new image does not say that it works, the next boot brings the old one back.
///
/// It consists of two slots, a scratch sector and two logs with a pointer. The function `new` makes one
/// and checks that the sectors fit the flash.
pub struct Trial<const W: usize> {
    pub slots: Slots,
    pub marks: TwoLogs,
    /// Write units in each sector.
    pub units: u32,
}

/// What a boot did when it was not interrupted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tried {
    /// No trial was due. The image in slot A is kept.
    NothingToDo,
    /// The new image is in slot A, for this one run. If it does not confirm itself, the next boot
    /// brings the old one back, which waits in slot B.
    OnTrial,
    /// The new image has not confirmed itself. The old one is back in slot A.
    WentBack,
}

/// How far a trial is.
#[cfg(verus_only)]
pub enum Phase {
    Idle,
    /// The new image is to be tried. The images are being exchanged, or will be.
    Due,
    /// The old image is to come back. The images are exchanged, or on their way back.
    Back,
}

/// What the flash means as a whole. `a` is the image that belongs to slot A if the trial fails.
#[cfg(verus_only)]
pub struct Meant<const W: usize> {
    pub elsewhere: Seq<Option<Sector<W>>>,
    pub a: Seq<Seq<[u8; W]>>,
    pub b: Seq<Seq<[u8; W]>>,
    pub phase: Phase,
}

impl<const W: usize> Trial<W> {
    /// The steps of one exchange.
    pub open spec fn half(&self) -> int {
        self.slots.steps()
    }

    pub open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& self.slots.fit(m.len() as int)
        &&& Marks::<W>::steps(&self.marks) == 2 * self.half()
        &&& Marks::<W>::fits(&self.marks, m)
        &&& forall|s: int| #[trigger]
            self.slots.owns(s) ==> m[s].len() == self.units && !Marks::<W>::sectors(
                &self.marks,
            ).contains(s)
    }

    pub open spec fn job(&self, m: Memory<W>) -> Option<int> {
        Marks::<W>::job(&self.marks, m)
    }

    /// The image that was in slot A before the trial, put together after `k` steps.
    pub open spec fn image_a(&self, m: Memory<W>, k: int) -> Seq<Seq<[u8; W]>> {
        if k < self.half() {
            self.slots.image_a(m, k)
        } else {
            self.slots.image_b(m, k - self.half())
        }
    }

    pub open spec fn image_b(&self, m: Memory<W>, k: int) -> Seq<Seq<[u8; W]>> {
        if k < self.half() {
            self.slots.image_b(m, k)
        } else {
            self.slots.image_a(m, k - self.half())
        }
    }

    /// After `k` steps no part of an image is in a sector with a unit that was cut.
    pub open spec fn homes_are_whole(&self, m: Memory<W>, k: int) -> bool {
        self.slots.homes_are_whole(
            m,
            if k < self.half() {
                k
            } else {
                k - self.half()
            },
        )
    }

    /// No part of the two images is in a sector with a unit that was cut.
    pub open spec fn images_are_whole(&self, m: Memory<W>) -> bool {
        self.homes_are_whole(
            m,
            match self.job(m) {
                Some(k) => k,
                None => 0,
            },
        )
    }

    pub open spec fn elsewhere(&self, m: Memory<W>) -> Seq<Option<Sector<W>>> {
        Seq::new(
            m.len(),
            |s: int|
                if self.slots.owns(s) || Marks::<W>::sectors(&self.marks).contains(s) {
                    None
                } else {
                    Some(m[s])
                },
        )
    }

    pub open spec fn meaning(&self, m: Memory<W>) -> Meant<W> {
        let (k, phase) = match self.job(m) {
            None => (0, Phase::Idle),
            Some(k) => (
                k,
                if k < self.half() {
                    Phase::Due
                } else {
                    Phase::Back
                },
            ),
        };
        Meant { elsewhere: self.elsewhere(m), a: self.image_a(m, k), b: self.image_b(m, k), phase }
    }

    /// The new image is in slot A and has not confirmed itself.
    pub open spec fn on_trial(&self, m: Memory<W>) -> bool {
        self.job(m) == Some(self.half())
    }

    /// The new image has confirmed itself. The images have changed places for good.
    pub open spec fn confirmed(before: Meant<W>) -> Meant<W> {
        Meant { a: before.b, b: before.a, phase: Phase::Idle, ..before }
    }

    /// The same images in another phase.
    pub open spec fn later(before: Meant<W>, phase: Phase) -> Meant<W> {
        Meant { phase, ..before }
    }

    /// When nothing is due, both images are complete in their slots.
    pub proof fn ends(&self, m: Memory<W>)
        requires
            self.meaning(m).phase is Idle,
        ensures
            self.meaning(m).a == image(m, self.slots.a, self.slots.len),
            self.meaning(m).b == image(m, self.slots.b, self.slots.len),
    {
        self.slots.first_and_last(m);
    }

    /// The images at the seams of the job: at its start, between the two halves and at its end.
    pub proof fn seams(&self, m: Memory<W>)
        requires
            self.slots.len >= 1,
        ensures
            self.image_a(m, 0) == image(m, self.slots.a, self.slots.len),
            self.image_b(m, 0) == image(m, self.slots.b, self.slots.len),
            self.slots.image_a(m, self.half()) == self.image_a(m, self.half()),
            self.slots.image_b(m, self.half()) == self.image_b(m, self.half()),
            self.image_a(m, self.half()) == image(m, self.slots.b, self.slots.len),
            self.image_b(m, self.half()) == image(m, self.slots.a, self.slots.len),
            self.image_a(m, 2 * self.half()) == self.image_a(m, 0),
            self.image_b(m, 2 * self.half()) == self.image_b(m, 0),
            self.homes_are_whole(m, 2 * self.half()) == self.homes_are_whole(m, 0),
    {
        self.slots.first_and_last(m);
    }

    /// A change of the marks leaves the images alone.
    proof fn only_marks_changed(&self, before: Memory<W>, after: Memory<W>, k: int)
        requires
            self.fits(before),
            Marks::<W>::fits(&self.marks, after),
            0 <= k <= 2 * self.half(),
            only_changed_in(before, after, Marks::<W>::sectors(&self.marks)),
        ensures
            self.fits(after),
            self.elsewhere(after) == self.elsewhere(before),
            self.image_a(after, k) == self.image_a(before, k),
            self.image_b(after, k) == self.image_b(before, k),
            self.homes_are_whole(after, k) == self.homes_are_whole(before, k),
    {
        if k < self.half() {
            self.slots.homes_are_enough(before, after, k);
        } else {
            self.slots.homes_are_enough(before, after, k - self.half());
        }
        assert(self.elsewhere(after) =~= self.elsewhere(before));
    }

    /// The target of the copy in step `k` holds neither marks nor anything that is still needed.
    proof fn only_target_changed(&self, before: Memory<W>, after: Memory<W>, k: int, copy: int)
        requires
            self.fits(before),
            0 <= k < 2 * self.half(),
            copy == if k < self.half() {
                k
            } else {
                k - self.half()
            },
            only_sector_changed(before, after, self.slots.target(copy)),
        ensures
            self.fits(after),
            self.elsewhere(after) == self.elsewhere(before),
            self.job(after) == self.job(before),
            forall|pen: <TwoLogs as Marks<W>>::Pen|
                Marks::<W>::in_hand(&self.marks, pen, before) == #[trigger] Marks::<W>::in_hand(
                    &self.marks,
                    pen,
                    after,
                ),
            self.image_a(after, k) == self.image_a(before, k),
            self.image_b(after, k) == self.image_b(before, k),
            self.homes_are_whole(after, k) == self.homes_are_whole(before, k),
    {
        assert(self.slots.owns(self.slots.target(copy)));
        Marks::<W>::in_range(&self.marks, before);
        Marks::<W>::own_sectors_are_enough(&self.marks, before, after);
        self.slots.homes_are_enough(before, after, copy);
        assert(self.elsewhere(after) =~= self.elsewhere(before));
    }

    /// The application may write to slot B while nothing is due, completely or in part. Then the image in
    /// slot A is as it was, and still nothing is due.
    pub proof fn a_new_image_may_come(&self, before: Memory<W>, after: Memory<W>)
        requires
            self.fits(before),
            self.meaning(before).phase is Idle,
            only_image_changed(before, after, self.slots.b, self.slots.len),
        ensures
            self.fits(after),
            self.elsewhere(after) == self.elsewhere(before),
            self.meaning(after) == (Meant { b: self.meaning(after).b, ..self.meaning(before) }),
    {
        let Slots { a, b, len, .. } = self.slots;
        Marks::<W>::in_range(&self.marks, before);
        assert forall|s: int|
            Marks::<W>::sectors(&self.marks).contains(s) implies #[trigger] before[s]
            == after[s] by {
            assert(!self.slots.owns(s));
        }
        Marks::<W>::own_sectors_are_enough(&self.marks, before, after);
        assert forall|i: int| 0 <= i < len implies #[trigger] after[a + i] == before[a + i] by {
            assert(self.slots.owns(a + i));
        }
        assert(image(after, a, len) =~= image(before, a, len));
        self.ends(before);
        self.ends(after);
        assert(self.elsewhere(after) =~= self.elsewhere(before)) by {
            assert forall|s: int|
                0 <= s < before.len() && !self.slots.owns(s) implies #[trigger] after[s]
                == before[s] by {
                if self.slots.b <= s < self.slots.b + len {
                    assert(self.slots.owns(s));
                }
            }
        }
    }

    /// Prepares the marks before the first use, see `Swap::format`.
    pub fn format<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.fits(final(flash)@),
            in_place(old(flash)@, final(flash)@, self.slots.a, self.slots.b, self.slots.len),
            self.elsewhere(final(flash)@) == self.elsewhere(old(flash)@),
            r is Ok ==> self.meaning(final(flash)@).phase is Idle,
            self.homes_are_whole(final(flash)@, 0) == self.homes_are_whole(old(flash)@, 0),
    {
        let formatted = Marks::<W>::format(&self.marks, flash);
        proof {
            self.only_marks_changed(old(flash)@, flash@, 0);
            self.seams(old(flash)@);
            self.seams(flash@);
        }
        formatted
    }

    /// Asks for a trial at the next boot. If one is due or not decided yet, nothing changes. If the
    /// request is cut, it counts in full or not at all.
    pub fn request<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.fits(final(flash)@),
            ({
                let before = self.meaning(old(flash)@);
                let after = self.meaning(final(flash)@);
                match before.phase {
                    Phase::Idle => after == Self::later(before, Phase::Due) || (r is Err && after
                        == before),
                    _ => final(flash)@ == old(flash)@,
                }
            }),
            self.images_are_whole(old(flash)@) ==> self.images_are_whole(final(flash)@),
    {
        if Marks::<W>::load(&self.marks, flash)?.is_some() {
            return Ok(());
        }
        let asked = Marks::<W>::request(&self.marks, flash);
        proof {
            self.only_marks_changed(old(flash)@, flash@, 0);
        }
        asked
    }

    /// Goes on with what is due: the exchange that puts the new image on trial, or the way back.
    ///
    /// After an error slot A can hold parts of both images. It may only start once a boot has got through.
    pub fn boot<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<Tried, F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.fits(final(flash)@),
            ({
                let before = self.meaning(old(flash)@);
                let after = self.meaning(final(flash)@);
                match (before.phase, r) {
                    (Phase::Idle, _) => final(flash)@ == old(flash)@ && (r matches Ok(tried)
                        ==> tried is NothingToDo),
                    (Phase::Due, Ok(tried)) => tried is OnTrial && self.on_trial(final(flash)@)
                        && after == Self::later(before, Phase::Back),
                    (Phase::Due, Err(_)) => after == before || (self.on_trial(final(flash)@)
                        && after == Self::later(before, Phase::Back)),
                    (Phase::Back, Ok(tried)) => tried is WentBack && after == Self::later(
                        before,
                        Phase::Idle,
                    ),
                    (Phase::Back, Err(_)) => after == before || after == Self::later(
                        before,
                        Phase::Idle,
                    ),
                }
            }),
            self.images_are_whole(old(flash)@) ==> self.images_are_whole(final(flash)@),
    {
        proof {
            Marks::<W>::in_range(&self.marks, flash@);
        }
        let mut done = match Marks::<W>::load(&self.marks, flash)? {
            None => return Ok(Tried::NothingToDo),
            Some(done) => done,
        };
        let half = 3 * self.slots.len;
        // The step of the job that is the first copy of this half.
        let first = if done < half {
            0
        } else {
            half
        };
        let ghost before = self.meaning(flash@);
        let resumed = Marks::<W>::resume(&self.marks, flash, done);
        proof {
            self.only_marks_changed(old(flash)@, flash@, done as int);
        }
        let mut pen = resumed?;
        loop
            invariant
                flash.run().after(old(flash).run(), true),
                self.fits(flash@),
                self.job(flash@) == Some(done as int),
                Marks::<W>::in_hand(&self.marks, pen, flash@),
                half == self.half(),
                first == 0 || first == half,
                first <= done < first + half,
                before == self.meaning(old(flash)@),
                before == self.meaning(flash@),
                self.images_are_whole(old(flash)@) ==> self.images_are_whole(flash@),
            decreases first + half - done,
        {
            let ghost step = done as int;
            let copy = done - first;
            let (source, target) = self.slots.step(copy);
            proof {
                assert(self.slots.owns(source as int));
                assert(self.slots.owns(target as int));
                self.slots.a_step_reads_a_home(flash@, copy as int);
                // No copy reads a unit that was cut.
                assert(self.images_are_whole(old(flash)@) ==> crate::slots::whole(
                    flash@[source as int],
                ));
            }
            let ghost m = flash@;
            let copied = copy_sector(flash, source, target, self.units);
            proof {
                self.only_target_changed(m, flash@, step, copy as int);
            }
            copied?;
            proof {
                self.slots.homes_move(flash@, copy as int);
                self.seams(flash@);
            }
            let ghost m = flash@;
            let marked = Marks::<W>::advance(&self.marks, flash, pen, done);
            proof {
                self.only_marks_changed(m, flash@, step);
                self.only_marks_changed(m, flash@, step + 1);
                self.seams(flash@);
            }
            pen = marked?;
            done += 1;
            if done == first + half {
                return Ok(
                    if first == 0 {
                        Tried::OnTrial
                    } else {
                        Tried::WentBack
                    },
                );
            }
        }
    }

    /// The new image says that it works. From then on it stays. If this is cut, it stays or the next
    /// boot brings the old one back. Without a trial nothing changes.
    pub fn confirm<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            self.fits(final(flash)@),
            ({
                let before = self.meaning(old(flash)@);
                let after = self.meaning(final(flash)@);
                if self.on_trial(old(flash)@) {
                    after == Self::confirmed(before) || (r is Err && self.on_trial(final(flash)@)
                        && after == before)
                } else {
                    final(flash)@ == old(flash)@
                }
            }),
            self.images_are_whole(old(flash)@) ==> self.images_are_whole(final(flash)@),
    {
        if Marks::<W>::load(&self.marks, flash)? != Some(3 * self.slots.len) {
            return Ok(());
        }
        // All steps are done, so there is nothing to do any more.

        let ended = self.marks.jump(flash, self.marks.steps);
        proof {
            self.only_marks_changed(old(flash)@, flash@, 0);
            self.only_marks_changed(old(flash)@, flash@, self.half());
            self.seams(old(flash)@);
            self.seams(flash@);
        }
        ended
    }

    /// `None` if these sectors do not fit the flash. All proofs count on this check.
    pub fn new<F: Flash<W>>(flash: &F, slots: Slots, logs: [u32; 2], pointer: u32) -> (r: Option<
        Self,
    >)
        ensures
            r matches Some(trial) ==> trial.fits(flash@) && trial.uses(slots, logs, pointer),
            r is None ==> forall|trial: Self| #[trigger]
                trial.fits(flash@) ==> !trial.uses(slots, logs, pointer),
    {
        let steps = slots.len.checked_mul(6)?;
        let units = flash.units_per_sector();
        let sectors = flash.sectors();
        let marks = TwoLogs { logs, pointer, steps, units };
        assert(shaped(flash@, sectors, units));
        assert(forall|s: int|
            #![trigger Marks::<W>::sectors(&marks).contains(s)]
            #![trigger slots.owns(s)]
            slots.owns(s) <==> slots.a <= s < slots.a + slots.len || slots.b <= s < slots.b
                + slots.len || slots.scratch <= s < slots.scratch + 1);
        if slots.fit_in(sectors) && Marks::<W>::fits_in(&marks, sectors, units) && Marks::<
            W,
        >::avoid(&marks, slots.a, slots.len) && Marks::<W>::avoid(&marks, slots.b, slots.len)
            && Marks::<W>::avoid(&marks, slots.scratch, 1) {
            Some(Trial { slots, marks, units })
        } else {
            None
        }
    }

    pub open spec fn uses(&self, slots: Slots, logs: [u32; 2], pointer: u32) -> bool {
        self.slots == slots && self.marks.logs == logs && self.marks.pointer == pointer
    }
}

} // verus!
