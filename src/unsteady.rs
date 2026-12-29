//! Why no code survives unsteady reads. This module exists only for the prover, and nothing here depends
//! on the library.
//!
//! The theorems speak of any code whose calls end and that goes by nothing but what the flash shows. It
//! may write at every boot, keep as many copies as it likes, let them vote, and check what it reads. If
//! a unit that a cut has hit can show anything, and this anew at each power-on, one request and a finite
//! number of cuts are enough to bring this code to do something wrong. If it always shows the same, a
//! single unit that says which image starts is enough. It is enough as well if the unit shows its old or
//! its new content, now the one and now the other.
//!
//! The number of cuts has no limit in this. If the power never fails in more than so many power-ons in a
//! row, enough copies help even with unsteady reads.
//!
//! An erase is a step on all units of a sector here, and a program step is one on a single unit. The code
//! may write to each unit at any time, without an erase before it. The third contract, C3, allows less than
//! that, and there each read can show something else. So the first theorem holds for C3 as well. The other
//! two are about code that makes use of this freedom, so they say nothing about C3 by themselves.
use crate::calm::*;
use crate::votes::*;
use vstd::prelude::*;

verus! {

/// What a unit that a cut has hit shows from then on, until a step on it is complete.
#[verus::trusted]
pub ghost enum Reads {
    /// At each power-on anything.
    Unsteady,
    /// Anything, but the same at each power-on.
    Steady,
    /// At each power-on something that it could show before, or what the step was to leave.
    OldOrNew,
}

/// An erase or a program step: the units on which it works, and what they hold when it is complete.
#[verus::trusted]
pub ghost struct Step<C> {
    pub units: Set<int>,
    pub leaves: spec_fn(int) -> C,
}

/// A flash with a finite number of units, each with a content of any kind.
#[verifier::reject_recursive_types(C)]
#[verus::trusted]
pub ghost struct Units<C> {
    /// What each unit can show at a power-on.
    pub can: Seq<ISet<C>>,
    pub reads: Reads,
}

#[verus::trusted]
impl<C> Units<C> {
    /// A flash that no cut has hit yet.
    pub open spec fn new(holds: Seq<C>, reads: Reads) -> Units<C> {
        Units { can: Seq::new(holds.len(), |u: int| iset![holds[u]]), reads }
    }

    /// At a power-on the flash can read like this, and it stays so until the next one.
    pub open spec fn can_show(self, shown: Seq<C>) -> bool {
        &&& shown.len() == self.can.len()
        &&& forall|u: int| 0 <= u < shown.len() ==> self.can[u].contains(#[trigger] shown[u])
    }

    pub open spec fn after_step(self, step: Step<C>) -> Units<C> {
        Units {
            can: Seq::new(
                self.can.len(),
                |u: int|
                    if step.units.contains(u) {
                        iset![(step.leaves)(u)]
                    } else {
                        self.can[u]
                    },
            ),
            ..self
        }
    }

    /// The power fails in this step. `left` is what its units show from then on if reads are steady.
    pub open spec fn after_cut(self, step: Step<C>, left: Seq<C>) -> Units<C> {
        Units {
            can: Seq::new(
                self.can.len(),
                |u: int|
                    if step.units.contains(u) {
                        match self.reads {
                            Reads::Unsteady => ISet::full(),
                            Reads::Steady => iset![left[u]],
                            Reads::OldOrNew => self.can[u].insert((step.leaves)(u)),
                        }
                    } else {
                        self.can[u]
                    },
            ),
            ..self
        }
    }

    pub open spec fn after(self, steps: Seq<Step<C>>) -> Units<C>
        decreases steps.len(),
    {
        if steps.len() == 0 {
            self
        } else {
            self.after(steps.drop_last()).after_step(steps.last())
        }
    }
}

/// Any code. All that it does at a power-on depends on what the flash shows there, and on nothing else.
#[verifier::reject_recursive_types(C)]
#[verus::trusted]
pub ghost struct Code<C> {
    /// The steps of a boot. There can be some even if nothing is due.
    pub boot: spec_fn(Seq<C>) -> Seq<Step<C>>,
    /// In which of the two orders the images are when this boot returns, or which of the two it starts.
    /// None if it gives up.
    pub order: spec_fn(Seq<C>) -> Option<bool>,
    /// The steps of a request, if the application makes one after this boot.
    pub request: spec_fn(Seq<C>) -> Seq<Step<C>>,
}

/// What happens from one power-on to the next. A life of a device is a series of these.
#[verus::trusted]
pub ghost struct PowerOn<C> {
    pub shown: Seq<C>,
    /// Whether the application asks for a swap after the boot.
    pub asks: bool,
    pub cut: Option<Cut<C>>,
}

/// The step in which the power fails, counted from 0, and what it leaves if reads are steady.
#[verus::trusted]
pub ghost struct Cut<C> {
    pub step: int,
    pub left: Seq<C>,
}

#[verus::trusted]
impl<C> Code<C> {
    pub open spec fn steps(self, on: PowerOn<C>) -> Seq<Step<C>> {
        if on.asks {
            (self.boot)(on.shown) + (self.request)(on.shown)
        } else {
            (self.boot)(on.shown)
        }
    }

    pub open spec fn can_come(self, flash: Units<C>, on: PowerOn<C>) -> bool {
        &&& flash.can_show(on.shown)
        &&& on.cut matches Some(cut) ==> 0 <= cut.step < self.steps(on).len()
    }

    pub open spec fn next(self, flash: Units<C>, on: PowerOn<C>) -> Units<C> {
        let steps = self.steps(on);
        match on.cut {
            Some(cut) => flash.after(steps.take(cut.step)).after_cut(steps[cut.step], cut.left),
            None => flash.after(steps),
        }
    }

    pub open spec fn after_life(self, flash: Units<C>, life: Seq<PowerOn<C>>) -> Units<C>
        decreases life.len(),
    {
        if life.len() == 0 {
            flash
        } else {
            self.next(self.after_life(flash, life.drop_last()), life.last())
        }
    }

    /// A device with this code and this flash can live like this.
    pub open spec fn can_live(self, flash: Units<C>, life: Seq<PowerOn<C>>) -> bool {
        forall|i: int|
            0 <= i < life.len() ==> self.can_come(
                self.after_life(flash, life.take(i)),
                #[trigger] life[i],
            )
    }

    /// No cut hits the boot.
    pub open spec fn boot_returns(self, on: PowerOn<C>) -> bool {
        on.cut matches Some(cut) ==> cut.step >= (self.boot)(on.shown).len()
    }

    /// No boot that returns gives up. And take two boots that return, where nobody asks between them, or
    /// only right after the first one. Without a request the images are in the same order after both
    /// boots. With one that gets through they have changed places. If it was cut, both are right.
    pub open spec fn does_as_asked(self, life: Seq<PowerOn<C>>) -> bool {
        &&& forall|i: int|
            0 <= i < life.len() && self.boot_returns(#[trigger] life[i]) ==> (self.order)(
                life[i].shown,
            ) is Some
        &&& forall|i: int, j: int|
            0 <= i < j < life.len() && self.boot_returns(#[trigger] life[i]) && self.boot_returns(
                #[trigger] life[j],
            ) && !(life[i].asks && life[i].cut is Some) && nobody_asks(life.subrange(i + 1, j))
                ==> ((self.order)(life[j].shown) != (self.order)(life[i].shown)) == life[i].asks
    }

    /// Whatever happens to a device that begins with this flash.
    pub open spec fn always_does_as_asked(self, new: Units<C>) -> bool {
        forall|life: Seq<PowerOn<C>>| #[trigger]
            self.can_live(new, life) ==> self.does_as_asked(life)
    }

    /// The same, as long as the power never fails in more than this many power-ons in a row.
    pub open spec fn does_as_asked_up_to(self, new: Units<C>, in_a_row: nat) -> bool {
        forall|life: Seq<PowerOn<C>>| #[trigger]
            self.can_live(new, life) && at_most_in_a_row(life, in_a_row) ==> self.does_as_asked(
                life,
            )
    }
}

#[verus::trusted]
pub open spec fn nobody_asks<C>(life: Seq<PowerOn<C>>) -> bool {
    forall|i: int| 0 <= i < life.len() ==> !(#[trigger] life[i]).asks
}

/// Of each `limit + 1` power-ons in a row at least one is not cut.
#[verus::trusted]
pub open spec fn at_most_in_a_row<C>(life: Seq<PowerOn<C>>, limit: nat) -> bool {
    forall|i: int| 0 <= i < life.len() - limit ==> !#[trigger] all_cut(life, i, i + limit + 1)
}

/// The power fails in all power-ons from number `from` on and before number `to`.
#[verus::trusted]
pub open spec fn all_cut<C>(life: Seq<PowerOn<C>>, from: int, to: int) -> bool {
    forall|i: int| from <= i < to ==> (#[trigger] life[i]).cut is Some
}

/// Whatever code reads, writes and checks, and whatever the flash holds in the beginning: with unsteady
/// reads there is a life with a finite number of cuts in which it does not do as asked. It takes one
/// request at most, right after the first boot.
#[verus::trusted(spec)]
pub proof fn no_code_survives_unsteady_reads<C>(code: Code<C>, holds: Seq<C>)
    ensures
        exists|life: Seq<PowerOn<C>>| #[trigger]
            code.can_live(Units::new(holds, Reads::Unsteady), life) && nobody_asks(life.skip(1))
                && !code.does_as_asked(life),
{
    if does_it_once(code, holds) {
        too_many_calm_ones(code, holds);
    }
}

/// In the two other cases there is code for which a single unit is enough, for any number of cuts and
/// requests.
#[verus::trusted(spec)]
pub proof fn one_unit_is_enough_otherwise(reads: Reads)
    requires
        !(reads is Unsteady),
    ensures
        exists|code: Code<bool>, holds: bool| #[trigger]
            code.always_does_as_asked(Units::new(seq![holds], reads)),
{
    small_code_does_as_asked(reads);
}

/// Unsteady reads again. For each limit there is code that does as asked as long as the power never fails
/// in more power-ons in a row than that. The code of the proof has two units for each of them, and one
/// more.
#[verus::trusted(spec)]
pub proof fn more_copies_stand_more_cuts(limit: nat)
    ensures
        exists|code: Code<bool>, holds: Seq<bool>|
            holds.len() == 2 * limit + 1 && #[trigger] code.does_as_asked_up_to(
                Units::new(holds, Reads::Unsteady),
                limit,
            ),
{
    voting_code_does_as_asked(limit);
}

} // verus!
