//! How the progress of a swap is kept in flash.
//!
//! The swap is proved once, against the trait `Marks`. Each layout is then proved to implement the
//! trait under its contract. A layout never sees the images, and the swap never sees a mark.
use crate::flash::Flash;
use crate::prelude::*;

mod flag_and_marks;
mod rotating_records;
mod two_logs;
pub(crate) mod units;

pub use flag_and_marks::FlagAndMarks;
pub use rotating_records::RotatingRecords;
pub use two_logs::TwoLogs;

verus! {

/// The progress of a job with a fixed number of steps, kept in sectors of its own.
pub trait Marks<const W: usize>: Sized {
    /// What the code remembers in RAM between two marks.
    type Pen;

    /// The number of steps of the job.
    spec fn steps(&self) -> int;

    /// The sectors that hold the marks. Nothing else changes, and nothing else matters.
    spec fn sectors(&self) -> Set<int>;

    /// The sectors exist, are different from each other and large enough.
    spec fn fits(&self, m: Memory<W>) -> bool;

    /// The contracts under which this layout is proved.
    spec fn holds_under(&self, contract: Contract) -> bool;

    /// What this layout needs of its marks, and what it leaves behind, with or without a cut.
    spec fn legible(&self, m: Memory<W>) -> bool;

    /// The job that is due, as the marks say it. `None`: there is none. `Some(k)`: `k` steps of it are
    /// done.
    spec fn job(&self, m: Memory<W>) -> Option<int>;

    /// What the code remembers agrees with the flash.
    spec fn in_hand(&self, pen: Self::Pen, m: Memory<W>) -> bool;

    /// The price in erases of mark sectors: to format them, to request a job, to resume it after a
    /// power-on, and for each mark.
    spec fn format_cost(&self) -> nat;

    spec fn request_cost(&self) -> nat;

    spec fn resume_cost(&self) -> nat;

    spec fn mark_cost(&self) -> nat;

    proof fn in_range(&self, m: Memory<W>)
        requires
            self.fits(m),
        ensures
            forall|s: int| #[trigger] self.sectors().contains(s) ==> 0 <= s < m.len(),
            self.job(m) matches Some(k) ==> 0 <= k < self.steps(),
    ;

    proof fn own_sectors_are_enough(&self, m1: Memory<W>, m2: Memory<W>)
        requires
            self.fits(m1),
            m1.len() == m2.len(),
            forall|s: int| self.sectors().contains(s) ==> #[trigger] m1[s] == m2[s],
        ensures
            self.fits(m2),
            self.legible(m1) == self.legible(m2),
            self.job(m1) == self.job(m2),
            forall|pen: Self::Pen| self.in_hand(pen, m1) == #[trigger] self.in_hand(pen, m2),
    ;

    /// Whether the layout fits a flash of this shape.
    fn fits_in(&self, sectors: u32, units: u32) -> (r: bool)
        ensures
            forall|m: Memory<W>| shaped(m, sectors, units) ==> r == #[trigger] self.fits(m),
    ;

    /// Whether the marks stay clear of the `len` sectors from `first` on.
    fn avoid(&self, first: u32, len: u32) -> (r: bool)
        ensures
            r <==> forall|s: int|
                first <= s < first + len ==> !(#[trigger] self.sectors().contains(s)),
    ;

    /// Prepares the marks once, before the first use. Afterwards there is nothing to do.
    fn format<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            only_changed_in(old(flash)@, final(flash)@, self.sectors()),
            self.fits(final(flash)@),
            final(flash).run().erases <= old(flash).run().erases + self.format_cost(),
            r is Ok ==> self.legible(final(flash)@) && self.job(final(flash)@) is None,
    ;

    /// Reads the marks.
    fn load<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<Option<u32>, F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
            self.legible(old(flash)@),
        ensures
            final(flash)@ == old(flash)@,
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases == old(flash).run().erases,
            r matches Ok(done) ==> self.job(old(flash)@) == match done {
                Some(k) => Some(k as int),
                None => None,
            },
    ;

    /// Records that a job is due. If this is cut, the job is due or it is not.
    fn request<F: Flash<W>>(&self, flash: &mut F) -> (r: Result<(), F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
            self.legible(old(flash)@),
            self.holds_under(old(flash).run().contract),
            self.job(old(flash)@) is None,
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + self.request_cost(),
            only_changed_in(old(flash)@, final(flash)@, self.sectors()),
            self.fits(final(flash)@),
            self.legible(final(flash)@),
            ({
                ||| self.job(final(flash)@) == Some(0int)
                ||| r is Err && self.job(final(flash)@) is None
            }),
    ;

    /// Gets ready to write marks after a power-on. The marks go on saying the same.
    fn resume<F: Flash<W>>(&self, flash: &mut F, done: u32) -> (r: Result<Self::Pen, F::Error>)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
            self.legible(old(flash)@),
            self.holds_under(old(flash).run().contract),
            self.job(old(flash)@) == Some(done as int),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + self.resume_cost(),
            only_changed_in(old(flash)@, final(flash)@, self.sectors()),
            self.fits(final(flash)@),
            self.legible(final(flash)@),
            self.job(final(flash)@) == Some(done as int),
            r matches Ok(pen) ==> self.in_hand(pen, final(flash)@),
    ;

    /// Records that one more step is done. If this is cut, the marks say `done` or `done + 1`.
    fn advance<F: Flash<W>>(&self, flash: &mut F, pen: Self::Pen, done: u32) -> (r: Result<
        Self::Pen,
        F::Error,
    >)
        requires
            old(flash).run().on,
            self.fits(old(flash)@),
            self.legible(old(flash)@),
            self.holds_under(old(flash).run().contract),
            self.job(old(flash)@) == Some(done as int),
            self.in_hand(pen, old(flash)@),
        ensures
            final(flash).run().after(old(flash).run(), r is Ok),
            final(flash).run().erases <= old(flash).run().erases + self.mark_cost(),
            only_changed_in(old(flash)@, final(flash)@, self.sectors()),
            self.fits(final(flash)@),
            self.legible(final(flash)@),
            ({
                ||| self.job(final(flash)@) == due(done + 1, self.steps())
                ||| r is Err && self.job(final(flash)@) == Some(done as int)
            }),
            r matches Ok(pen) ==> self.in_hand(pen, final(flash)@),
    ;
}

/// What marks say after `k` of `steps` steps: go on, or nothing to do any more.
pub open spec fn due(k: int, steps: int) -> Option<int> {
    if k < steps {
        Some(k)
    } else {
        None
    }
}

/// A flash with `sectors` sectors of `units` units each.
pub open spec fn shaped<const W: usize>(m: Memory<W>, sectors: u32, units: u32) -> bool {
    &&& m.len() == sectors
    &&& forall|s: int| 0 <= s < m.len() ==> (#[trigger] m[s]).len() == units
}

fn outside(sector: u32, first: u32, len: u32) -> (r: bool)
    ensures
        r == !(first <= sector < first + len),
{
    sector < first || sector - first >= len
}

/// Only sectors from this set have changed.
pub open spec fn only_changed_in<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    sectors: Set<int>,
) -> bool {
    &&& after.len() == before.len()
    &&& forall|s: int|
        0 <= s < before.len() && !sectors.contains(s) ==> #[trigger] after[s] == before[s]
}

} // verus!
