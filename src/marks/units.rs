//! How a single unit is read and written: ones, zeros and rows of marks.
use crate::prelude::*;

verus! {

pub fn reads_ones<const W: usize>(data: &[u8; W]) -> (r: bool)
    ensures
        r == is_ones(*data),
{
    let mut i = 0;
    while i < W
        invariant
            i <= W,
            forall|j: int| 0 <= j < i ==> data[j] == 0xff,
        decreases W - i,
    {
        if data[i] != 0xff {
            return false;
        }
        i += 1;
    }
    true
}

pub fn zeros<const W: usize>() -> (data: [u8; W])
    ensures
        is_zeros(data),
{
    [0;W]
}

pub proof fn not_both<const W: usize>(data: [u8; W])
    requires
        W >= 1,
    ensures
        !(is_ones(data) && is_zeros(data)),
{
    if is_ones(data) {
        assert(data[0] == 0xff);
    }
}

/// A mark counts as set when it reads anything but ones. This is how many marks from unit `from`
/// on are set before the first one that is not. The row ends before unit `to`.
pub open spec fn marks_set<const W: usize>(row: Sector<W>, from: int, to: int) -> nat
    decreases to - from,
{
    if from < to && !is_ones(row[from].data) {
        1 + marks_set(row, from + 1, to)
    } else {
        0
    }
}

/// From the marks to their number.
pub proof fn count_marks<const W: usize>(row: Sector<W>, from: int, free: int, to: int)
    requires
        from <= free <= to,
        forall|u: int| from <= u < free ==> !is_ones((#[trigger] row[u]).data),
        free < to ==> is_ones(row[free].data),
    ensures
        marks_set(row, from, to) == free - from,
    decreases free - from,
{
    if from < free {
        count_marks(row, from + 1, free, to);
    }
}

/// From their number to the marks.
pub proof fn counted_marks<const W: usize>(row: Sector<W>, from: int, to: int)
    requires
        from <= to,
    ensures
        from + marks_set(row, from, to) <= to,
        forall|u: int|
            from <= u < from + marks_set(row, from, to) ==> !is_ones((#[trigger] row[u]).data),
        from + marks_set(row, from, to) < to ==> is_ones(row[from + marks_set(row, from, to)].data),
    decreases to - from,
{
    if from < to && !is_ones(row[from].data) {
        counted_marks(row, from + 1, to);
    }
}

} // verus!
