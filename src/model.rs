//! What a power cut can leave behind in flash. This module exists only for the prover.
//!
//! Everything in this file and in `flash.rs` is trusted: the proofs are about these definitions,
//! and nobody but the reader can say whether a real part behaves like this.
#![verus::trusted]

use vstd::prelude::*;

verus! {

/// What has happened to a unit since the last complete erase of its sector. The code cannot see this. A
/// unit that was cut can look as if nothing had happened.
#[derive(Clone, Copy)]
pub enum Past {
    /// Nothing.
    Erased,
    /// A program step on it got through.
    Programmed,
    /// A program step on it was cut.
    CutInProgram,
    /// The erase of its sector was cut.
    CutInErase,
}

/// One write unit of `W` bytes, which is what one program step writes.
pub struct Unit<const W: usize> {
    /// What a read returns.
    pub data: [u8; W],
    pub past: Past,
}

pub type Sector<const W: usize> = Seq<Unit<W>>;

pub type Memory<const W: usize> = Seq<Sector<W>>;

/// The unit reads as erased.
pub open spec fn is_ones<const W: usize>(data: [u8; W]) -> bool {
    forall|i: int| 0 <= i < W ==> #[trigger] data[i] == 0xff
}

pub open spec fn is_zeros<const W: usize>(data: [u8; W]) -> bool {
    forall|i: int| 0 <= i < W ==> #[trigger] data[i] == 0
}

/// What a flash part promises about a second program step on the same unit.
///
/// Common to both: a unit can be programmed once after an erase, whatever a cut leaves behind reads the
/// same every time until the next erase or program step, and a cut changes nothing else.
pub enum Contract {
    /// C1. A unit in which a program step was cut can be set to all zeros if it still reads as erased.
    /// Nothing is said about zeros after an erase that was cut, or over a unit that was programmed with
    /// ones.
    ZeroRetry,
    /// C2. There is no second attempt, not even with zeros.
    OneAttempt,
}

impl Contract {
    /// Whether the code may start to program `data` into `unit`.
    pub open spec fn allows<const W: usize>(self, unit: Unit<W>, data: [u8; W]) -> bool {
        ||| unit.past is Erased
        ||| self is ZeroRetry && unit.past is CutInProgram && is_ones(unit.data) && is_zeros(data)
    }
}

/// At most sector `s` has changed.
pub open spec fn only_sector_changed<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    s: int,
) -> bool {
    &&& after.len() == before.len()
    &&& after[s].len() == before[s].len()
    &&& forall|t: int| 0 <= t < before.len() && t != s ==> #[trigger] after[t] == before[t]
}

/// At most unit `u` of sector `s` has changed.
pub open spec fn only_unit_changed<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    s: int,
    u: int,
) -> bool {
    &&& only_sector_changed(before, after, s)
    &&& forall|v: int| 0 <= v < before[s].len() && v != u ==> #[trigger] after[s][v] == before[s][v]
}

/// The erase of sector `s` is complete.
pub open spec fn erased<const W: usize>(before: Memory<W>, s: int, after: Memory<W>) -> bool {
    &&& only_sector_changed(before, after, s)
    &&& forall|u: int|
        0 <= u < after[s].len() ==> is_ones((#[trigger] after[s][u]).data)
            && after[s][u].past is Erased
}

/// The power was cut during the erase of sector `s`. Every unit of it can hold anything, also
/// ones, the old data, or data that nobody has ever written.
pub open spec fn cut_in_erase<const W: usize>(before: Memory<W>, s: int, after: Memory<W>) -> bool {
    &&& only_sector_changed(before, after, s)
    &&& forall|u: int| 0 <= u < after[s].len() ==> (#[trigger] after[s][u]).past is CutInErase
}

/// The program step on unit `u` of sector `s` is complete.
pub open spec fn programmed<const W: usize>(
    before: Memory<W>,
    s: int,
    u: int,
    data: [u8; W],
    after: Memory<W>,
) -> bool {
    &&& only_unit_changed(before, after, s, u)
    &&& after[s][u] == Unit { data, past: Past::Programmed }
}

/// The power was cut during the program step on unit `u` of sector `s`. The unit can hold
/// anything. It can also look finished or untouched.
pub open spec fn cut_in_program<const W: usize>(
    before: Memory<W>,
    s: int,
    u: int,
    after: Memory<W>,
) -> bool {
    &&& only_unit_changed(before, after, s, u)
    &&& after[s][u].past is CutInProgram
}

/// What the proofs keep track of beside the contents of the flash.
pub struct Run {
    /// What this part promises.
    pub contract: Contract,
    /// Whether the flash can be used. An operation that is cut or fails ends the run.
    pub on: bool,
    /// How many more runs will end early. This only says that the number is finite.
    pub cuts_left: nat,
    /// How often the code has called `erase` so far.
    pub erases: nat,
}

impl Run {
    /// The run goes on after an operation that succeeds and ends with one that does not. That was one cut.
    pub open spec fn after(self, before: Run, ok: bool) -> bool {
        &&& self.contract == before.contract
        &&& self.on == ok
        &&& if ok {
            self.cuts_left == before.cuts_left
        } else {
            self.cuts_left + 1 == before.cuts_left
        }
    }
}

/// What a reader finds in a sector.
pub open spec fn content<const W: usize>(sector: Sector<W>) -> Seq<[u8; W]> {
    Seq::new(sector.len(), |u: int| sector[u].data)
}

/// The `n` sectors from `first` on, as a reader finds them.
pub open spec fn image<const W: usize>(m: Memory<W>, first: u32, n: u32) -> Seq<Seq<[u8; W]>> {
    Seq::new(n as nat, |i: int| content(m[first + i]))
}

/// All sectors but these are as they were.
pub open spec fn untouched_but<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    sectors: Seq<int>,
) -> bool {
    forall|s: int|
        0 <= s < before.len() && !sectors.contains(s) ==> #[trigger] after[s] == before[s]
}

/// At most the sectors of the image that starts at sector `a` have changed.
pub open spec fn only_image_changed<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    a: u32,
    n: u32,
) -> bool {
    &&& after.len() == before.len()
    &&& forall|s: int| 0 <= s < before.len() ==> (#[trigger] after[s]).len() == before[s].len()
    &&& forall|s: int|
        0 <= s < before.len() && !(a <= s < a + n) ==> #[trigger] after[s] == before[s]
}

/// The images that start at sectors `a` and `b` have changed places, bit for bit.
pub open spec fn exchanged<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    a: u32,
    b: u32,
    n: u32,
) -> bool {
    &&& after.len() == before.len()
    &&& image(after, a, n) == image(before, b, n)
    &&& image(after, b, n) == image(before, a, n)
}

/// The images that start at sectors `a` and `b` are where they were, bit for bit.
pub open spec fn in_place<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    a: u32,
    b: u32,
    n: u32,
) -> bool {
    &&& after.len() == before.len()
    &&& image(after, a, n) == image(before, a, n)
    &&& image(after, b, n) == image(before, b, n)
}

} // verus!
