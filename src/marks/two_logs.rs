//! L3: two logs, and a pointer that says which of them counts.
use super::units::*;
use super::*;

verus! {

/// A log starts with a number, its *base*: how many steps were done when the log was opened. Each
/// unit after it is a mark for one more step.
///
/// After a power-on the code cannot know which units of a log were started before a cut, because
/// such a unit can look untouched. So it never writes on. It erases the log that does not count,
/// writes the progress into it, and then turns the pointer. While the pointer is being erased
/// and written it can read as anything, but both logs are complete then and either answer is right.
///
/// Every program step goes to a unit that this very run has erased, so C2 is enough. The price is
/// two erases for each run that has work to do, however many steps it makes, if a log has room for
/// all of them.
pub struct TwoLogs {
    pub logs: [u32; 2],
    /// Reads zeros: log 1 counts. Reads anything else: log 0 counts.
    pub pointer: u32,
    pub steps: u32,
    pub units: u32,
}

/// The log that is being written, and its next free unit.
pub struct Pen {
    pub log: usize,
    pub free: u32,
}

impl TwoLogs {
    pub open spec fn current<const W: usize>(&self, m: Memory<W>) -> int {
        if is_zeros(m[self.pointer as int][0].data) {
            1
        } else {
            0
        }
    }

    /// What a log says. A base that is no possible progress says that there is nothing to do.
    pub open spec fn said_by<const W: usize>(&self, log: Sector<W>) -> Option<int> {
        let base = number(log[0].data);
        if base > self.steps {
            None
        } else {
            due(base + marks_set(log, 1, self.units as int), self.steps as int)
        }
    }

    /// The sector of a log. Written like this, no check of the index is left in the binary.
    fn sector(&self, log: usize) -> (r: u32)
        requires
            log < 2,
        ensures
            r == self.logs[log as int],
    {
        if log == 0 {
            self.logs[0]
        } else {
            self.logs[1]
        }
    }

    fn find_current<const W: usize, F: Flash<W>>(&self, flash: &mut F) -> (r: Result<
        usize,
        F::Error,
    >)
        requires
            old(flash).run().on,
            Marks::<W>::fits(self, old(flash)@),
        ensures
            final(flash)@ == old(flash)@,
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases == old(flash).run().erases,
            r matches Ok(log) ==> log == self.current(old(flash)@),
    {
        if reads_zeros(&flash.read(self.pointer, 0)?) {
            Ok(1)
        } else {
            Ok(0)
        }
    }

    /// Opens the other log with `done` steps and turns the pointer to it.
    fn open_other<const W: usize, F: Flash<W>>(
        &self,
        flash: &mut F,
        current: usize,
        done: u32,
    ) -> (r: Result<Pen, F::Error>)
        requires
            old(flash).run().on,
            Marks::<W>::fits(self, old(flash)@),
            current == self.current(old(flash)@),
            done <= self.steps,
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + 2,
            only_changed_in(old(flash)@, final(flash)@, Marks::<W>::sectors(self)),
            Marks::<W>::fits(self, final(flash)@),
            ({
                let said = Marks::<W>::job(self, final(flash)@);
                ||| said == due(done as int, self.steps as int)
                ||| r is Err && said == Marks::<W>::job(self, old(flash)@)
            }),
            r matches Ok(pen) ==> Marks::<W>::in_hand(self, pen, final(flash)@),
    {
        let other = 1 - current;
        let log = self.sector(other);
        flash.erase(log)?;
        flash.program(log, 0, &write_number(done))?;
        proof {
            count_marks(flash@[log as int], 1, 1, self.units as int);
            // From here on both logs give a right answer, and only the pointer changes.
            assert(self.said_by(flash@[log as int]) == due(done as int, self.steps as int));
            assert(self.said_by(flash@[self.logs[current as int] as int]) == Marks::<W>::job(
                self,
                old(flash)@,
            ));
        }
        flash.erase(self.pointer)?;
        proof {
            not_both(flash@[self.pointer as int][0].data);
        }
        if other == 1 {
            flash.program(self.pointer, 0, &zeros())?;
        }
        Ok(Pen { log: other, free: 1 })
    }

    /// From now on so many steps are done, whatever the marks said before. If this is cut, they say
    /// the same as before, or this.
    pub fn jump<const W: usize, F: Flash<W>>(&self, flash: &mut F, done: u32) -> (r: Result<
        (),
        F::Error,
    >)
        requires
            old(flash).run().on,
            Marks::<W>::fits(self, old(flash)@),
            done <= self.steps,
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + 2,
            only_changed_in(old(flash)@, final(flash)@, Marks::<W>::sectors(self)),
            Marks::<W>::fits(self, final(flash)@),
            ({
                let said = Marks::<W>::job(self, final(flash)@);
                ||| said == due(done as int, self.steps as int)
                ||| r is Err && said == Marks::<W>::job(self, old(flash)@)
            }),
    {
        let current = self.find_current(flash)?;
        self.open_other(flash, current, done)?;
        Ok(())
    }
}

impl<const W: usize> Marks<W> for TwoLogs {
    type Pen = Pen;

    open spec fn steps(&self) -> int {
        self.steps as int
    }

    open spec fn sectors(&self) -> Set<int> {
        set![self.logs[0] as int, self.logs[1] as int, self.pointer as int]
    }

    open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& W >= 4
        &&& self.steps >= 1
        &&& self.units >= 2
        &&& self.logs[0] != self.logs[1]
        &&& self.logs[0] != self.pointer
        &&& self.logs[1] != self.pointer
        &&& self.logs[0] < m.len() && m[self.logs[0] as int].len() == self.units
        &&& self.logs[1] < m.len() && m[self.logs[1] as int].len() == self.units
        &&& self.pointer < m.len() && m[self.pointer as int].len() == self.units
    }

    open spec fn holds_under(&self, contract: Contract) -> bool {
        true
    }

    /// Whatever the three sectors hold, it means something.
    open spec fn legible(&self, m: Memory<W>) -> bool {
        true
    }

    open spec fn job(&self, m: Memory<W>) -> Option<int> {
        self.said_by(m[self.logs[self.current(m)] as int])
    }

    open spec fn in_hand(&self, pen: Pen, m: Memory<W>) -> bool {
        let log = m[self.logs[pen.log as int] as int];
        &&& pen.log == self.current(m)
        &&& number(log[0].data) <= self.steps
        &&& 1 <= pen.free <= self.units
        &&& forall|u: int| 1 <= u < pen.free ==> !is_ones((#[trigger] log[u]).data)
        &&& forall|u: int|
            pen.free <= u < self.units ==> is_ones((#[trigger] log[u]).data)
                && log[u].past is Erased
    }

    open spec fn format_cost(&self) -> nat {
        2
    }

    open spec fn request_cost(&self) -> nat {
        2
    }

    open spec fn resume_cost(&self) -> nat {
        2
    }

    /// A log with room for a mark per step never fills up. A shorter one is followed by the other.
    open spec fn mark_cost(&self) -> nat {
        if self.steps < self.units {
            0
        } else {
            2
        }
    }

    proof fn in_range(&self, m: Memory<W>) {
    }

    proof fn own_sectors_are_enough(&self, m1: Memory<W>, m2: Memory<W>) {
        assert(Marks::<W>::sectors(self).contains(self.logs[0] as int));
        assert(Marks::<W>::sectors(self).contains(self.logs[1] as int));
        assert(Marks::<W>::sectors(self).contains(self.pointer as int));
    }

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        let [x, y] = self.logs;
        let z = self.pointer;
        W >= 4 && self.steps >= 1 && self.units >= 2 && self.units == units && x != y && x != z && y
            != z && x < sectors && y < sectors && z < sectors
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        proof {
            assert(Marks::<W>::sectors(self).contains(self.logs[0] as int));
            assert(Marks::<W>::sectors(self).contains(self.logs[1] as int));
            assert(Marks::<W>::sectors(self).contains(self.pointer as int));
        }
        outside(self.logs[0], first, len) && outside(self.logs[1], first, len) && outside(
            self.pointer,
            first,
            len,
        )
    }

    fn format<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        // The base of an erased log is no possible progress, and an erased pointer means log 0.
        flash.erase(self.logs[0])?;
        flash.erase(self.pointer)?;
        proof {
            not_both(flash@[self.pointer as int][0].data);
        }
        Ok(())
    }

    fn load<F: Flash<W>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        let log = self.sector(self.find_current(flash)?);
        let mut done = read_number(&flash.read(log, 0)?);
        if done >= self.steps {
            return Ok(None);
        }
        let mut u = 1;
        while u < self.units
            invariant
                flash.run().after(old(flash).run(), true),
                flash.run().erases == old(flash).run().erases,
                flash@ == old(flash)@,
                Marks::<W>::fits(self, flash@),
                log == self.logs[self.current(flash@)],
                number(flash@[log as int][0].data) <= self.steps,
                1 <= u <= self.units,
                done < self.steps,
                number(flash@[log as int][0].data) + marks_set(
                    flash@[log as int],
                    1,
                    self.units as int,
                ) == done + marks_set(flash@[log as int], u as int, self.units as int),
            decreases self.units - u,
        {
            if reads_ones(&flash.read(log, u)?) {
                return Ok(Some(done));
            }
            done += 1;
            if done == self.steps {
                return Ok(None);
            }
            u += 1;
        }
        Ok(Some(done))
    }

    fn request<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        let current = self.find_current(flash)?;
        self.open_other(flash, current, 0)?;
        Ok(())
    }

    fn resume<F: Flash<W>>(&self, flash: &mut F, done: u32) -> Result<Pen, F::Error> {
        let current = self.find_current(flash)?;
        self.open_other(flash, current, done)
    }

    fn advance<F: Flash<W>>(&self, flash: &mut F, pen: Pen, done: u32) -> Result<Pen, F::Error> {
        let ghost log = self.logs[pen.log as int] as int;
        proof {
            count_marks(flash@[log], 1, pen.free as int, self.units as int);
        }
        if pen.free == self.units {
            return self.open_other(flash, pen.log, done + 1);
        }
        let marked = flash.program(self.sector(pen.log), pen.free, &zeros());
        proof {
            let mark = flash@[log][pen.free as int].data;
            not_both(mark);
            let free = if is_ones(mark) {
                pen.free as int
            } else {
                pen.free + 1
            };
            count_marks(flash@[log], 1, free, self.units as int);
        }
        marked?;
        Ok(Pen { log: pen.log, free: pen.free + 1 })
    }
}

} // verus!
