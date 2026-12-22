//! Steady reads are the promise that cannot be replaced: without them no code is safe, with them
//! three units are enough. Both theorems use the same definitions and differ in one word.
use super::any_code::*;
use vstd::prelude::*;
use vstd::set_lib::{lemma_int_range, set_int_range};

verus! {

/// If a unit that was cut can read differently every time, no code that decides from the marks
/// alone is safe. However many units it uses, and whatever it does to repair them, a finite number
/// of power cuts makes it skip a step or repeat one that cannot be repeated. Two steps that are
/// still to be done are enough for that.
#[verus::trusted(spec)]
pub proof fn unsteady_reads_defeat_all_code<X>(code: Code<X>, start: World<X>, steps: int)
    requires
        stays_inside(code, start.marks.len()),
        start.done + 2 <= steps,
    ensures
        !is_safe(code, start, steps, false),
{
    if is_safe(code, start, steps, false) {
        let life = Life { code, start, steps };
        life.somebody_wins();
    }
}

/// If a unit that was cut reads the same every time, there is safe code with three units.
#[verus::trusted(spec)]
pub proof fn steady_reads_are_enough(steps: int) -> (r: (Code<int>, World<int>))
    ensures
        r.1.marks.len() == 3,
        r.1.done == 0,
        stays_inside(r.0, 3),
        is_safe(r.0, r.1, steps, true),
{
    let code = three_records();
    let start = World { marks: seq![0, -5, -1], shaky: Set::empty(), done: 0, begun: false };
    assert forall|cuts: Seq<Cut<int>>, read: Seq<int>| #[trigger]
        can_happen(code, start, steps, cuts, true) && #[trigger] can_read(
            after_cuts(code, start, cuts),
            read,
            true,
        ) implies is_right(after_cuts(code, start, cuts), code(read)) by {
        records_stay_right(start, steps, cuts);
        assert(read =~= after_cuts(code, start, cuts).marks);
    }
    (code, start)
}

/*
 * No code is safe if reads are not steady.
 *
 * The proof is a game on a set of units. A situation is what a boot reads, and which units are
 * steady at that moment. Among all situations that cuts can lead to, take one with the fewest
 * steady units, and call these the core. No boot can touch the core first: a cut at that moment
 * would leave even fewer. So a boot has to work on the shaky units first. But a shaky unit can
 * show anything, so all that this work writes could also be a false show, with nothing but the
 * core steady. The same game goes on among the shaky units, and there are fewer of them. In the
 * end none is left.
 */

/// The two views differ at most in these units.
spec fn same_outside<X>(v: Seq<X>, w: Seq<X>, units: Set<int>) -> bool {
    &&& v.len() == w.len()
    &&& forall|u: int| 0 <= u < v.len() && !units.contains(u) ==> #[trigger] v[u] == w[u]
}

/// The first `i` operations touch nothing but these units.
spec fn within<X>(ops: Seq<Op<X>>, i: int, units: Set<int>) -> bool {
    forall|k: int| 0 <= k < i ==> (#[trigger] ops[k]).touches.subset_of(units)
}

/// `core` is steady when a boot reads `best`, and no situation has fewer steady units.
spec fn is_core<X>(q: spec_fn(Seq<X>, Set<int>) -> bool, best: Seq<X>, core: Set<int>) -> bool {
    &&& q(best, core)
    &&& forall|w: Seq<X>, z: Set<int>| #[trigger] q(w, z) ==> core.len() <= z.len()
}

proof fn fewest_steady<X>(q: spec_fn(Seq<X>, Set<int>) -> bool, v: Seq<X>, y: Set<int>) -> (r: (
    Seq<X>,
    Set<int>,
))
    requires
        q(v, y),
    ensures
        is_core(q, r.0, r.1),
    decreases y.len(),
{
    if exists|w: Seq<X>, z: Set<int>| #[trigger] q(w, z) && z.len() < y.len() {
        let (w, z) = choose|w: Seq<X>, z: Set<int>| #[trigger] q(w, z) && z.len() < y.len();
        fewest_steady(q, w, z)
    } else {
        (v, y)
    }
}

/// Some of the core is not steady any more.
spec fn some_lost(core: Set<int>, z: Set<int>) -> bool {
    z.subset_of(core) && z.len() < core.len()
}

#[verifier::reject_recursive_types(X)]
struct Game<X> {
    /// What a boot does that reads this.
    ops: spec_fn(Seq<X>) -> Seq<Op<X>>,
    units: Set<int>,
    /// It can happen that a boot reads `v` while the steady ones among the units are `y`.
    q: spec_fn(Seq<X>, Set<int>) -> bool,
}

impl<X> Game<X> {
    /// Shaky units show anything.
    spec fn shaky_units_show_anything(self) -> bool {
        forall|v: Seq<X>, w: Seq<X>, y: Set<int>| #[trigger]
            (self.q)(v, y) && #[trigger] same_outside(v, w, self.units.difference(y)) ==> (self.q)(
                w,
                y,
            )
    }

    /// A boot can be cut in any operation, as long as it has stayed in the game until then.
    spec fn any_op_can_be_cut(self) -> bool {
        forall|v: Seq<X>, y: Set<int>, i: int|
            (self.q)(v, y) && 0 <= i < (self.ops)(v).len() && within(
                (self.ops)(v),
                i + 1,
                self.units,
            ) ==> #[trigger] self.cut_at(v, y, i)
    }

    spec fn cut_at(self, v: Seq<X>, y: Set<int>, i: int) -> bool {
        let ops = (self.ops)(v);
        (self.q)(marks_after(v, ops, i), y.union(touched(ops, i)).difference(ops[i].touches))
    }

    /// No boot goes on for ever among the shaky units. It hits a steady one, or it leaves the game,
    /// and then possibly nothing in the game is steady but what this boot has written.
    spec fn no_boot_stays(self) -> bool {
        forall|v: Seq<X>, y: Set<int>| #[trigger]
            (self.q)(v, y) ==> exists|i: int| #[trigger] self.leaves_at(v, y, i)
    }

    /// At operation `i`, or after the last one.
    spec fn leaves_at(self, v: Seq<X>, y: Set<int>, i: int) -> bool {
        let ops = (self.ops)(v);
        &&& 0 <= i <= ops.len()
        &&& within(ops, i, self.units)
        &&& {
            ||| i < ops.len() && ops[i].touches.subset_of(self.units) && !ops[i].touches.disjoint(y)
            ||| (i < ops.len() ==> !ops[i].touches.subset_of(self.units)) && exists|w: Set<int>|
                w.subset_of(touched(ops, i)) && #[trigger] (self.q)(marks_after(v, ops, i), w)
        }
    }

    spec fn something_is_steady(self) -> bool {
        forall|v: Seq<X>, y: Set<int>| #[trigger]
            (self.q)(v, y) ==> y.subset_of(self.units) && y.len() > 0
    }

    spec fn is_fair(self) -> bool {
        &&& self.shaky_units_show_anything()
        &&& self.any_op_can_be_cut()
        &&& self.no_boot_stays()
        &&& self.something_is_steady()
    }

    /// The game that goes on among the units that are shaky when a boot reads `best`. Of the core,
    /// not all units are steady any more.
    spec fn inner(self, best: Seq<X>, core: Set<int>) -> Game<X> {
        let units = self.units.difference(core);
        Game {
            ops: self.ops,
            units,
            q: |v: Seq<X>, y: Set<int>|
                {
                    &&& same_outside(best, v, units)
                    &&& y.subset_of(units)
                    &&& exists|z: Set<int>| #[trigger] some_lost(core, z) && (self.q)(v, z.union(y))
                },
        }
    }
}

/// The induction: there is no fair game.
proof fn no_fair_game<X>(game: Game<X>, v: Seq<X>, y: Set<int>)
    requires
        game.is_fair(),
        (game.q)(v, y),
    ensures
        false,
    decreases game.units.len(),
{
    let (best, core) = fewest_steady(game.q, v, y);
    let next = game.inner(best, core);
    let units = next.units;

    assert(next.shaky_units_show_anything()) by {
        assert forall|v: Seq<X>, w: Seq<X>, y: Set<int>| #[trigger]
            (next.q)(v, y) && #[trigger] same_outside(v, w, units.difference(y)) implies (next.q)(
            w,
            y,
        ) by {
            let z = choose|z: Set<int>| #[trigger] some_lost(core, z) && (game.q)(v, z.union(y));
            assert(same_outside(v, w, game.units.difference(z.union(y))));
        }
    }
    assert(next.any_op_can_be_cut()) by {
        assert forall|v: Seq<X>, y: Set<int>, i: int|
            (next.q)(v, y) && 0 <= i < (next.ops)(v).len() && within(
                (next.ops)(v),
                i + 1,
                units,
            ) implies #[trigger] next.cut_at(v, y, i) by {
            let ops = (game.ops)(v);
            let hit = ops[i].touches;
            let z = choose|z: Set<int>| #[trigger] some_lost(core, z) && (game.q)(v, z.union(y));
            assert(within(ops, i, units));
            assert(within(ops, i + 1, game.units));
            assert(game.cut_at(v, z.union(y), i));
            touched_is_within(ops, i, units);
            marks_change_where_touched(v, ops, i);
            let w = y.union(touched(ops, i)).difference(hit);
            assert(hit.subset_of(units));
            assert(z.union(w) =~= z.union(y).union(touched(ops, i)).difference(hit));
        }
    }
    assert(next.no_boot_stays()) by {
        assert forall|v: Seq<X>, y: Set<int>| #[trigger] (next.q)(v, y) implies exists|i: int|
         #[trigger]
            next.leaves_at(v, y, i) by {
            let (i, w) = leaves_the_inner_game(game, best, core, v);
            assert(next.leaves_at(v, y, i));
        }
    }
    assert(next.something_is_steady()) by {
        assert forall|v: Seq<X>, y: Set<int>| #[trigger] (next.q)(v, y) implies y.subset_of(units)
            && y.len() > 0 by {
            let z = choose|z: Set<int>| #[trigger] some_lost(core, z) && (game.q)(v, z.union(y));
            if y.len() == 0 {
                y.lemma_len0_is_empty();
                assert(z.union(y) =~= z);
            }
        }
    }
    let (i, w) = leaves_the_inner_game(game, best, core, best);
    let u = core.choose();
    assert(core.contains(u));
    units.lemma_subset_not_in_lt(game.units, u);
    no_fair_game(next, marks_after(best, (game.ops)(best), i), w);
}

/// Every boot leaves the inner game. It hits the core, and can be cut there, or it leaves the outer
/// game. In both cases nothing in the inner game is steady but what this boot has written.
proof fn leaves_the_inner_game<X>(game: Game<X>, best: Seq<X>, core: Set<int>, v: Seq<X>) -> (r: (
    int,
    Set<int>,
))
    requires
        game.is_fair(),
        is_core(game.q, best, core),
        same_outside(best, v, game.units.difference(core)),
    ensures
        ({
            let ops = (game.ops)(v);
            let next = game.inner(best, core);
            &&& 0 <= r.0 <= ops.len()
            &&& within(ops, r.0, next.units)
            &&& r.0 < ops.len() ==> !ops[r.0].touches.subset_of(next.units)
            &&& r.1.subset_of(touched(ops, r.0))
            &&& (next.q)(marks_after(v, ops, r.0), r.1)
        }),
{
    let ops = (game.ops)(v);
    let units = game.units.difference(core);
    // Only shaky units differ from `best`, so this too can be read with nothing but the core steady.
    assert((game.q)(v, core));
    let i = choose|i: int| #[trigger] game.leaves_at(v, core, i);
    if i < ops.len() && ops[i].touches.subset_of(game.units) {
        let u = choose|u: int| ops[i].touches.contains(u) && core.contains(u);
        assert(ops[i].touches.contains(u) && !units.contains(u));
    }
    let j = first_outside(ops, units, i);
    touched_is_within(ops, j, units);
    marks_change_where_touched(v, ops, j);
    if j < ops.len() && ops[j].touches.subset_of(game.units) {
        assert(within(ops, j + 1, game.units));
        assert(game.cut_at(v, core, j));
        let hit = ops[j].touches;
        let z = core.difference(hit);
        let w = touched(ops, j).difference(hit);
        let u = choose|u: int| hit.contains(u) && !units.contains(u);
        assert(core.contains(u) && !z.contains(u));
        z.lemma_subset_not_in_lt(core, u);
        assert(some_lost(core, z));
        assert(z.union(w) =~= core.union(touched(ops, j)).difference(hit));
        (j, w)
    } else {
        let w = choose|w: Set<int>|
            w.subset_of(touched(ops, i)) && #[trigger] (game.q)(marks_after(v, ops, i), w);
        let z = Set::<int>::empty();
        assert(some_lost(core, z));
        assert(z.union(w) =~= w);
        (j, w)
    }
}

/// The first operation that touches something outside the set, or `i` if there is none before it.
proof fn first_outside<X>(ops: Seq<Op<X>>, units: Set<int>, i: int) -> (r: int)
    requires
        0 <= i <= ops.len(),
        i < ops.len() ==> !ops[i].touches.subset_of(units),
    ensures
        0 <= r <= i,
        within(ops, r, units),
        r < ops.len() ==> !ops[r].touches.subset_of(units),
    decreases i,
{
    if within(ops, i, units) {
        i
    } else {
        let k = choose|k: int| 0 <= k < i && !(#[trigger] ops[k]).touches.subset_of(units);
        first_outside(ops, units, k)
    }
}

proof fn touched_is_within<X>(ops: Seq<Op<X>>, i: int, units: Set<int>)
    requires
        within(ops, i, units),
    ensures
        touched(ops, i).subset_of(units),
    decreases i,
{
    if i > 0 {
        touched_is_within(ops, i - 1, units);
    }
}

proof fn marks_change_where_touched<X>(v: Seq<X>, ops: Seq<Op<X>>, i: int)
    ensures
        same_outside(v, marks_after(v, ops, i), touched(ops, i)),
    decreases i,
{
    if i > 0 {
        marks_change_where_touched(v, ops, i - 1);
    }
}

/// Where two views agree, they agree after the same operations. Where an operation has touched
/// them, they agree in any case.
proof fn marks_agree<X>(v: Seq<X>, w: Seq<X>, ops: Seq<Op<X>>, i: int)
    requires
        v.len() == w.len(),
    ensures
        marks_after(v, ops, i).len() == v.len(),
        marks_after(w, ops, i).len() == v.len(),
        forall|u: int|
            0 <= u < v.len() && (v[u] == w[u] || touched(ops, i).contains(u))
                ==> #[trigger] marks_after(v, ops, i)[u] == marks_after(w, ops, i)[u],
    decreases i,
{
    if i > 0 {
        marks_agree(v, w, ops, i - 1);
    }
}

/// The same operations have the same effect, whatever comes after them.
proof fn only_the_first_matter<X>(v: Seq<X>, ops: Seq<Op<X>>, more: Seq<Op<X>>, i: int)
    requires
        i <= ops.len(),
        ops.is_prefix_of(more),
    ensures
        marks_after(v, more, i) == marks_after(v, ops, i),
        touched(more, i) == touched(ops, i),
    decreases i,
{
    if i > 0 {
        only_the_first_matter(v, ops, more, i - 1);
        assert(more[i - 1] == ops[i - 1]);
    }
}

/*
 * How power cuts play this game against safe code. Take the first two steps that are still to be
 * done. Once the first one is complete, both orders are possible: the marks may still say that the
 * first one is due, or already that the second one is.
 */

#[verifier::reject_recursive_types(X)]
struct Life<X> {
    code: Code<X>,
    start: World<X>,
    steps: int,
}

impl<X> Life<X> {
    spec fn all(self) -> Set<int> {
        set_int_range(0, self.start.marks.len() as int)
    }

    /// Of the two steps, the first one.
    spec fn step(self) -> int {
        self.start.done + 1
    }

    spec fn is_safe_code(self) -> bool {
        &&& stays_inside(self.code, self.start.marks.len())
        &&& is_safe(self.code, self.start, self.steps, false)
        &&& self.start.done + 2 <= self.steps
    }

    spec fn leads_to(
        self,
        cuts: Seq<Cut<X>>,
        done: int,
        begun: bool,
        v: Seq<X>,
        y: Set<int>,
    ) -> bool {
        let w = after_cuts(self.code, self.start, cuts);
        &&& can_happen(self.code, self.start, self.steps, cuts, false)
        &&& can_read(w, v, false)
        &&& y == self.all().difference(w.shaky)
        &&& w.done == done
        &&& w.begun == begun
    }

    /// It can happen that a boot reads `v` while the units `y` are steady, `done` steps are
    /// complete, and the next one has begun or not.
    spec fn can_be(self, done: int, begun: bool, v: Seq<X>, y: Set<int>) -> bool {
        exists|cuts: Seq<Cut<X>>| #[trigger] self.leads_to(cuts, done, begun, v, y)
    }

    proof fn length_stays(self, cuts: Seq<Cut<X>>)
        ensures
            after_cuts(self.code, self.start, cuts).marks.len() == self.start.marks.len(),
        decreases cuts.len(),
    {
        if cuts.len() > 0 {
            self.length_stays(cuts.drop_last());
            let w = after_cuts(self.code, self.start, cuts.drop_last());
            let plan = (self.code)(cuts.last().read);
            match cuts.last().at {
                Moment::Op { i, k } => marks_agree(w.marks, w.marks, plan.ops_until(k), i),
                Moment::Step { k } => marks_agree(
                    w.marks,
                    w.marks,
                    plan.ops_until(k),
                    plan.ops_until(k).len() as int,
                ),
            }
        }
    }

    proof fn starts_right(self, done: int, begun: bool, v: Seq<X>, y: Set<int>)
        requires
            self.is_safe_code(),
            self.can_be(done, begun, v, y),
        ensures
            (self.code)(v).first == done + 1 || ((self.code)(v).first == done && !begun),
            v.len() == self.start.marks.len(),
            y.subset_of(self.all()),
    {
        let cuts = choose|cuts: Seq<Cut<X>>| #[trigger] self.leads_to(cuts, done, begun, v, y);
        self.length_stays(cuts);
        assert(is_right(after_cuts(self.code, self.start, cuts), (self.code)(v)));
    }

    proof fn shaky_units_show_anything(
        self,
        done: int,
        begun: bool,
        v: Seq<X>,
        w: Seq<X>,
        y: Set<int>,
    )
        requires
            self.can_be(done, begun, v, y),
            same_outside(v, w, self.all().difference(y)),
        ensures
            self.can_be(done, begun, w, y),
    {
        let cuts = choose|cuts: Seq<Cut<X>>| #[trigger] self.leads_to(cuts, done, begun, v, y);
        let world = after_cuts(self.code, self.start, cuts);
        self.length_stays(cuts);
        lemma_int_range(0, self.start.marks.len() as int);
        assert forall|u: int| 0 <= u < w.len() && !world.shaky.contains(u) implies #[trigger] w[u]
            == world.marks[u] by {
            assert(!self.all().difference(y).contains(u));
            assert(v[u] == w[u]);
        }
        assert(self.leads_to(cuts, done, begun, w, y));
    }

    /// The operations do to what the boot reads what they do to the marks.
    proof fn view_follows(self, world: World<X>, v: Seq<X>, y: Set<int>, ops: Seq<Op<X>>, i: int)
        requires
            can_read(world, v, false),
            world.marks.len() == self.start.marks.len(),
            y == self.all().difference(world.shaky),
            within(ops, i, self.all()),
        ensures
            ({
                let after = World {
                    marks: marks_after(world.marks, ops, i),
                    shaky: world.shaky.difference(touched(ops, i)),
                    ..world
                };
                &&& can_read(after, marks_after(v, ops, i), false)
                &&& self.all().difference(after.shaky) == y.union(touched(ops, i))
            }),
    {
        marks_agree(world.marks, v, ops, i);
        touched_is_within(ops, i, self.all());
        assert(self.all().difference(world.shaky.difference(touched(ops, i))) =~= y.union(
            touched(ops, i),
        ));
    }

    proof fn all_ops_are_inside(self, v: Seq<X>, k: int)
        requires
            stays_inside(self.code, self.start.marks.len()),
        ensures
            within(
                (self.code)(v).ops_until(k),
                (self.code)(v).ops_until(k).len() as int,
                self.all(),
            ),
        decreases k - (self.code)(v).first + 1,
    {
        let plan = (self.code)(v);
        lemma_int_range(0, self.start.marks.len() as int);
        if k >= plan.first {
            self.all_ops_are_inside(v, k - 1);
            let ops = plan.ops_until(k);
            let before = plan.ops_until(k - 1);
            assert forall|i: int| 0 <= i < ops.len() implies (#[trigger] ops[i]).touches.subset_of(
                self.all(),
            ) by {
                if i < before.len() {
                    assert(ops[i] == before[i]);
                } else {
                    assert(ops[i] == (plan.before)(k)[i - before.len()]);
                }
            }
        }
    }

    /// The power is cut in operation `i`, which comes right before step `k`.
    proof fn cut_in_op(self, done: int, begun: bool, v: Seq<X>, y: Set<int>, i: int, k: int)
        requires
            stays_inside(self.code, self.start.marks.len()),
            self.can_be(done, begun, v, y),
            (self.code)(v).reaches(Moment::Op { i, k }, self.steps),
        ensures
            ({
                let ops = (self.code)(v).ops_until(k);
                let again = k == (self.code)(v).first;
                self.can_be(
                    if again {
                        done
                    } else {
                        k - 1
                    },
                    again && begun,
                    marks_after(v, ops, i),
                    y.union(touched(ops, i)).difference(ops[i].touches),
                )
            }),
    {
        let cuts = choose|cuts: Seq<Cut<X>>| #[trigger] self.leads_to(cuts, done, begun, v, y);
        let world = after_cuts(self.code, self.start, cuts);
        let ops = (self.code)(v).ops_until(k);
        let more = cuts.push(Cut { read: v, at: Moment::Op { i, k }, left: |u: int| v[u] });
        assert(more.drop_last() =~= cuts);
        self.length_stays(cuts);
        self.all_ops_are_inside(v, k);
        assert(within(ops, i, self.all()));
        self.view_follows(world, v, y, ops, i);
        let after = after_cuts(self.code, self.start, more);
        let steady = y.union(touched(ops, i)).difference(ops[i].touches);
        assert(self.all().difference(after.shaky) =~= steady);
        let again = k == (self.code)(v).first;
        assert(self.leads_to(
            more,
            if again {
                done
            } else {
                k - 1
            },
            again && begun,
            marks_after(v, ops, i),
            steady,
        ));
    }

    /// The power is cut in step `k`.
    proof fn cut_in_step(self, done: int, begun: bool, v: Seq<X>, y: Set<int>, k: int)
        requires
            stays_inside(self.code, self.start.marks.len()),
            self.can_be(done, begun, v, y),
            (self.code)(v).first <= k <= self.steps,
        ensures
            ({
                let ops = (self.code)(v).ops_until(k);
                let all = ops.len() as int;
                self.can_be(k - 1, true, marks_after(v, ops, all), y.union(touched(ops, all)))
            }),
    {
        let cuts = choose|cuts: Seq<Cut<X>>| #[trigger] self.leads_to(cuts, done, begun, v, y);
        let world = after_cuts(self.code, self.start, cuts);
        let ops = (self.code)(v).ops_until(k);
        let all = ops.len() as int;
        let more = cuts.push(Cut { read: v, at: Moment::Step { k }, left: |u: int| v[u] });
        assert(more.drop_last() =~= cuts);
        self.length_stays(cuts);
        self.all_ops_are_inside(v, k);
        self.view_follows(world, v, y, ops, all);
        assert(self.leads_to(
            more,
            k - 1,
            true,
            marks_after(v, ops, all),
            y.union(touched(ops, all)),
        ));
    }

    /// The first step is complete, the second one has not begun, and the marks still say that the
    /// first one is due.
    spec fn torn(self) -> spec_fn(Seq<X>, Set<int>) -> bool {
        |v: Seq<X>, y: Set<int>|
            self.can_be(self.step(), false, v, y) && (self.code)(v).first == self.step()
    }

    /// What a boot does to the marks before it begins the second step.
    spec fn ops(self) -> spec_fn(Seq<X>) -> Seq<Op<X>> {
        |v: Seq<X>| (self.code)(v).ops_until(self.step() + 1)
    }

    /// The game among the units outside the core. The second step has not begun and some of the core
    /// is not steady any more, or it has begun and all of the core is steady.
    spec fn game(self, best: Seq<X>, core: Set<int>) -> Game<X> {
        let units = self.all().difference(core);
        Game {
            ops: self.ops(),
            units,
            q: |v: Seq<X>, y: Set<int>|
                {
                    &&& same_outside(best, v, units)
                    &&& y.subset_of(units)
                    &&& {
                        ||| exists|z: Set<int>| #[trigger]
                            some_lost(core, z) && self.can_be(self.step(), false, v, z.union(y))
                        ||| self.can_be(self.step(), true, v, core.union(y))
                    }
                },
        }
    }

    /// There is a moment at which the marks are torn like this.
    proof fn marks_get_torn(self) -> (r: (Seq<X>, Set<int>))
        requires
            self.is_safe_code(),
        ensures
            (self.torn())(r.0, r.1),
    {
        let d = self.start.done;
        // The first step is cut. Then the marks say for certain that it is due.
        let v0 = self.start.marks;
        let y0 = self.all().difference(self.start.shaky);
        let none = Seq::<Cut<X>>::empty();
        assert(self.leads_to(none, d, self.start.begun, v0, y0));
        self.starts_right(d, self.start.begun, v0, y0);
        self.cut_in_step(d, self.start.begun, v0, y0, d + 1);
        let ops0 = (self.code)(v0).ops_until(d + 1);
        let v1 = marks_after(v0, ops0, ops0.len() as int);
        let y1 = y0.union(touched(ops0, ops0.len() as int));
        self.starts_right(d, true, v1, y1);
        // The next boot completes it. If the power is cut in the step, the marks look like this and
        // say that the step is due.
        let plan = (self.code)(v1);
        let ops1 = plan.ops_until(d + 1);
        let n = ops1.len() as int;
        let v2 = marks_after(v1, ops1, n);
        self.cut_in_step(d, true, v1, y1, d + 1);
        self.starts_right(d, true, v2, y1.union(touched(ops1, n)));
        // They look the same if it is cut right after the step.
        let ops2 = plan.ops_until(d + 2);
        assert(ops2 == ops1 + (plan.before)(d + 2));
        assert(ops1.is_prefix_of(ops2));
        only_the_first_matter(v1, ops1, ops2, n);
        if (plan.before)(d + 2).len() == 0 {
            assert(ops2 =~= ops1);
            self.cut_in_step(d, true, v1, y1, d + 2);
            self.starts_right(d + 1, true, v2, y1.union(touched(ops2, n)));
            assert(false);
        }
        self.cut_in_op(d, true, v1, y1, n, d + 2);
        (v2, y1.union(touched(ops2, n)).difference(ops2[n].touches))
    }

    /// Every boot that reads the values of the core gets to touch the core, or to begin the second
    /// step. If it is cut there, nothing outside the core is steady but what this boot has written.
    proof fn leaves(self, best: Seq<X>, core: Set<int>, v: Seq<X>) -> (r: (int, Set<int>))
        requires
            self.is_safe_code(),
            is_core(self.torn(), best, core),
            same_outside(best, v, self.all().difference(core)),
        ensures
            ({
                let ops = (self.ops())(v);
                let game = self.game(best, core);
                &&& 0 <= r.0 <= ops.len()
                &&& within(ops, r.0, game.units)
                &&& r.0 < ops.len() ==> !ops[r.0].touches.subset_of(game.units)
                &&& r.1.subset_of(touched(ops, r.0))
                &&& (game.q)(marks_after(v, ops, r.0), r.1)
            }),
    {
        let d = self.step();
        let units = self.all().difference(core);
        let ops = (self.ops())(v);
        self.shaky_units_show_anything(d, false, best, v, core);
        self.starts_right(d, false, v, core);
        self.all_ops_are_inside(v, d + 1);
        let j = first_outside(ops, units, ops.len() as int);
        touched_is_within(ops, j, units);
        marks_change_where_touched(v, ops, j);
        if j < ops.len() {
            self.cut_in_early_op(v, core, j);
            let hit = ops[j].touches;
            let z = core.difference(hit);
            let w = touched(ops, j).difference(hit);
            assert(hit.subset_of(self.all()));
            let u = choose|u: int| hit.contains(u) && !units.contains(u);
            assert(core.contains(u) && !z.contains(u));
            z.lemma_subset_not_in_lt(core, u);
            assert(some_lost(core, z));
            assert(z.union(w) =~= core.union(touched(ops, j)).difference(hit));
            (j, w)
        } else {
            self.cut_in_step(d, false, v, core, d + 1);
            (j, touched(ops, j))
        }
    }

    /// Before the second step begins, a cut in an operation does not change which steps are done.
    proof fn cut_in_early_op(self, v: Seq<X>, y: Set<int>, i: int)
        requires
            self.is_safe_code(),
            self.can_be(self.step(), false, v, y),
            0 <= i < (self.ops())(v).len(),
        ensures
            ({
                let ops = (self.ops())(v);
                self.can_be(
                    self.step(),
                    false,
                    marks_after(v, ops, i),
                    y.union(touched(ops, i)).difference(ops[i].touches),
                )
            }),
    {
        let d = self.step();
        let plan = (self.code)(v);
        let ops = plan.ops_until(d + 1);
        let before = plan.ops_until(d);
        self.starts_right(d, false, v, y);
        assert(ops == before + (plan.before)(d + 1));
        if i < before.len() {
            // Then the boot repeats the first step, and this operation comes before it.
            assert(plan.first == d);
            assert(plan.ops_until(d - 1).len() == 0);
            self.cut_in_op(d, false, v, y, i, d);
            assert(before.is_prefix_of(ops));
            only_the_first_matter(v, before, ops, i);
            assert(ops[i] == before[i]);
        } else {
            self.cut_in_op(d, false, v, y, i, d + 1);
        }
    }

    proof fn game_is_fair(self, best: Seq<X>, core: Set<int>)
        requires
            self.is_safe_code(),
            is_core(self.torn(), best, core),
        ensures
            self.game(best, core).is_fair(),
    {
        let d = self.step();
        let game = self.game(best, core);
        let units = game.units;
        self.starts_right(d, false, best, core);
        lemma_int_range(0, self.start.marks.len() as int);

        assert forall|v: Seq<X>, w: Seq<X>, y: Set<int>| #[trigger]
            (game.q)(v, y) && #[trigger] same_outside(v, w, units.difference(y)) implies (game.q)(
            w,
            y,
        ) by {
            if exists|z: Set<int>| #[trigger]
                some_lost(core, z) && self.can_be(d, false, v, z.union(y)) {
                let z = choose|z: Set<int>| #[trigger]
                    some_lost(core, z) && self.can_be(d, false, v, z.union(y));
                assert(same_outside(v, w, self.all().difference(z.union(y))));
                self.shaky_units_show_anything(d, false, v, w, z.union(y));
            } else {
                assert(same_outside(v, w, self.all().difference(core.union(y))));
                self.shaky_units_show_anything(d, true, v, w, core.union(y));
            }
        }
        assert forall|v: Seq<X>, y: Set<int>, i: int|
            (game.q)(v, y) && 0 <= i < (game.ops)(v).len() && within(
                (game.ops)(v),
                i + 1,
                units,
            ) implies #[trigger] game.cut_at(v, y, i) by {
            let ops = (game.ops)(v);
            let hit = ops[i].touches;
            let w = y.union(touched(ops, i)).difference(hit);
            assert(within(ops, i, units));
            touched_is_within(ops, i, units);
            marks_change_where_touched(v, ops, i);
            assert(hit.subset_of(units));
            if exists|z: Set<int>| #[trigger]
                some_lost(core, z) && self.can_be(d, false, v, z.union(y)) {
                let z = choose|z: Set<int>| #[trigger]
                    some_lost(core, z) && self.can_be(d, false, v, z.union(y));
                self.cut_in_early_op(v, z.union(y), i);
                assert(z.union(w) =~= z.union(y).union(touched(ops, i)).difference(hit));
            } else {
                self.starts_right(d, true, v, core.union(y));
                assert((self.code)(v).ops_until(d).len() == 0);
                self.cut_in_op(d, true, v, core.union(y), i, d + 1);
                assert(core.union(w) =~= core.union(y).union(touched(ops, i)).difference(hit));
            }
        }
        assert forall|v: Seq<X>, y: Set<int>| #[trigger] (game.q)(v, y) implies exists|i: int|
         #[trigger]
            game.leaves_at(v, y, i) by {
            let (i, w) = self.leaves(best, core, v);
            assert(game.leaves_at(v, y, i));
        }
        assert forall|v: Seq<X>, y: Set<int>| #[trigger] (game.q)(v, y) implies y.subset_of(units)
            && y.len() > 0 by {
            if y.len() == 0 {
                y.lemma_len0_is_empty();
                // Then the marks can also look like `best`, which says that the first step is due.
                if exists|z: Set<int>| #[trigger]
                    some_lost(core, z) && self.can_be(d, false, v, z.union(y)) {
                    let z = choose|z: Set<int>| #[trigger]
                        some_lost(core, z) && self.can_be(d, false, v, z.union(y));
                    assert(z.union(y) =~= z);
                    assert(same_outside(v, best, self.all().difference(z)));
                    self.shaky_units_show_anything(d, false, v, best, z);
                    assert((self.torn())(best, z));
                } else {
                    assert(core.union(y) =~= core);
                    assert(same_outside(v, best, self.all().difference(core)));
                    self.shaky_units_show_anything(d, true, v, best, core);
                    self.starts_right(d, true, best, core);
                }
                assert(false);
            }
        }
    }

    /// Safe code would make a fair game, and there is none.
    proof fn somebody_wins(self)
        requires
            self.is_safe_code(),
        ensures
            false,
    {
        let (v, y) = self.marks_get_torn();
        let (best, core) = fewest_steady(self.torn(), v, y);
        self.game_is_fair(best, core);
        assert(same_outside(best, best, self.all().difference(core)));
        let (i, w) = self.leaves(best, core, best);
        no_fair_game(self.game(best, core), marks_after(best, (self.ops())(best), i), w);
    }
}

/*
 * Steady reads are enough. The code is the layout with three records in turn. Each record is the
 * number of steps that are done.
 */

/// The newest record follows the one before it, and the one after it does not follow it.
spec fn newest(x: Seq<int>) -> int {
    if x[0] == x[2] + 1 && x[1] != x[0] + 1 {
        0
    } else if x[1] == x[0] + 1 && x[2] != x[1] + 1 {
        1
    } else {
        2
    }
}

spec fn three_records() -> Code<int> {
    |read: Seq<int>|
        {
            let at = newest(read);
            let done = read[at];
            Plan {
                first: done + 1,
                before: |k: int|
                    if k > done + 1 {
                        // Step `k - 1` is complete.
                        seq![Op { touches: set![(at + k - 1 - done) % 3], leaves: |u: int| k - 1 }]
                    } else {
                        Seq::empty()
                    },
            }
        }
}

/// Record `at` says `done`, the one before it `done - 1`, and the one after it nothing that follows.
spec fn says(marks: Seq<int>, at: int, done: int) -> bool {
    &&& marks.len() == 3
    &&& 0 <= at < 3
    &&& marks[at] == done
    &&& marks[(at + 2) % 3] == done - 1
    &&& marks[(at + 1) % 3] != done + 1
}

/// The marks tell the truth, or they are one step behind and that step can still be repeated.
spec fn records_are_right(w: World<int>) -> bool {
    let at = newest(w.marks);
    &&& says(w.marks, at, w.marks[at])
    &&& w.marks[at] == w.done || (w.marks[at] == w.done - 1 && !w.begun)
}

proof fn newest_is_unique(marks: Seq<int>, at: int, done: int)
    requires
        says(marks, at, done),
    ensures
        newest(marks) == at,
{
}

proof fn one_op_for_each_step(read: Seq<int>, k: int)
    requires
        k >= three_records()(read).first,
    ensures
        ({
            let at = newest(read);
            let done = read[at];
            let ops = three_records()(read).ops_until(k);
            &&& ops.len() == k - 1 - done
            &&& forall|i: int|
                0 <= i < ops.len() ==> (#[trigger] ops[i]).touches == set![(at + i + 1) % 3] && (
                ops[i].leaves)((at + i + 1) % 3) == done + i + 1
        }),
    decreases k - three_records()(read).first,
{
    let plan = three_records()(read);
    if k > plan.first {
        one_op_for_each_step(read, k - 1);
        assert(plan.ops_until(k) == plan.ops_until(k - 1) + (plan.before)(k));
    } else {
        assert(plan.ops_until(k - 1).len() == 0);
        assert(plan.ops_until(k) =~= Seq::empty());
    }
}

proof fn records_follow(read: Seq<int>, k: int, i: int)
    requires
        says(read, newest(read), read[newest(read)]),
        k >= three_records()(read).first,
        0 <= i <= three_records()(read).ops_until(k).len(),
    ensures
        ({
            let at = newest(read);
            says(
                marks_after(read, three_records()(read).ops_until(k), i),
                (at + i) % 3,
                read[at] + i,
            )
        }),
    decreases i,
{
    one_op_for_each_step(read, k);
    if i > 0 {
        records_follow(read, k, i - 1);
        assert(three_records()(read).ops_until(k)[i - 1].touches == set![(newest(read) + i) % 3]);
    }
}

/// The next record is cut. It shows what was to be written, or something else.
proof fn next_record_is_cut(before: Seq<int>, after: Seq<int>, at: int, done: int)
    requires
        says(before, at, done),
        after.len() == 3,
        after[at] == before[at],
        after[(at + 2) % 3] == before[(at + 2) % 3],
    ensures
        ({
            ||| says(after, at, done)
            ||| says(after, (at + 1) % 3, done + 1)
        }),
{
    if after[(at + 1) % 3] == done + 1 {
        assert((at + 1) % 3 == 0 || (at + 1) % 3 == 1 || (at + 1) % 3 == 2);
    }
}

proof fn records_stay_right(start: World<int>, steps: int, cuts: Seq<Cut<int>>)
    requires
        records_are_right(start),
        can_happen(three_records(), start, steps, cuts, true),
    ensures
        records_are_right(after_cuts(three_records(), start, cuts)),
    decreases cuts.len(),
{
    if cuts.len() > 0 {
        records_stay_right(start, steps, cuts.drop_last());
        let w = after_cuts(three_records(), start, cuts.drop_last());
        let after = after_cuts(three_records(), start, cuts).marks;
        let read = cuts.last().read;
        assert(read =~= w.marks);
        let plan = three_records()(read);
        let at = newest(read);
        let done = read[at];
        match cuts.last().at {
            Moment::Op { i, k } => {
                let before = marks_after(read, plan.ops_until(k), i);
                one_op_for_each_step(read, k);
                if k > plan.first {
                    one_op_for_each_step(read, k - 1);
                }
                records_follow(read, k, i);
                assert(plan.ops_until(k)[i].touches == set![(at + i + 1) % 3]);
                let p = (at + i) % 3;
                assert((p + 1) % 3 == (at + i + 1) % 3);
                next_record_is_cut(before, after, p, done + i);
                if says(after, p, done + i) {
                    newest_is_unique(after, p, done + i);
                } else {
                    newest_is_unique(after, (p + 1) % 3, done + i + 1);
                }
            },
            Moment::Step { k } => {
                let i = k - plan.first;
                one_op_for_each_step(read, k);
                records_follow(read, k, i);
                newest_is_unique(after, (at + i) % 3, done + i);
            },
        }
    }
}

} // verus!
