//! Any code that keeps the progress of a job in flash and decides from these marks alone.
//!
//! This is what the theorems about steady reads are about, so everything here is trusted. The
//! model knows nothing of sectors, encodings or repairs. It only says what a boot can read, what a
//! power cut can leave behind, and when the next boot goes wrong.
#![verus::trusted]

use vstd::prelude::*;

verus! {

/// An operation on the marks. An erase touches every unit of a sector, a program step touches one.
pub struct Op<X> {
    pub touches: Set<int>,
    /// What the touched units hold when the operation is complete.
    pub leaves: spec_fn(int) -> X,
}

/// What a boot does as long as the power stays on. It works through the job, from step `first` to
/// the last one, with any operations on the marks before each step and after the last one.
pub struct Plan<X> {
    /// Steps are numbered from 1. After the last step nothing is left to do, and this number is
    /// one higher than that of the last step.
    pub first: int,
    /// The operations on the marks right before step `k`.
    pub before: spec_fn(int) -> Seq<Op<X>>,
}

/// Code that decides from the marks alone. It may read a unit as often as it likes. That does not
/// help, because a unit can show the same thing again and again.
pub type Code<X> = spec_fn(Seq<X>) -> Plan<X>;

/// How things really are. The code cannot see this.
pub struct World<X> {
    pub marks: Seq<X>,
    /// The units that were being erased or programmed when the power was cut.
    pub shaky: Set<int>,
    /// How many steps of the job are complete.
    pub done: int,
    /// Whether the next step has begun. It destroys what the last complete one would need to be
    /// repeated.
    pub begun: bool,
}

/// The moment of a power cut.
pub enum Moment {
    /// In operation number `i` of the boot, which comes right before step `k`.
    Op { i: int, k: int },
    /// In step `k`.
    Step { k: int },
}

/// One boot that was cut.
pub struct Cut<X> {
    /// What the code read.
    pub read: Seq<X>,
    pub at: Moment,
    /// What the cut left in the units that the operation was touching.
    pub left: spec_fn(int) -> X,
}

impl<X> Plan<X> {
    /// All operations of the boot that come before step `k`.
    pub open spec fn ops_until(self, k: int) -> Seq<Op<X>>
        decreases k - self.first + 1,
    {
        if k < self.first {
            Seq::empty()
        } else {
            self.ops_until(k - 1) + (self.before)(k)
        }
    }

    /// The boot can be cut at this moment.
    pub open spec fn reaches(self, at: Moment, steps: int) -> bool {
        match at {
            Moment::Op { i, k } => {
                &&& self.first <= k <= steps + 1
                &&& self.ops_until(k - 1).len() <= i < self.ops_until(k).len()
            },
            Moment::Step { k } => self.first <= k <= steps,
        }
    }
}

/// Whatever the code reads, it touches only units that exist.
pub open spec fn stays_inside<X>(code: Code<X>, units: nat) -> bool {
    forall|read: Seq<X>, k: int, i: int, u: int|
        0 <= i < (code(read).before)(k).len() && #[trigger] (code(read).before)(
            k,
        )[i].touches.contains(u) ==> 0 <= u < units
}

/// What a boot can read. If reads are not steady, a shaky unit gives anything.
pub open spec fn can_read<X>(w: World<X>, read: Seq<X>, steady: bool) -> bool {
    &&& read.len() == w.marks.len()
    &&& forall|u: int|
        0 <= u < read.len() && (steady || !w.shaky.contains(u)) ==> #[trigger] read[u] == w.marks[u]
}

/// The boot starts with the step that is due, or repeats the last complete one if that is still
/// possible. Any other step damages an image.
pub open spec fn is_right<X>(w: World<X>, plan: Plan<X>) -> bool {
    plan.first == w.done + 1 || (plan.first == w.done && !w.begun)
}

/// The marks after the first `i` operations.
pub open spec fn marks_after<X>(marks: Seq<X>, ops: Seq<Op<X>>, i: int) -> Seq<X>
    decreases i,
{
    if i <= 0 {
        marks
    } else {
        let op = ops[i - 1];
        let before = marks_after(marks, ops, i - 1);
        Seq::new(
            marks.len(),
            |u: int|
                if op.touches.contains(u) {
                    (op.leaves)(u)
                } else {
                    before[u]
                },
        )
    }
}

/// All units that the first `i` operations touch.
pub open spec fn touched<X>(ops: Seq<Op<X>>, i: int) -> Set<int>
    decreases i,
{
    if i <= 0 {
        Set::empty()
    } else {
        touched(ops, i - 1).union(ops[i - 1].touches)
    }
}

/// How things are after a boot that was cut. A unit is shaky if the cut has hit it, or if it was
/// shaky before and no complete operation has touched it since.
pub open spec fn after_cut<X>(code: Code<X>, w: World<X>, cut: Cut<X>) -> World<X> {
    let plan = code(cut.read);
    match cut.at {
        Moment::Op { i, k } => {
            let ops = plan.ops_until(k);
            let marks = marks_after(w.marks, ops, i);
            let hit = ops[i].touches;
            World {
                marks: Seq::new(
                    marks.len(),
                    |u: int|
                        if hit.contains(u) {
                            (cut.left)(u)
                        } else {
                            marks[u]
                        },
                ),
                shaky: w.shaky.difference(touched(ops, i)).union(hit),
                done: if k == plan.first {
                    w.done
                } else {
                    k - 1
                },
                begun: k == plan.first && w.begun,
            }
        },
        Moment::Step { k } => {
            let ops = plan.ops_until(k);
            let all = ops.len() as int;
            World {
                marks: marks_after(w.marks, ops, all),
                shaky: w.shaky.difference(touched(ops, all)),
                done: k - 1,
                begun: true,
            }
        },
    }
}

/// How things are after any number of boots that were cut.
pub open spec fn after_cuts<X>(code: Code<X>, start: World<X>, cuts: Seq<Cut<X>>) -> World<X>
    decreases cuts.len(),
{
    if cuts.len() == 0 {
        start
    } else {
        after_cut(code, after_cuts(code, start, cuts.drop_last()), cuts.last())
    }
}

/// Each boot read what it could read, and was cut at a moment that it could reach.
pub open spec fn can_happen<X>(
    code: Code<X>,
    start: World<X>,
    steps: int,
    cuts: Seq<Cut<X>>,
    steady: bool,
) -> bool
    decreases cuts.len(),
{
    cuts.len() == 0 || {
        let cut = cuts.last();
        &&& can_happen(code, start, steps, cuts.drop_last(), steady)
        &&& can_read(after_cuts(code, start, cuts.drop_last()), cut.read, steady)
        &&& code(cut.read).reaches(cut.at, steps)
    }
}

/// After any finite number of cuts, whatever the next boot reads, it starts with a right step.
pub open spec fn is_safe<X>(code: Code<X>, start: World<X>, steps: int, steady: bool) -> bool {
    forall|cuts: Seq<Cut<X>>, read: Seq<X>| #[trigger]
        can_happen(code, start, steps, cuts, steady) && #[trigger] can_read(
            after_cuts(code, start, cuts),
            read,
            steady,
        ) ==> is_right(after_cuts(code, start, cuts), code(read))
}

} // verus!
