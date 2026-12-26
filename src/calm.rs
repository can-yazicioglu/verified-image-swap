//! The proofs for `unsteady.rs`, and a test of its definitions. Nobody has to read them to believe the
//! theorems.
//!
//! A flash is calm if every boot leaves the images in the same order until somebody asks. After a boot
//! that returns the flash has to be calm. The application asks, and one step of the request brings the
//! calm of the other order. The power fails in this step, but the flash looks as if the step was
//! complete. The next boot sees nothing wrong. If it returned, the images would be in the other order,
//! and the flash would have to be calm. So one step of this boot brings the calm, and the power fails in
//! this step as well, and so on.
//!
//! Each time think of the flash in which this step was completed, and let it go through the same later
//! boots and cuts. It stays calm, and the real one, which is not calm, can always look the same. So the
//! real one has a unit that can show more than the same unit of the calm one. No two of these flashes
//! have the same such unit, because each later cut hits its units in all of them. After enough cuts
//! there are more of these flashes than units.
use crate::unsteady::*;
use vstd::prelude::*;
use vstd::set_lib::*;

verus! {

// One flash is inside another
/// Whatever `g` can show, `f` can show as well.
spec fn inside<C>(g: Units<C>, f: Units<C>) -> bool {
    &&& g.reads == f.reads
    &&& g.can.len() == f.can.len()
    &&& forall|u: int| 0 <= u < f.can.len() ==> inside_at(g, f, u)
}

spec fn inside_at<C>(g: Units<C>, f: Units<C>, u: int) -> bool {
    g.can[u].subset_of(f.can[u])
}

proof fn steps_stay_inside<C>(g: Units<C>, f: Units<C>, steps: Seq<Step<C>>)
    requires
        inside(g, f),
    ensures
        inside(g.after(steps), f.after(steps)),
    decreases steps.len(),
{
    if steps.len() > 0 {
        steps_stay_inside(g, f, steps.drop_last());
        steps_keep_the_size(f, steps.drop_last());
        let (a, b) = (g.after(steps.drop_last()), f.after(steps.drop_last()));
        assert forall|u: int| 0 <= u < f.can.len() implies inside_at(
            g.after(steps),
            f.after(steps),
            u,
        ) by {
            assert(inside_at(a, b, u));
        }
    }
}

proof fn a_day_stays_inside<C>(code: Code<C>, g: Units<C>, f: Units<C>, on: PowerOn<C>)
    requires
        inside(g, f),
        code.can_come(g, on),
    ensures
        code.can_come(f, on),
        inside(code.next(g, on), code.next(f, on)),
{
    let steps = code.steps(on);
    assert forall|u: int| 0 <= u < on.shown.len() implies f.can[u].contains(
        #[trigger] on.shown[u],
    ) by {
        assert(inside_at(g, f, u));
    }
    match on.cut {
        Some(cut) => {
            steps_stay_inside(g, f, steps.take(cut.step));
            steps_keep_the_size(f, steps.take(cut.step));
            let (a, b) = (g.after(steps.take(cut.step)), f.after(steps.take(cut.step)));
            assert forall|u: int| 0 <= u < f.can.len() implies inside_at(
                code.next(g, on),
                code.next(f, on),
                u,
            ) by {
                assert(inside_at(a, b, u));
            }
        },
        None => {
            steps_stay_inside(g, f, steps);
        },
    }
}

proof fn days_stay_inside<C>(code: Code<C>, g: Units<C>, f: Units<C>, life: Seq<PowerOn<C>>)
    requires
        inside(g, f),
        code.can_live(g, life),
    ensures
        code.can_live(f, life),
        inside(code.after_life(g, life), code.after_life(f, life)),
    decreases life.len(),
{
    if life.len() > 0 {
        let (before, on) = (life.drop_last(), life.last());
        without_the_last_day(code, g, life);
        days_stay_inside(code, g, f, before);
        a_day_stays_inside(code, code.after_life(g, before), code.after_life(f, before), on);
        one_day_more(code, f, before, on);
        assert(before.push(on) =~= life);
    }
}

// Lives
proof fn without_the_last_day<C>(code: Code<C>, flash: Units<C>, life: Seq<PowerOn<C>>)
    requires
        life.len() > 0,
        code.can_live(flash, life),
    ensures
        code.can_live(flash, life.drop_last()),
        code.can_come(code.after_life(flash, life.drop_last()), life.last()),
{
    let before = life.drop_last();
    assert forall|i: int| 0 <= i < before.len() implies code.can_come(
        code.after_life(flash, before.take(i)),
        #[trigger] before[i],
    ) by {
        assert(before.take(i) =~= life.take(i));
        assert(before[i] == life[i]);
    }
    assert(life.take(life.len() - 1) =~= before);
    assert(code.can_come(code.after_life(flash, life.take(life.len() - 1)), life[life.len() - 1]));
}

proof fn one_day_more<C>(code: Code<C>, flash: Units<C>, life: Seq<PowerOn<C>>, on: PowerOn<C>)
    requires
        code.can_live(flash, life),
        code.can_come(code.after_life(flash, life), on),
    ensures
        code.can_live(flash, life.push(on)),
        code.after_life(flash, life.push(on)) == code.next(code.after_life(flash, life), on),
{
    let all = life.push(on);
    assert(all.drop_last() =~= life);
    assert forall|i: int| 0 <= i < all.len() implies code.can_come(
        code.after_life(flash, all.take(i)),
        #[trigger] all[i],
    ) by {
        assert(all.take(i) =~= life.take(i));
        if i == life.len() {
            assert(life.take(i) =~= life);
        } else {
            assert(all[i] == life[i]);
        }
    }
}

proof fn one_day<C>(code: Code<C>, flash: Units<C>, on: PowerOn<C>)
    requires
        code.can_come(flash, on),
    ensures
        code.can_live(flash, seq![on]),
        code.after_life(flash, seq![on]) == code.next(flash, on),
{
    one_day_more(code, flash, Seq::empty(), on);
    assert(Seq::<PowerOn<C>>::empty().push(on) =~= seq![on]);
}

/// Days that follow a life go on with it.
proof fn joined<C>(code: Code<C>, flash: Units<C>, life: Seq<PowerOn<C>>, more: Seq<PowerOn<C>>)
    requires
        code.can_live(flash, life),
        code.can_live(code.after_life(flash, life), more),
    ensures
        code.can_live(flash, life + more),
        code.after_life(flash, life + more) == code.after_life(code.after_life(flash, life), more),
    decreases more.len(),
{
    hide(Code::next);
    hide(Code::can_come);
    if more.len() == 0 {
        assert(life + more =~= life);
    } else {
        without_the_last_day(code, code.after_life(flash, life), more);
        joined(code, flash, life, more.drop_last());
        one_day_more(code, flash, life + more.drop_last(), more.last());
        assert((life + more.drop_last()).push(more.last()) =~= life + more);
    }
}

// Calm
spec fn finds<C>(code: Code<C>, life: Seq<PowerOn<C>>, order: bool) -> bool {
    forall|i: int|
        0 <= i < life.len() && code.boot_returns(#[trigger] life[i]) ==> (code.order)(life[i].shown)
            == Some(order)
}

/// Until somebody asks, every boot that returns has the images in this order.
spec fn calm<C>(code: Code<C>, flash: Units<C>, order: bool) -> bool {
    forall|life: Seq<PowerOn<C>>| #[trigger]
        code.can_live(flash, life) && nobody_asks(life) ==> finds(code, life, order)
}

proof fn calm_if_inside<C>(code: Code<C>, g: Units<C>, f: Units<C>, order: bool)
    requires
        inside(g, f),
        calm(code, f, order),
    ensures
        calm(code, g, order),
{
    assert forall|life: Seq<PowerOn<C>>| #[trigger]
        code.can_live(g, life) && nobody_asks(life) implies finds(code, life, order) by {
        days_stay_inside(code, g, f, life);
    }
}

proof fn calm_after_a_day<C>(code: Code<C>, flash: Units<C>, on: PowerOn<C>, order: bool)
    requires
        calm(code, flash, order),
        code.can_come(flash, on),
        !on.asks,
    ensures
        calm(code, code.next(flash, on), order),
{
    one_day(code, flash, on);
    assert forall|life: Seq<PowerOn<C>>| #[trigger]
        code.can_live(code.next(flash, on), life) && nobody_asks(life) implies finds(
        code,
        life,
        order,
    ) by {
        joined(code, flash, seq![on], life);
        let all = seq![on] + life;
        assert forall|i: int| 0 <= i < all.len() implies !(#[trigger] all[i]).asks by {
            if i > 0 {
                assert(all[i] == life[i - 1]);
            }
        }
        assert(finds(code, all, order));
        assert forall|i: int| 0 <= i < life.len() && code.boot_returns(#[trigger] life[i]) implies (
        code.order)(life[i].shown) == Some(order) by {
            assert(all[i + 1] == life[i]);
        }
    }
}

proof fn calm_says_so<C>(code: Code<C>, flash: Units<C>, shown: Seq<C>, order: bool)
    requires
        calm(code, flash, order),
        flash.can_show(shown),
    ensures
        (code.order)(shown) == Some(order),
{
    let on = PowerOn { shown, asks: false, cut: None };
    one_day(code, flash, on);
    let life = seq![on];
    assert(nobody_asks(life));
    assert(finds(code, life, order));
    assert(life[0] == on);
    assert(code.boot_returns(life[0]));
}

// If the code does as asked with one request at most
spec fn new<C>(holds: Seq<C>) -> Units<C> {
    Units::new(holds, Reads::Unsteady)
}

pub open spec fn does_it_once<C>(code: Code<C>, holds: Seq<C>) -> bool {
    forall|life: Seq<PowerOn<C>>| #[trigger]
        code.can_live(Units::new(holds, Reads::Unsteady), life) && nobody_asks(life.skip(1))
            ==> code.does_as_asked(life)
}

/// It can come to this after the first power-on, and nobody asks on the way.
spec fn comes_later<C>(code: Code<C>, holds: Seq<C>, first: PowerOn<C>, flash: Units<C>) -> bool {
    exists|days: Seq<PowerOn<C>>| #[trigger]
        code.can_live(code.next(new(holds), first), days) && nobody_asks(days) && code.after_life(
            code.next(new(holds), first),
            days,
        ) == flash
}

/// What it means for a boot that returns, and for later days on which nobody asks.
proof fn calm_after<C>(
    code: Code<C>,
    holds: Seq<C>,
    past: Seq<PowerOn<C>>,
    on: PowerOn<C>,
) -> (order: bool)
    requires
        does_it_once(code, holds),
        code.can_live(new(holds), past.push(on)),
        nobody_asks(past.push(on).skip(1)),
        on.cut is None,
    ensures
        (code.order)(on.shown) == Some(order != on.asks),
        calm(code, code.after_life(new(holds), past.push(on)), order),
{
    hide(Code::next);
    hide(Code::can_come);
    let begun = past.push(on);
    let i = past.len() as int;
    assert(code.does_as_asked(begun));
    assert(begun[i] == on);
    let order = (code.order)(on.shown)->0 != on.asks;
    assert forall|more: Seq<PowerOn<C>>| #[trigger]
        code.can_live(code.after_life(new(holds), begun), more) && nobody_asks(more) implies finds(
        code,
        more,
        order,
    ) by {
        joined(code, new(holds), begun, more);
        let all = begun + more;
        assert forall|k: int| 0 <= k < all.skip(1).len() implies !(#[trigger] all.skip(
            1,
        )[k]).asks by {
            if k + 1 < begun.len() {
                assert(all.skip(1)[k] == begun.skip(1)[k]);
            } else {
                assert(all.skip(1)[k] == more[k + 1 - begun.len()]);
            }
        }
        assert(code.does_as_asked(all));
        assert forall|k: int| 0 <= k < more.len() && code.boot_returns(#[trigger] more[k]) implies (
        code.order)(more[k].shown) == Some(order) by {
            let j = i + 1 + k;
            assert(all[j] == more[k] && all[i] == on);
            assert forall|m: int| 0 <= m < all.subrange(i + 1, j).len() implies !(
            #[trigger] all.subrange(i + 1, j)[m]).asks by {
                assert(all.subrange(i + 1, j)[m] == more[m]);
            }
            assert(code.boot_returns(all[i]) && code.boot_returns(all[j]));
        }
    }
    order
}

proof fn calm_after_the_first_day<C>(code: Code<C>, holds: Seq<C>, on: PowerOn<C>) -> (order: bool)
    requires
        does_it_once(code, holds),
        code.can_come(new(holds), on),
        on.cut is None,
    ensures
        (code.order)(on.shown) == Some(order != on.asks),
        calm(code, code.next(new(holds), on), order),
{
    let none = Seq::<PowerOn<C>>::empty();
    one_day_more(code, new(holds), none, on);
    calm_after(code, holds, none, on)
}

proof fn calm_after_a_later_boot<C>(
    code: Code<C>,
    holds: Seq<C>,
    first: PowerOn<C>,
    flash: Units<C>,
    on: PowerOn<C>,
    order: bool,
)
    requires
        does_it_once(code, holds),
        code.can_come(new(holds), first),
        comes_later(code, holds, first, flash),
        code.can_come(flash, on),
        on.cut is None,
        !on.asks,
        (code.order)(on.shown) == Some(order),
    ensures
        calm(code, code.next(flash, on), order),
{
    let days = choose|days: Seq<PowerOn<C>>| #[trigger]
        code.can_live(code.next(new(holds), first), days) && nobody_asks(days) && code.after_life(
            code.next(new(holds), first),
            days,
        ) == flash;
    one_day(code, new(holds), first);
    joined(code, new(holds), seq![first], days);
    let past = seq![first] + days;
    one_day_more(code, new(holds), past, on);
    assert forall|k: int| 0 <= k < past.push(on).skip(1).len() implies !(#[trigger] past.push(
        on,
    ).skip(1)[k]).asks by {
        if k < days.len() {
            assert(past.push(on).skip(1)[k] == days[k]);
        }
    }
    calm_after(code, holds, past, on);
}

// Steps
pub proof fn steps_keep_the_size<C>(flash: Units<C>, steps: Seq<Step<C>>)
    ensures
        flash.after(steps).can.len() == flash.can.len(),
        flash.after(steps).reads == flash.reads,
    decreases steps.len(),
{
    if steps.len() > 0 {
        steps_keep_the_size(flash, steps.drop_last());
    }
}

spec fn touched<C>(steps: Seq<Step<C>>, u: int) -> bool
    decreases steps.len(),
{
    steps.len() > 0 && (steps.last().units.contains(u) || touched(steps.drop_last(), u))
}

/// What a flash shows at the next power-on if it has shown this and then completed these steps.
spec fn then_shows<C>(shown: Seq<C>, steps: Seq<Step<C>>) -> Seq<C>
    decreases steps.len(),
{
    if steps.len() == 0 {
        shown
    } else {
        Seq::new(
            shown.len(),
            |u: int|
                if steps.last().units.contains(u) {
                    (steps.last().leaves)(u)
                } else {
                    then_shows(shown, steps.drop_last())[u]
                },
        )
    }
}

proof fn a_unit_after<C>(flash: Units<C>, shown: Seq<C>, steps: Seq<Step<C>>, u: int)
    requires
        flash.can_show(shown),
        0 <= u < shown.len(),
    ensures
        flash.after(steps).can.len() == flash.can.len(),
        then_shows(shown, steps).len() == shown.len(),
        flash.after(steps).can[u] == if touched(steps, u) {
            iset![then_shows(shown, steps)[u]]
        } else {
            flash.can[u]
        },
        !touched(steps, u) ==> then_shows(shown, steps)[u] == shown[u],
    decreases steps.len(),
{
    if steps.len() > 0 {
        a_unit_after(flash, shown, steps.drop_last(), u);
    }
}

/// The last step that brings the calm.
proof fn step_that_matters<C>(
    code: Code<C>,
    flash: Units<C>,
    steps: Seq<Step<C>>,
    m: int,
    n: int,
    order: bool,
) -> (c: int)
    requires
        0 <= m <= n <= steps.len(),
        !calm(code, flash.after(steps.take(m)), order),
        calm(code, flash.after(steps.take(n)), order),
    ensures
        m <= c < n,
        !calm(code, flash.after(steps.take(c)), order),
        calm(code, flash.after(steps.take(c + 1)), order),
    decreases n - m,
{
    if m < n && calm(code, flash.after(steps.take(n - 1)), order) {
        step_that_matters(code, flash, steps, m, n - 1, order)
    } else {
        n - 1
    }
}

/// The power fails in this step.
spec fn cut_in<C>(on: PowerOn<C>, c: int) -> PowerOn<C> {
    PowerOn { cut: Some(Cut { step: c, left: on.shown }), ..on }
}

// The proof
/// `flash` is not calm. These are, and all of them can show the same. If `flash` can show more in a unit
/// than one of them, the others can show as much there as `flash`.
spec fn calm_ones<C>(
    code: Code<C>,
    flash: Units<C>,
    calms: Seq<Units<C>>,
    order: bool,
    shown: Seq<C>,
) -> bool {
    &&& flash.reads is Unsteady
    &&& !calm(code, flash, order)
    &&& flash.can_show(shown)
    &&& forall|k: int|
        0 <= k < calms.len() ==> calm(code, #[trigger] calms[k], order) && calms[k].can_show(shown)
            && calms[k].reads is Unsteady
    &&& forall|k: int, l: int, u: int|
        0 <= k < l < calms.len() && 0 <= u < shown.len() ==> (#[trigger] inside_at(
            flash,
            calms[k],
            u,
        )) || (#[trigger] inside_at(flash, calms[l], u))
}

/// The cut hits the step that brings the calm. The flash is not calm then, and it can look as if the step
/// was complete. The one in which it was complete is calm.
proof fn one_calm_more<C>(
    code: Code<C>,
    flash: Units<C>,
    on: PowerOn<C>,
    from: int,
    calms: Seq<Units<C>>,
    order: bool,
) -> (r: (int, Seq<Units<C>>, Seq<C>))
    requires
        flash.reads is Unsteady,
        code.can_come(flash, on),
        on.cut is None,
        0 <= from <= code.steps(on).len(),
        !calm(code, flash.after(code.steps(on).take(from)), order),
        calm(code, code.next(flash, on), order),
        calms.len() > 0 ==> !on.asks && calm_ones(code, flash, calms, order, on.shown),
    ensures
        ({
            let (c, all, now) = r;
            &&& from <= c < code.steps(on).len()
            &&& code.can_come(flash, cut_in(on, c))
            &&& calm_ones(code, code.next(flash, cut_in(on, c)), all, order, now)
            &&& all.len() == calms.len() + 1
        }),
{
    let (steps, shown) = (code.steps(on), on.shown);
    assert(steps.take(steps.len() as int) =~= steps);
    let c = step_that_matters(code, flash, steps, from, steps.len() as int, order);
    let day = cut_in(on, c);
    let (then, done) = (code.next(flash, day), flash.after(steps.take(c + 1)));
    let now = then_shows(shown, steps.take(c + 1));
    assert(steps.take(c + 1).drop_last() =~= steps.take(c));
    assert(steps.take(c + 1).last() == steps[c]);
    steps_keep_the_size(flash, steps.take(c));
    steps_keep_the_size(flash, steps.take(c + 1));
    assert forall|u: int| 0 <= u < shown.len() implies inside_at(
        flash.after(steps.take(c)),
        then,
        u,
    ) && then.can[u].contains(#[trigger] now[u]) && done.can[u].contains(now[u]) && (
    steps[c].units.contains(u) || inside_at(then, done, u)) by {
        a_unit_after(flash, shown, steps.take(c), u);
        a_unit_after(flash, shown, steps.take(c + 1), u);
        assert(flash.can[u].contains(shown[u]));
    }
    if calm(code, then, order) {
        calm_if_inside(code, flash.after(steps.take(c)), then, order);
    }
    let all = Seq::new(
        calms.len() + 1,
        |k: int|
            if k < calms.len() {
                code.next(calms[k], day)
            } else {
                done
            },
    );
    if shown.len() > 0 {
        a_unit_after(flash, shown, steps.take(c + 1), 0);
    }
    assert forall|k: int| 0 <= k < all.len() implies calm(code, #[trigger] all[k], order)
        && all[k].can_show(now) && all[k].reads is Unsteady by {
        if k < calms.len() {
            assert(calm(code, calms[k], order) && calms[k].can_show(shown));
            calm_after_a_day(code, calms[k], day, order);
            steps_keep_the_size(calms[k], steps.take(c));
            assert forall|u: int| 0 <= u < now.len() implies all[k].can[u].contains(
                #[trigger] now[u],
            ) by {
                a_unit_after(calms[k], shown, steps.take(c), u);
                assert(calms[k].can[u].contains(shown[u]));
            }
        }
    }
    assert forall|k: int, l: int, u: int| 0 <= k < l < all.len() && 0 <= u < now.len() implies (
    #[trigger] inside_at(then, all[k], u)) || (#[trigger] inside_at(then, all[l], u)) by {
        a_unit_after(flash, shown, steps.take(c), u);
        assert(calms[k].can_show(shown));
        a_unit_after(calms[k], shown, steps.take(c), u);
        if l < calms.len() {
            assert(calms[l].can_show(shown));
            a_unit_after(calms[l], shown, steps.take(c), u);
            assert(inside_at(flash, calms[k], u) || inside_at(flash, calms[l], u));
        }
    }
    (c, all, now)
}

/// The first cut hits the request, and all later ones hit boots.
proof fn many_calm_ones<C>(code: Code<C>, holds: Seq<C>, m: nat) -> (r: (
    PowerOn<C>,
    Units<C>,
    Seq<Units<C>>,
    bool,
    Seq<C>,
))
    requires
        does_it_once(code, holds),
    ensures
        ({
            let (first, flash, calms, order, shown) = r;
            &&& code.can_come(new(holds), first)
            &&& comes_later(code, holds, first, flash)
            &&& calm_ones(code, flash, calms, order, shown)
            &&& flash.can.len() == holds.len()
            &&& calms.len() == m + 1
        }),
    decreases m,
{
    if m == 0 {
        let quiet = PowerOn { shown: holds, asks: false, cut: None };
        let on = PowerOn { shown: holds, asks: true, cut: None };
        let (boot, steps) = (code.steps(quiet), code.steps(on));
        let before = calm_after_the_first_day(code, holds, quiet);
        let order = calm_after_the_first_day(code, holds, on);
        let after_boot = new(holds).after(boot);
        assert forall|u: int| 0 <= u < holds.len() implies after_boot.can[u].contains(
            #[trigger] then_shows(holds, boot)[u],
        ) by {
            a_unit_after(new(holds), holds, boot, u);
        }
        if holds.len() > 0 {
            a_unit_after(new(holds), holds, boot, 0);
        }
        steps_keep_the_size(new(holds), boot);
        then_shows_as_many(holds, boot);
        if calm(code, after_boot, order) {
            calm_says_so(code, after_boot, then_shows(holds, boot), order);
            calm_says_so(code, after_boot, then_shows(holds, boot), before);
        }
        assert(steps.take(boot.len() as int) =~= boot);
        let (c, calms, now) = one_calm_more(
            code,
            new(holds),
            on,
            boot.len() as int,
            Seq::empty(),
            order,
        );
        let first = cut_in(on, c);
        let flash = code.next(new(holds), first);
        let none = Seq::<PowerOn<C>>::empty();
        assert(code.can_live(flash, none) && nobody_asks(none) && code.after_life(flash, none)
            == flash);
        steps_keep_the_size(new(holds), steps.take(c));
        (first, flash, calms, order, now)
    } else {
        let (first, flash, calms, order, shown) = many_calm_ones(code, holds, (m - 1) as nat);
        let on = PowerOn { shown, asks: false, cut: None };
        assert(calm(code, calms[0], order) && calms[0].can_show(shown));
        calm_says_so(code, calms[0], shown, order);
        calm_after_a_later_boot(code, holds, first, flash, on, order);
        assert(code.steps(on).take(0) =~= Seq::empty());
        let (c, all, now) = one_calm_more(code, flash, on, 0, calms, order);
        let day = cut_in(on, c);
        let days = choose|days: Seq<PowerOn<C>>| #[trigger]
            code.can_live(code.next(new(holds), first), days) && nobody_asks(days)
                && code.after_life(code.next(new(holds), first), days) == flash;
        one_day_more(code, code.next(new(holds), first), days, day);
        assert(nobody_asks(days.push(day)));
        steps_keep_the_size(flash, code.steps(on).take(c));
        (first, code.next(flash, day), all, order, now)
    }
}

proof fn then_shows_as_many<C>(shown: Seq<C>, steps: Seq<Step<C>>)
    ensures
        then_shows(shown, steps).len() == shown.len(),
{
}

/// In each calm one there is a unit of which the real flash can show more, always another one. And there
/// are more of them than units.
pub proof fn too_many_calm_ones<C>(code: Code<C>, holds: Seq<C>)
    requires
        does_it_once(code, holds),
    ensures
        false,
{
    let n = holds.len();
    let (_, flash, calms, order, shown) = many_calm_ones(code, holds, n);
    let own = |k: int| choose|u: int| 0 <= u < n && !#[trigger] inside_at(flash, calms[k], u);
    assert forall|k: int| 0 <= k < n + 1 implies 0 <= #[trigger] own(k) < n && !inside_at(
        flash,
        calms[k],
        own(k),
    ) by {
        assert(calm(code, calms[k], order) && calms[k].can_show(shown));
        if !(exists|u: int| 0 <= u < n && !#[trigger] inside_at(flash, calms[k], u)) {
            assert(inside(flash, calms[k]));
            calm_if_inside(code, flash, calms[k], order);
        }
    }
    let list = Seq::new(n + 1, own);
    assert forall|k: int, l: int| 0 <= k < l < n + 1 implies list[k] != list[l] by {
        let (a, b) = (own(k), own(l));
        assert(inside_at(flash, calms[k], a) || inside_at(flash, calms[l], a));
        assert(!inside_at(flash, calms[k], a) && !inside_at(flash, calms[l], b));
    }
    assert(list.no_duplicates());
    list.unique_seq_to_set();
    lemma_int_range(0, n as int);
    assert forall|u: int| list.to_set().contains(u) implies set_int_range(0, n as int).contains(
        u,
    ) by {
        let k = choose|k: int| 0 <= k < list.len() && list[k] == u;
        assert(list[k] == own(k));
    }
    lemma_len_subset(list.to_set(), set_int_range(0, n as int));
}

// The two other cases
/// Code with a single unit, which says which order is wanted. A request writes it. If a unit can show its
/// old or its new content, each boot writes back what it has read.
pub open spec fn small_code(reads: Reads) -> Code<bool> {
    Code {
        boot: |shown: Seq<bool>|
            if reads is Steady {
                seq![]
            } else {
                seq![Step { units: set![0], leaves: |u: int| shown[0] }]
            },
        order: |shown: Seq<bool>| Some(shown[0]),
        request: |shown: Seq<bool>| seq![Step { units: set![0], leaves: |u: int| !shown[0] }],
    }
}

spec fn one_unit(reads: Reads, flash: Units<bool>) -> bool {
    &&& flash.reads == reads
    &&& flash.can.len() == 1
    &&& reads is Steady ==> exists|x: bool| flash.can[0] == #[trigger] iset![x]
}

proof fn one_power_on(reads: Reads, flash: Units<bool>, on: PowerOn<bool>)
    requires
        !(reads is Unsteady),
        one_unit(reads, flash),
        small_code(reads).can_come(flash, on),
    ensures
        ({
            let (code, next) = (small_code(reads), small_code(reads).next(flash, on));
            &&& one_unit(reads, next)
            &&& code.boot_returns(on) && !(on.asks && on.cut is Some) ==> next.can[0]
                == iset![
                on.shown[0] != on.asks,
            ]
            &&& !on.asks && flash.can[0] == iset![on.shown[0]] ==> next.can[0] == flash.can[0]
        }),
{
    let code = small_code(reads);
    let (boot, steps) = ((code.boot)(on.shown), code.steps(on));
    let next = code.next(flash, on);
    assert(flash.can[0].contains(on.shown[0]));
    reveal_with_fuel(Units::after, 3);
    assert(steps.take(0) =~= seq![]);
    if on.asks {
        assert(steps.drop_last() =~= boot);
        assert(steps.last() == (code.request)(on.shown)[0]);
        if !(reads is Steady) {
            assert(steps.take(1) =~= boot);
        }
    }
    if !(reads is Steady) {
        assert(boot.drop_last() =~= seq![]);
    } else if on.cut is Some {
        assert(next.can[0] == iset![on.cut->0.left[0]]);
    } else if on.asks {
        assert(next.can[0] == iset![!on.shown[0]]);
    }
    if code.boot_returns(on) && !(on.asks && on.cut is Some) {
        assert(next.can[0] =~= iset![on.shown[0] != on.asks]);
    }
    if !on.asks && flash.can[0] == iset![on.shown[0]] {
        assert(next.can[0] =~= flash.can[0]);
    }
}

/// The flash after so many power-ons.
spec fn flash_after(reads: Reads, life: Seq<PowerOn<bool>>, i: int) -> Units<bool> {
    small_code(reads).after_life(Units::new(seq![false], reads), life.take(i))
}

proof fn a_life_of_one_unit(reads: Reads, life: Seq<PowerOn<bool>>, i: int)
    requires
        !(reads is Unsteady),
        0 <= i < life.len(),
        small_code(reads).can_live(Units::new(seq![false], reads), life),
    ensures
        one_unit(reads, flash_after(reads, life, i)),
        small_code(reads).can_come(flash_after(reads, life, i), life[i]),
        flash_after(reads, life, i + 1) == small_code(reads).next(
            flash_after(reads, life, i),
            life[i],
        ),
    decreases i,
{
    hide(Code::next);
    hide(Code::can_come);
    if i == 0 {
        assert(life.take(0) =~= seq![]);
        assert(flash_after(reads, life, 0).can[0] == iset![false]);
    } else {
        a_life_of_one_unit(reads, life, i - 1);
        one_power_on(reads, flash_after(reads, life, i - 1), life[i - 1]);
    }
    assert(life.take(i + 1).drop_last() =~= life.take(i));
    assert(life.take(i + 1).last() == life[i]);
}

proof fn the_order_stays(reads: Reads, life: Seq<PowerOn<bool>>, i: int, j: int)
    requires
        !(reads is Unsteady),
        0 <= i < j < life.len(),
        small_code(reads).can_live(Units::new(seq![false], reads), life),
        small_code(reads).boot_returns(life[i]),
        !(life[i].asks && life[i].cut is Some),
        nobody_asks(life.subrange(i + 1, j)),
    ensures
        flash_after(reads, life, j).can[0] == iset![life[i].shown[0] != life[i].asks],
        life[j].shown[0] == (life[i].shown[0] != life[i].asks),
    decreases j,
{
    hide(Code::next);
    a_life_of_one_unit(reads, life, j - 1);
    one_power_on(reads, flash_after(reads, life, j - 1), life[j - 1]);
    if j - 1 > i {
        assert(!life.subrange(i + 1, j)[j - 1 - (i + 1)].asks);
        assert forall|m: int| 0 <= m < life.subrange(i + 1, j - 1).len() implies !(
        #[trigger] life.subrange(i + 1, j - 1)[m]).asks by {
            assert(life.subrange(i + 1, j - 1)[m] == life.subrange(i + 1, j)[m]);
        }
        the_order_stays(reads, life, i, j - 1);
    }
    a_life_of_one_unit(reads, life, j);
    assert(flash_after(reads, life, j).can[0].contains(life[j].shown[0]));
}

pub proof fn small_code_does_as_asked(reads: Reads)
    requires
        !(reads is Unsteady),
    ensures
        small_code(reads).always_does_as_asked(Units::new(seq![false], reads)),
{
    hide(Code::can_live);
    hide(flash_after);
    let code = small_code(reads);
    assert forall|life: Seq<PowerOn<bool>>| #[trigger]
        code.can_live(Units::new(seq![false], reads), life) implies code.does_as_asked(life) by {
        assert forall|i: int, j: int|
            0 <= i < j < life.len() && code.boot_returns(#[trigger] life[i]) && code.boot_returns(
                #[trigger] life[j],
            ) && !(life[i].asks && life[i].cut is Some) && nobody_asks(
                life.subrange(i + 1, j),
            ) implies ((code.order)(life[j].shown) != (code.order)(life[i].shown))
            == life[i].asks by {
            the_order_stays(reads, life, i, j);
        }
    }
}

// A test of the definitions
/// The first theorem in other words. The application asks at most once, right after the first boot. Then
/// a boot that no cut hits gives up. Or two boots return, and either the images have changed places
/// although nobody has asked in the meantime, or they have not, although a request got through.
proof fn a_life_that_goes_wrong<C>(code: Code<C>, holds: Seq<C>) -> (r: (Seq<PowerOn<C>>, int, int))
    ensures
        ({
            let (life, i, j) = r;
            let (one, other) = ((code.order)(life[i].shown), (code.order)(life[j].shown));
            &&& code.can_live(Units::new(holds, Reads::Unsteady), life)
            &&& forall|m: int| 0 < m < life.len() ==> !(#[trigger] life[m]).asks
            &&& 0 <= i <= j < life.len()
            &&& code.boot_returns(life[i]) && code.boot_returns(life[j])
            &&& {
                ||| one is None
                ||| one != other && !life[i].asks
                ||| one == other && i < j && life[i].asks && life[i].cut is None
            }
        }),
{
    hide(Code::can_live);
    no_code_survives_unsteady_reads(code, holds);
    let life = choose|life: Seq<PowerOn<C>>| #[trigger]
        code.can_live(Units::new(holds, Reads::Unsteady), life) && nobody_asks(life.skip(1))
            && !code.does_as_asked(life);
    assert forall|m: int| 0 < m < life.len() implies !(#[trigger] life[m]).asks by {
        assert(life.skip(1)[m - 1] == life[m]);
    }
    if exists|i: int|
        0 <= i < life.len() && code.boot_returns(#[trigger] life[i]) && (code.order)(
            life[i].shown,
        ) is None {
        let i = choose|i: int|
            0 <= i < life.len() && code.boot_returns(#[trigger] life[i]) && (code.order)(
                life[i].shown,
            ) is None;
        (life, i, i)
    } else {
        let (i, j) = choose|i: int, j: int|
            0 <= i < j < life.len() && code.boot_returns(#[trigger] life[i]) && code.boot_returns(
                #[trigger] life[j],
            ) && !(life[i].asks && life[i].cut is Some) && nobody_asks(life.subrange(i + 1, j)) && (
            (code.order)(life[j].shown) != (code.order)(life[i].shown)) != life[i].asks;
        (life, i, j)
    }
}

/// What the second theorem promises for the power-ons `i` and `j` of a life, spelled out. Both boots ran to
/// their end, no request was cut right after the first one, and nobody asked between it and the second one.
spec fn these_two_fit<C>(code: Code<C>, life: Seq<PowerOn<C>>, i: int, j: int) -> bool {
    let ends = |k: int|
        life[k].cut is None || life[k].cut->0.step >= (code.boot)(life[k].shown).len();
    let (one, other) = ((code.order)(life[i].shown), (code.order)(life[j].shown));
    ends(i) && ends(j) && (life[i].asks ==> life[i].cut is None) && (forall|k: int|
        i < k < j ==> !(#[trigger] life[k]).asks) ==> one is Some && other is Some && (one != other)
        == life[i].asks
}

/// The second theorem in other words. With this code any two boots of any life fit together.
proof fn a_life_that_goes_right(reads: Reads) -> (r: (Code<bool>, bool))
    requires
        !(reads is Unsteady),
    ensures
        ({
            let (code, holds) = r;
            forall|life: Seq<PowerOn<bool>>, i: int, j: int|
                code.can_live(Units::new(seq![holds], reads), life) && 0 <= i < j < life.len()
                    ==> #[trigger] these_two_fit(code, life, i, j)
        }),
{
    hide(Code::can_live);
    one_unit_is_enough_otherwise(reads);
    let (code, holds) = choose|code: Code<bool>, holds: bool| #[trigger]
        code.always_does_as_asked(Units::new(seq![holds], reads));
    assert forall|life: Seq<PowerOn<bool>>, i: int, j: int|
        code.can_live(Units::new(seq![holds], reads), life) && 0 <= i < j
            < life.len() implies #[trigger] these_two_fit(code, life, i, j) by {
        assert(code.does_as_asked(life));
        assert(code.boot_returns(life[i]) ==> (code.order)(life[i].shown) is Some);
        let between = life.subrange(i + 1, j);
        assert(forall|k: int| 0 <= k < between.len() ==> #[trigger] between[k] == life[i + 1 + k]);
    }
    (code, holds)
}

/// An example with two units, which show what they hold at first: an erase that is complete, and then a
/// program step on the first unit that a cut hits. In the end a step on it is complete.
proof fn what_a_cut_leaves(reads: Reads, x: int)
    ensures
        ({
            let erase = Step { units: set![0, 1], leaves: |u: int| 0int };
            let write = Step { units: set![0], leaves: |u: int| 1int };
            let erased = Units::new(seq![5, 6], reads).after(seq![erase]);
            let cut = erased.after_cut(write, seq![7, 8]);
            &&& Units::new(seq![5, 6], reads).can_show(seq![x, 6]) == (x == 5)
            &&& erased.can_show(seq![0, 0]) && !erased.can_show(seq![5, 0])
            &&& cut.can_show(seq![x, 0]) == match reads {
                Reads::Unsteady => true,
                Reads::Steady => x == 7,
                Reads::OldOrNew => x == 0 || x == 1,
            }
            &&& cut.can_show(seq![1, x]) ==> x == 0
            &&& cut.after(seq![write]).can_show(seq![x, 0]) == (x == 1)
        }),
{
    reveal_with_fuel(Units::after, 2);
    let erase = Step { units: set![0, 1], leaves: |u: int| 0int };
    let write = Step { units: set![0], leaves: |u: int| 1int };
    let erased = Units::new(seq![5, 6], reads).after(seq![erase]);
    let cut = erased.after_cut(write, seq![7, 8]);
    assert(seq![erase].drop_last() =~= seq![]);
    assert(seq![write].drop_last() =~= seq![]);
    assert(seq![x, 0][0] == x && seq![x, 0][1] == 0);
    assert(seq![1, x][0] == 1 && seq![1, x][1] == x);
    assert(seq![5int, 0][0] == 5);
}

/// With old or new, reads are not steady. The second and the third power-on of this life show something
/// else, although nobody asks after the first one and no step is complete between them.
proof fn old_or_new_is_not_steady() -> (life: Seq<PowerOn<bool>>)
    ensures
        small_code(Reads::OldOrNew).can_live(Units::new(seq![false], Reads::OldOrNew), life),
        life.len() == 3,
        !life[1].asks && life[1].cut is Some && life[1].cut->0.step == 0,
        life[1].shown != life[2].shown,
{
    let (code, flash) = (small_code(Reads::OldOrNew), Units::new(seq![false], Reads::OldOrNew));
    let left = seq![];
    let first = PowerOn { shown: seq![false], asks: true, cut: Some(Cut { step: 1, left }) };
    let second = PowerOn { shown: seq![true], asks: false, cut: Some(Cut { step: 0, left }) };
    let third = PowerOn { shown: seq![false], asks: false, cut: None };
    reveal_with_fuel(Units::after, 3);
    assert(code.steps(first).take(1) =~= (code.boot)(first.shown));
    assert((code.boot)(first.shown).drop_last() =~= seq![]);
    assert(code.steps(second).take(0) =~= seq![]);
    one_day(code, flash, first);
    one_day_more(code, flash, seq![first], second);
    assert(seq![first].push(second) =~= seq![first, second]);
    assert(code.after_life(flash, seq![first, second]).can[0].contains(third.shown[0]));
    one_day_more(code, flash, seq![first, second], third);
    let life = seq![first, second, third];
    assert(seq![first, second].push(third) =~= life);
    assert(second.shown[0] != third.shown[0]);
    life
}

} // verus!
