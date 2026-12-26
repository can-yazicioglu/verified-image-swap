//! The proof that more copies stand more cuts, see `unsteady.rs`. Nobody has to read it to believe the
//! theorem.
//!
//! The code keeps `2 * limit + 1` copies of one bit, which says in which order the images are. A boot
//! believes what most of them show and writes it to all of them again. So after a power-on without a cut
//! all copies are right. Each cut after that harms one copy. As long as there were not more than `limit`,
//! most copies are right, whatever the others show.
use crate::calm::steps_keep_the_size;
use crate::unsteady::*;
use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

spec fn copies(limit: nat) -> nat {
    2 * limit + 1
}

/// The copies that show `true`.
spec fn yes(shown: Seq<bool>) -> Set<int> {
    set_int_range(0, shown.len() as int).filter(|u: int| shown[u])
}

/// What most copies show.
spec fn vote(shown: Seq<bool>) -> bool {
    2 * yes(shown).len() > shown.len()
}

/// Writes this to all copies, one after the other.
spec fn to_all(n: nat, order: bool) -> Seq<Step<bool>> {
    Seq::new(n, |k: int| Step { units: set![k], leaves: |u: int| order })
}

spec fn voting_code(n: nat) -> Code<bool> {
    Code {
        boot: |shown: Seq<bool>| to_all(n, vote(shown)),
        order: |shown: Seq<bool>| Some(vote(shown)),
        request: |shown: Seq<bool>| to_all(n, !vote(shown)),
    }
}

/// The copies that can show something else than this.
spec fn harmed(flash: Units<bool>, order: bool) -> Set<int> {
    set_int_range(0, flash.can.len() as int).filter(|u: int| flash.can[u] != iset![order])
}

/// Most copies are right, so the vote is.
proof fn the_vote_is_right(flash: Units<bool>, order: bool, shown: Seq<bool>)
    requires
        flash.can_show(shown),
        2 * harmed(flash, order).len() < flash.can.len(),
    ensures
        vote(shown) == order,
{
    let n = shown.len() as int;
    let (all, bad) = (set_int_range(0, n), harmed(flash, order));
    lemma_int_range(0, n);
    assert forall|u: int| 0 <= u < n && !bad.contains(u) implies shown[u] == order by {
        assert(all.contains(u));
        assert(flash.can[u].contains(shown[u]));
    }
    if order {
        assert(all.subset_of(yes(shown).union(bad)));
        lemma_len_subset(all, yes(shown).union(bad));
        lemma_len_union(yes(shown), bad);
    } else {
        assert(yes(shown).subset_of(bad));
        lemma_len_subset(yes(shown), bad);
    }
}

/// After the first `k` of these steps so many copies are written, and the others are as before.
proof fn written_so_far(flash: Units<bool>, before: Seq<Step<bool>>, n: nat, order: bool, k: nat)
    requires
        k <= n == flash.can.len(),
    ensures
        ({
            let now = flash.after(before + to_all(n, order).take(k as int));
            &&& now.reads == flash.reads
            &&& now.can.len() == n
            &&& forall|u: int|
                0 <= u < n ==> #[trigger] now.can[u] == if u < k {
                    iset![order]
                } else {
                    flash.after(before).can[u]
                }
        }),
    decreases k,
{
    let steps = before + to_all(n, order).take(k as int);
    if k == 0 {
        assert(steps =~= before);
        steps_keep_the_size(flash, before);
    } else {
        written_so_far(flash, before, n, order, (k - 1) as nat);
        assert(steps.drop_last() =~= before + to_all(n, order).take(k - 1));
        assert(steps.last() == to_all(n, order)[k - 1]);
    }
}

/// A power-on without a cut leaves all copies right. A cut harms one more.
proof fn one_power_on(n: nat, flash: Units<bool>, on: PowerOn<bool>)
    requires
        flash.reads is Unsteady,
        flash.can.len() == n,
        voting_code(n).can_come(flash, on),
    ensures
        ({
            let (next, order) = (voting_code(n).next(flash, on), vote(on.shown));
            &&& next.reads is Unsteady
            &&& next.can.len() == n
            &&& on.cut is None ==> harmed(next, order != on.asks).len() == 0
            &&& on.cut is Some && !on.asks ==> harmed(next, order).len() <= harmed(
                flash,
                order,
            ).len() + 1
        }),
{
    let (code, order) = (voting_code(n), vote(on.shown));
    let (boot, steps, next) = ((code.boot)(on.shown), code.steps(on), code.next(flash, on));
    let none = Seq::<Step<bool>>::empty();
    match on.cut {
        None => {
            if on.asks {
                written_so_far(flash, boot, n, !order, n);
                assert(steps =~= boot + to_all(n, !order).take(n as int));
            } else {
                written_so_far(flash, none, n, order, n);
                assert(steps =~= none + to_all(n, order).take(n as int));
            }
            assert(harmed(next, order != on.asks) =~= Set::empty());
        },
        Some(cut) => {
            steps_keep_the_size(flash, steps.take(cut.step));
            if !on.asks {
                written_so_far(flash, none, n, order, cut.step as nat);
                assert(steps.take(cut.step) =~= none + to_all(n, order).take(cut.step));
                let more = harmed(flash, order).insert(cut.step);
                assert(harmed(next, order).subset_of(more));
                lemma_len_subset(harmed(next, order), more);
            }
        },
    }
}

/// The flash after so many power-ons.
spec fn flash_after(n: nat, life: Seq<PowerOn<bool>>, i: int) -> Units<bool> {
    voting_code(n).after_life(new(n), life.take(i))
}

spec fn new(n: nat) -> Units<bool> {
    Units::new(Seq::new(n, |u: int| false), Reads::Unsteady)
}

proof fn a_life(n: nat, life: Seq<PowerOn<bool>>, i: int)
    requires
        0 <= i < life.len(),
        voting_code(n).can_live(new(n), life),
    ensures
        flash_after(n, life, i).reads is Unsteady,
        flash_after(n, life, i).can.len() == n,
        voting_code(n).can_come(flash_after(n, life, i), life[i]),
        flash_after(n, life, i + 1) == voting_code(n).next(flash_after(n, life, i), life[i]),
    decreases i,
{
    if i > 0 {
        a_life(n, life, i - 1);
        one_power_on(n, flash_after(n, life, i - 1), life[i - 1]);
    }
    assert(life.take(i + 1).drop_last() =~= life.take(i));
    assert(life.take(i + 1).last() == life[i]);
}

/// Since the power-on `i` without a cut nobody has asked. The last `cuts` power-ons before `j` were cut,
/// and not more copies are harmed.
proof fn since_then(limit: nat, life: Seq<PowerOn<bool>>, i: int, j: int) -> (cuts: nat)
    requires
        0 <= i < j < life.len(),
        voting_code(copies(limit)).can_live(new(copies(limit)), life),
        at_most_in_a_row(life, limit),
        life[i].cut is None,
        forall|k: int| i < k < j ==> !(#[trigger] life[k]).asks,
    ensures
        cuts <= limit,
        cuts <= j - i - 1,
        all_cut(life, j - cuts, j),
        harmed(flash_after(copies(limit), life, j), vote(life[i].shown) != life[i].asks).len()
            <= cuts,
        vote(life[j].shown) == (vote(life[i].shown) != life[i].asks),
    decreases j,
{
    hide(Code::next);
    hide(Code::can_come);
    hide(Code::can_live);
    hide(flash_after);
    hide(vote);
    hide(harmed);
    let (n, order) = (copies(limit), vote(life[i].shown) != life[i].asks);
    a_life(n, life, j - 1);
    one_power_on(n, flash_after(n, life, j - 1), life[j - 1]);
    let cuts = if j - 1 == i {
        0
    } else {
        let cuts = since_then(limit, life, i, j - 1);
        if life[j - 1].cut is Some {
            cuts + 1
        } else {
            0
        }
    };
    if cuts > limit {
        assert(all_cut(life, j - limit - 1, j - limit - 1 + limit + 1));
    }
    a_life(n, life, j);
    can_show(n, flash_after(n, life, j), life[j]);
    the_vote_is_right(flash_after(n, life, j), order, life[j].shown);
    cuts as nat
}

proof fn can_show(n: nat, flash: Units<bool>, on: PowerOn<bool>)
    requires
        voting_code(n).can_come(flash, on),
    ensures
        flash.can_show(on.shown),
{
}

pub proof fn voting_code_does_as_asked(limit: nat)
    ensures
        exists|code: Code<bool>, holds: Seq<bool>|
            holds.len() == 2 * limit + 1 && #[trigger] code.does_as_asked_up_to(
                Units::new(holds, Reads::Unsteady),
                limit,
            ),
{
    let n = copies(limit);
    let code = voting_code(n);
    assert forall|life: Seq<PowerOn<bool>>| #[trigger]
        code.can_live(new(n), life) && at_most_in_a_row(life, limit) implies code.does_as_asked(
        life,
    ) by {
        one_life(limit, life);
    }
    assert(code.does_as_asked_up_to(new(n), limit));
}

proof fn one_life(limit: nat, life: Seq<PowerOn<bool>>)
    requires
        voting_code(copies(limit)).can_live(new(copies(limit)), life),
        at_most_in_a_row(life, limit),
    ensures
        voting_code(copies(limit)).does_as_asked(life),
{
    hide(Code::next);
    hide(Code::can_live);
    hide(flash_after);
    hide(vote);
    hide(harmed);
    let n = copies(limit);
    let code = voting_code(n);
    assert forall|i: int, j: int|
        0 <= i < j < life.len() && code.boot_returns(#[trigger] life[i]) && code.boot_returns(
            #[trigger] life[j],
        ) && !(life[i].asks && life[i].cut is Some) && nobody_asks(
            life.subrange(i + 1, j),
        ) implies ((code.order)(life[j].shown) != (code.order)(life[i].shown)) == life[i].asks by {
        a_life(n, life, i);
        let between = life.subrange(i + 1, j);
        assert forall|k: int| i < k < j implies !(#[trigger] life[k]).asks by {
            assert(life[k] == between[k - i - 1]);
        }
        let _ = since_then(limit, life, i, j);
    }
}

/// Whether one of the power-ons from number `from` on and before number `to` is not cut.
spec fn one_is_not_cut<C>(life: Seq<PowerOn<C>>, from: int, to: int) -> bool {
    exists|i: int| from <= i < to && (#[trigger] life[i]).cut is None
}

/// The third theorem in other words, for each limit. The code stands any number of cuts, as long as there
/// is one power-on without a cut in each series of `limit + 1`. So three copies are enough if each
/// power-on that is cut is followed by one that is not.
proof fn enough_copies(limit: nat) -> (r: (Code<bool>, Seq<bool>))
    ensures
        ({
            let (code, holds) = r;
            let flash = Units::new(holds, Reads::Unsteady);
            &&& holds.len() == 2 * limit + 1
            &&& forall|life: Seq<PowerOn<bool>>| #[trigger]
                code.can_live(flash, life) && (forall|i: int|
                    0 <= i < life.len() - limit ==> #[trigger] one_is_not_cut(
                        life,
                        i,
                        i + limit + 1,
                    )) ==> code.does_as_asked(life)
        }),
{
    hide(Code::can_live);
    hide(Code::does_as_asked);
    more_copies_stand_more_cuts(limit);
    let (code, holds) = choose|code: Code<bool>, holds: Seq<bool>|
        holds.len() == 2 * limit + 1 && #[trigger] code.does_as_asked_up_to(
            Units::new(holds, Reads::Unsteady),
            limit,
        );
    assert forall|life: Seq<PowerOn<bool>>| #[trigger]
        code.can_live(Units::new(holds, Reads::Unsteady), life) && (forall|i: int|
            0 <= i < life.len() - limit ==> #[trigger] one_is_not_cut(
                life,
                i,
                i + limit + 1,
            )) implies code.does_as_asked(life) by {
        assert forall|i: int| 0 <= i < life.len() - limit implies !#[trigger] all_cut(
            life,
            i,
            i + limit + 1,
        ) by {
            assert(one_is_not_cut(life, i, i + limit + 1));
        }
        assert(at_most_in_a_row(life, limit));
    }
    (code, holds)
}

} // verus!
