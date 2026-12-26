//! L1: one mark per step in one sector, and a flag in another.
use super::units::*;
use super::*;

verus! {

/// Step `k` is done when unit `k` of the sector `marks` is set. The marks count only while the
/// flag is set. They are erased only while it is not, so no half-erased row of marks is ever believed.
/// After `format` the flag itself is erased only while all marks are set or all are erased. Then nothing
/// is lost whatever a cut leaves in it: nothing is due, or a swap is due and no copy is done.
///
/// A swap never erases a mark. That is what makes the layout cheap, and also what ties it to C1:
/// a mark that was cut and still reads as erased has to be programmed a second time.
pub struct FlagAndMarks {
    pub marks: u32,
    pub flag: u32,
    pub steps: u32,
}

/// If this unit reads as erased, C1 lets it be set, because nobody here programs ones.
pub open spec fn can_be_set<const W: usize>(unit: Unit<W>) -> bool {
    is_ones(unit.data) ==> unit.past is Erased || unit.past is CutInProgram
}

impl<const W: usize> Marks<W> for FlagAndMarks {
    type Pen = ();

    open spec fn steps(&self) -> int {
        self.steps as int
    }

    open spec fn sectors(&self) -> Set<int> {
        set![self.marks as int, self.flag as int]
    }

    open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& W >= 1
        &&& self.steps >= 1
        &&& self.marks != self.flag
        &&& self.marks < m.len()
        &&& self.flag < m.len()
        &&& m[self.marks as int].len() >= self.steps
        &&& m[self.flag as int].len() >= 1
    }

    open spec fn holds_under(&self, contract: Contract) -> bool {
        contract is ZeroRetry
    }

    /// While the flag is set, the marks have no gap, and each one that reads as erased can still be set.
    /// After a cut only C1 promises the second part.
    open spec fn legible(&self, m: Memory<W>) -> bool {
        let flag = m[self.flag as int][0];
        let marks = m[self.marks as int];
        is_ones(flag.data) || {
            &&& forall|u: int| 0 <= u < self.steps ==> can_be_set(#[trigger] marks[u])
            &&& forall|u: int, v: int|
                0 <= u < v < self.steps && is_ones((#[trigger] marks[u]).data) ==> is_ones(
                    (#[trigger] marks[v]).data,
                )
        }
    }

    open spec fn job(&self, m: Memory<W>) -> Option<int> {
        if is_ones(m[self.flag as int][0].data) {
            None
        } else {
            due(marks_set(m[self.marks as int], 0, self.steps as int) as int, self.steps as int)
        }
    }

    open spec fn in_hand(&self, pen: (), m: Memory<W>) -> bool {
        true
    }

    open spec fn format_cost(&self) -> nat {
        1
    }

    open spec fn request_cost(&self) -> nat {
        2
    }

    open spec fn resume_cost(&self) -> nat {
        0
    }

    open spec fn mark_cost(&self) -> nat {
        0
    }

    proof fn in_range(&self, m: Memory<W>) {
    }

    proof fn own_sectors_are_enough(&self, m1: Memory<W>, m2: Memory<W>) {
        assert(Marks::<W>::sectors(self).contains(self.marks as int));
        assert(Marks::<W>::sectors(self).contains(self.flag as int));
    }

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        W >= 1 && self.steps >= 1 && self.steps <= units && self.marks != self.flag && self.marks
            < sectors && self.flag < sectors
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        proof {
            assert(Marks::<W>::sectors(self).contains(self.marks as int));
            assert(Marks::<W>::sectors(self).contains(self.flag as int));
        }
        outside(self.marks, first, len) && outside(self.flag, first, len)
    }

    fn format<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        flash.erase(self.flag)
    }

    fn load<F: Flash<W>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        if reads_ones(&flash.read(self.flag, 0)?) {
            return Ok(None);
        }
        let ghost row = flash@[self.marks as int];
        let mut done = 0;
        while done < self.steps
            invariant
                flash.run().after(old(flash).run(), true),
                flash.run().erases == old(flash).run().erases,
                flash@ == old(flash)@,
                Marks::<W>::fits(self, flash@),
                !is_ones(flash@[self.flag as int][0].data),
                row == flash@[self.marks as int],
                done <= self.steps,
                forall|u: int| 0 <= u < done ==> !is_ones((#[trigger] row[u]).data),
            decreases self.steps - done,
        {
            if reads_ones(&flash.read(self.marks, done)?) {
                proof {
                    count_marks(row, 0, done as int, self.steps as int);
                }
                return Ok(Some(done));
            }
            done += 1;
        }
        proof {
            count_marks(row, 0, done as int, self.steps as int);
        }
        Ok(None)
    }

    fn request<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        // If the flag is set, all marks are. If it is not, the marks can hold anything, and an erase
        // that was cut may have left the flag as it is. So it is erased as well, but after the marks.
        let is_set = !reads_ones(&flash.read(self.flag, 0)?);
        if is_set {
            flash.erase(self.flag)?;
        }
        flash.erase(self.marks)?;
        proof {
            count_marks(flash@[self.marks as int], 0, 0, self.steps as int);
        }
        if !is_set {
            flash.erase(self.flag)?;
        }
        let asked = flash.program(self.flag, 0, &zeros());
        proof {
            not_both(flash@[self.flag as int][0].data);
        }
        asked
    }

    fn resume<F: Flash<W>>(&self, _flash: &mut F, _done: u32) -> Result<(), F::Error> {
        Ok(())
    }

    fn advance<F: Flash<W>>(&self, flash: &mut F, _pen: (), done: u32) -> Result<(), F::Error> {
        proof {
            counted_marks(flash@[self.marks as int], 0, self.steps as int);
        }
        let marked = flash.program(self.marks, done, &zeros());
        proof {
            let row = flash@[self.marks as int];
            not_both(row[done as int].data);
            let free = if is_ones(row[done as int].data) {
                done as int
            } else {
                done + 1
            };
            count_marks(row, 0, free, self.steps as int);
        }
        marked
    }
}

} // verus!
