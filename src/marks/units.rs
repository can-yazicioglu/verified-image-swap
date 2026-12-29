//! How a single unit is read and written: ones, zeros, numbers and rows of marks.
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

pub fn reads_zeros<const W: usize>(data: &[u8; W]) -> (r: bool)
    ensures
        r == is_zeros(*data),
{
    let mut i = 0;
    while i < W
        invariant
            i <= W,
            forall|j: int| 0 <= j < i ==> data[j] == 0,
        decreases W - i,
    {
        if data[i] != 0 {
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
    all(0)
}

fn all<T: Copy, const W: usize>(value: T) -> (data: [T; W])
    ensures
        forall|i: int| 0 <= i < W ==> #[trigger] data[i] == value,
{
    [value;W]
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

/// The number in the first four bytes of a unit, lowest byte first.
pub open spec fn number<const W: usize>(data: [u8; W]) -> int {
    data[0] + 256 * (data[1] + 256 * (data[2] + 256 * data[3]))
}

pub fn read_number<const W: usize>(data: &[u8; W]) -> (v: u32)
    requires
        W >= 4,
    ensures
        v == number(*data),
{
    data[0] as u32 + 256 * (data[1] as u32 + 256 * (data[2] as u32 + 256 * data[3] as u32))
}

pub fn write_number<const W: usize>(v: u32) -> (data: [u8; W])
    requires
        W >= 4,
    ensures
        number(data) == v,
{
    let mut data = [0;W];
    data[0] = (v % 256) as u8;
    data[1] = (v / 256 % 256) as u8;
    data[2] = (v / 256 / 256 % 256) as u8;
    data[3] = (v / 256 / 256 / 256) as u8;
    data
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
