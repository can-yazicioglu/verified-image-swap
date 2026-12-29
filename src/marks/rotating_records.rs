//! L2: three records in three sectors, written in turn.
use super::units::*;
use super::*;

verus! {

/// A record is a number: 0 when there is nothing to do, `k + 1` when a job is due and `k` steps are
/// done. After the last step the numbers start again at 0. Each record goes to the next sector,
/// which is erased first. So at any time at most one of the three is damaged, and the other two
/// follow one another. That tells which one is the newest, whatever the damaged one holds.
///
/// No unit is ever programmed twice without an erase, so C2 is enough. The price is one erase for
/// every step.
pub struct RotatingRecords {
    pub records: [u32; 3],
    pub steps: u32,
}

/// The newest record: where it is and what it says.
pub struct Newest {
    pub at: usize,
    pub number: u32,
}

impl RotatingRecords {
    /// The number after `number`. The last one is followed by 0.
    pub open spec fn next(&self, number: int) -> int {
        if number == self.steps {
            0
        } else {
            number + 1
        }
    }

    /// The number in record `j`. The records are numbered in a circle.
    pub open spec fn record<const W: usize>(&self, m: Memory<W>, j: int) -> int {
        number(m[self.records[j % 3] as int][0].data)
    }

    /// Record `j` follows the one before it, and the one after it does not follow record `j`.
    #[verifier::opaque]
    pub open spec fn is_newest<const W: usize>(&self, m: Memory<W>, j: int) -> bool {
        &&& self.record(m, j + 2) <= self.steps
        &&& self.record(m, j) == self.next(self.record(m, j + 2))
        &&& self.record(m, j + 1) != self.next(self.record(m, j))
    }

    pub open spec fn newest<const W: usize>(&self, m: Memory<W>) -> int {
        if self.is_newest(m, 0) {
            0
        } else if self.is_newest(m, 1) {
            1
        } else {
            2
        }
    }

    /// Whatever the sector after the newest record holds, exactly one record is the newest.
    proof fn next_sector_is_free<const W: usize>(&self, before: Memory<W>, after: Memory<W>)
        requires
            Marks::<W>::fits(self, before),
            Marks::<W>::legible(self, before),
            only_sector_changed(before, after, self.records[(self.newest(before) + 1) % 3] as int),
        ensures
            Marks::<W>::fits(self, after),
            Marks::<W>::legible(self, after),
            only_changed_in(before, after, Marks::<W>::sectors(self)),
            ({
                let at = self.newest(before);
                let number = self.record(before, at);
                if self.record(after, at + 1) == self.next(number) {
                    self.newest(after) == (at + 1) % 3
                } else {
                    self.newest(after) == at && self.record(after, at) == number
                }
            }),
    {
        reveal(RotatingRecords::is_newest);
        let at = self.newest(before);
        assert(at == 0 || at == 1 || at == 2);
        assert(self.record(before, 3) == self.record(before, 0));
        assert(self.record(before, 4) == self.record(before, 1));
        assert(self.record(after, 3) == self.record(after, 0));
        assert(self.record(after, 4) == self.record(after, 1));
    }

    fn follows(&self, x: u32, y: u32) -> (r: bool)
        ensures
            r == (x <= self.steps && y == self.next(x as int)),
    {
        if x < self.steps {
            y == x + 1
        } else {
            x == self.steps && y == 0
        }
    }

    fn find_newest<const W: usize, F: Flash<W>>(&self, flash: &mut F) -> (r: Result<
        Newest,
        F::Error,
    >)
        requires
            old(flash).run().on,
            Marks::<W>::fits(self, old(flash)@),
            Marks::<W>::legible(self, old(flash)@),
        ensures
            final(flash)@ == old(flash)@,
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases == old(flash).run().erases,
            r matches Ok(newest) ==> Marks::<W>::in_hand(self, newest, final(flash)@),
    {
        proof {
            reveal(RotatingRecords::is_newest);
        }
        let x = read_number(&flash.read(self.records[0], 0)?);
        let y = read_number(&flash.read(self.records[1], 0)?);
        let z = read_number(&flash.read(self.records[2], 0)?);
        if self.follows(z, x) && !self.follows(x, y) {
            Ok(Newest { at: 0, number: x })
        } else if self.follows(x, y) && !self.follows(y, z) {
            Ok(Newest { at: 1, number: y })
        } else if z <= self.steps {
            Ok(Newest { at: 2, number: z })
        } else {
            // After a complete `format` only unsteady reads can lead to this place. Nothing is due
            // then, so that garbage is never taken for a number of steps.
            Ok(Newest { at: 2, number: 0 })
        }
    }

    /// Writes the record that follows the newest one.
    fn write_next<const W: usize, F: Flash<W>>(&self, flash: &mut F, newest: Newest) -> (r: Result<
        Newest,
        F::Error,
    >)
        requires
            old(flash).run().on,
            Marks::<W>::fits(self, old(flash)@),
            Marks::<W>::legible(self, old(flash)@),
            Marks::<W>::in_hand(self, newest, old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + 1,
            only_changed_in(old(flash)@, final(flash)@, Marks::<W>::sectors(self)),
            Marks::<W>::fits(self, final(flash)@),
            Marks::<W>::legible(self, final(flash)@),
            ({
                let was = newest.number as int;
                let is = self.record(final(flash)@, self.newest(final(flash)@));
                is == self.next(was) || (r is Err && is == was)
            }),
            r matches Ok(newest) ==> Marks::<W>::in_hand(self, newest, final(flash)@),
    {
        let at = (newest.at + 1) % 3;
        let number = if newest.number == self.steps {
            0
        } else {
            newest.number + 1
        };
        let sector = self.records[at];
        let record = write_number(number);
        let erased = flash.erase(sector);
        proof {
            self.next_sector_is_free(old(flash)@, flash@);
        }
        erased?;
        let written = flash.program(sector, 0, &record);
        proof {
            self.next_sector_is_free(old(flash)@, flash@);
        }
        written?;
        Ok(Newest { at, number })
    }
}

impl<const W: usize> Marks<W> for RotatingRecords {
    type Pen = Newest;

    open spec fn steps(&self) -> int {
        self.steps as int
    }

    open spec fn sectors(&self) -> Set<int> {
        set![self.records[0] as int, self.records[1] as int, self.records[2] as int]
    }

    // With two steps the oldest record would follow the newest one, so three is the least.
    open spec fn fits(&self, m: Memory<W>) -> bool {
        &&& W >= 4
        &&& self.steps >= 3
        &&& self.records[0] != self.records[1]
        &&& self.records[0] != self.records[2]
        &&& self.records[1] != self.records[2]
        &&& self.records[0] < m.len() && m[self.records[0] as int].len() >= 1
        &&& self.records[1] < m.len() && m[self.records[1] as int].len() >= 1
        &&& self.records[2] < m.len() && m[self.records[2] as int].len() >= 1
    }

    open spec fn holds_under(&self, contract: Contract) -> bool {
        true
    }

    open spec fn legible(&self, m: Memory<W>) -> bool {
        self.is_newest(m, self.newest(m))
    }

    open spec fn job(&self, m: Memory<W>) -> Option<int> {
        let number = self.record(m, self.newest(m));
        if number == 0 {
            None
        } else {
            due(number - 1, self.steps as int)
        }
    }

    open spec fn in_hand(&self, pen: Newest, m: Memory<W>) -> bool {
        &&& pen.at == self.newest(m)
        &&& pen.number == self.record(m, pen.at as int)
        &&& pen.number <= self.steps
    }

    open spec fn format_cost(&self) -> nat {
        3
    }

    open spec fn request_cost(&self) -> nat {
        1
    }

    open spec fn resume_cost(&self) -> nat {
        0
    }

    open spec fn mark_cost(&self) -> nat {
        1
    }

    proof fn in_range(&self, m: Memory<W>) {
    }

    proof fn own_sectors_are_enough(&self, m1: Memory<W>, m2: Memory<W>) {
        reveal(RotatingRecords::is_newest);
        assert(Marks::<W>::sectors(self).contains(self.records[0] as int));
        assert(Marks::<W>::sectors(self).contains(self.records[1] as int));
        assert(Marks::<W>::sectors(self).contains(self.records[2] as int));
    }

    fn fits_in(&self, sectors: u32, units: u32) -> bool {
        let [x, y, z] = self.records;
        W >= 4 && self.steps >= 3 && units >= 1 && x != y && x != z && y != z && x < sectors && y
            < sectors && z < sectors
    }

    fn avoid(&self, first: u32, len: u32) -> bool {
        proof {
            assert(Marks::<W>::sectors(self).contains(self.records[0] as int));
            assert(Marks::<W>::sectors(self).contains(self.records[1] as int));
            assert(Marks::<W>::sectors(self).contains(self.records[2] as int));
        }
        let [x, y, z] = self.records;
        outside(x, first, len) && outside(y, first, len) && outside(z, first, len)
    }

    fn format<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        flash.erase(self.records[0])?;
        flash.erase(self.records[1])?;
        flash.erase(self.records[2])?;
        flash.program(self.records[2], 0, &write_number(self.steps))?;
        flash.program(self.records[0], 0, &write_number(0))?;
        proof {
            reveal(RotatingRecords::is_newest);
            assert(self.record(flash@, 2) == self.steps);
            assert(self.record(flash@, 0) == 0);
        }
        Ok(())
    }

    fn load<F: Flash<W>>(&self, flash: &mut F) -> Result<Option<u32>, F::Error> {
        let newest = self.find_newest(flash)?;
        if newest.number == 0 {
            Ok(None)
        } else {
            Ok(Some(newest.number - 1))
        }
    }

    fn request<F: Flash<W>>(&self, flash: &mut F) -> Result<(), F::Error> {
        let newest = self.find_newest(flash)?;
        self.write_next(flash, newest)?;
        Ok(())
    }

    fn resume<F: Flash<W>>(&self, flash: &mut F, _done: u32) -> Result<Newest, F::Error> {
        self.find_newest(flash)
    }

    fn advance<F: Flash<W>>(&self, flash: &mut F, pen: Newest, _done: u32) -> Result<
        Newest,
        F::Error,
    > {
        self.write_next(flash, pen)
    }
}

} // verus!
