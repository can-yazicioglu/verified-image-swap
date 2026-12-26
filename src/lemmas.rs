//! What the proofs in `theorems.rs` need. Nobody has to read this file to know what is proved.
use crate::flash::*;
use crate::marks::*;
use crate::model::*;
use crate::slots::Slots;
use crate::swap::*;
use crate::theorems::*;
use vstd::prelude::*;

verus! {

/// The swap works in these sectors only.
pub open spec fn works_in<const W: usize, M: Marks<W>>(swap: &Swap<W, M>, used: Seq<int>) -> bool {
    &&& forall|s: int| #[trigger] swap.slots.owns(s) ==> used.contains(s)
    &&& forall|s: int| #[trigger] swap.marks.sectors().contains(s) ==> used.contains(s)
}

pub proof fn rest_is_untouched<const W: usize, M: Marks<W>>(
    swap: &Swap<W, M>,
    before: Memory<W>,
    after: Memory<W>,
    used: Seq<int>,
)
    requires
        swap.elsewhere(after) == swap.elsewhere(before),
        works_in(swap, used),
    ensures
        untouched_but(before, after, used),
{
    assert(swap.elsewhere(before).len() == before.len());
    assert(swap.elsewhere(after).len() == after.len());
    assert forall|s: int| 0 <= s < before.len() && !used.contains(s) implies #[trigger] after[s]
        == before[s] by {
        assert(!swap.slots.owns(s) && !swap.marks.sectors().contains(s));
        assert(swap.elsewhere(before)[s] == Some(before[s]));
        assert(swap.elsewhere(after)[s] == Some(after[s]));
    }
}

/// From a list without duplicates to a swap that fits the flash.
pub proof fn layout_fits<const W: usize>(layout: Layout, m: Memory<W>, slots: Slots, units: u32)
    requires
        layout.fits(m, slots),
        m.len() <= u32::MAX,
        forall|s: int| 0 <= s < m.len() ==> (#[trigger] m[s]).len() == units,
    ensures
        ({
            let steps = (3 * slots.len) as u32;
            let used = layout.used(slots);
            match layout {
                Layout::FlagAndMarks { marks, flag } => {
                    let swap = Swap { slots, marks: FlagAndMarks { marks, flag, steps }, units };
                    swap.fits(m) && works_in(&swap, used)
                },
                Layout::RotatingRecords { records } => {
                    let swap = Swap { slots, marks: RotatingRecords { records, steps }, units };
                    swap.fits(m) && works_in(&swap, used)
                },
                Layout::TwoLogs { logs, pointer } => {
                    let marks = TwoLogs { logs, pointer, steps, units };
                    let swap = Swap { slots, marks, units };
                    swap.fits(m) && works_in(&swap, used)
                },
            }
        }),
{
    let Slots { a, b, scratch, len } = slots;
    let used = layout.used(slots);
    assert forall|s: int| #[trigger] slots.owns(s) implies 0 <= s < m.len() && used.contains(s)
        && exists|i: int| 0 <= i <= 2 * len && #[trigger] used[i] == s by {
        if a <= s < a + len {
            assert(used[s - a] == s);
        } else if b <= s < b + len {
            assert(used[len + s - b] == s);
        } else {
            assert(used[2 * len] == s);
        }
    }
    assert(used[len - 1] == a + len - 1);
    assert(used[2 * len - 1] == b + len - 1);
    if !(a + len <= b || b + len <= a) {
        let s = if a <= b {
            b
        } else {
            a
        };
        assert(used[s - a] == s && used[len + s - b] == s);
        assert(false);
    }
    if a <= scratch < a + len {
        assert(used[scratch - a] == scratch && used[2 * len] == scratch);
        assert(false);
    }
    if b <= scratch < b + len {
        assert(used[len + scratch - b] == scratch && used[2 * len] == scratch);
        assert(false);
    }
    // The marks come last in the list.

    let marks = layout.mark_sectors();
    assert forall|i: int| 0 <= i < marks.len() implies used[2 * len + 1 + i] == #[trigger] marks[i]
        && !slots.owns(marks[i]) by {
        let at = 2 * len + 1 + i;
        assert(used[at] == marks[i]);
        assert(forall|j: int| 0 <= j <= 2 * len ==> #[trigger] used[j] != used[at]);
    }
    match layout {
        Layout::FlagAndMarks { marks: sector, flag } => {
            assert(marks[0] == sector && marks[1] == flag);
        },
        Layout::RotatingRecords { records } => {
            assert(marks[0] == records[0] && marks[1] == records[1] && marks[2] == records[2]);
        },
        Layout::TwoLogs { logs, pointer } => {
            assert(marks[0] == logs[0] && marks[1] == logs[1] && marks[2] == pointer);
        },
    }
}

pub open spec fn as_wished<const W: usize>(day: Day<W>, wishes: Seq<bool>) -> bool {
    &&& day.number >= 0
    &&& day.request is NotMade <==> !(day.number < wishes.len() && wishes[day.number])
}

/// The days up to now, before the power-on with this number. The flash means what the last request can
/// have made of it.
pub open spec fn goes_on<const W: usize, M: Marks<W>>(
    swap: &Swap<W, M>,
    days: Seq<Day<W>>,
    wishes: Seq<bool>,
    now: Memory<W>,
    cuts_left: nat,
    number: int,
) -> bool {
    let last = days.last();
    let then = swap.meaning(last.written);
    let missing = number - last.number - 1;
    let cut_requests: int = if last.request is Cut {
        1
    } else {
        0
    };
    &&& days.len() > 0
    &&& forall|i: int|
        1 <= i < days.len() ==> leads_to(days[i - 1], #[trigger] days[i], swap.slots) && as_wished(
            days[i],
            wishes,
        )
    &&& swap.recoverable(now)
    &&& swap.elsewhere(now) == swap.elsewhere(days[0].flash)
    &&& only_image_changed(last.flash, last.written, swap.slots.b, swap.slots.len)
    &&& missing >= 0
    &&& missing + cut_requests == last.cuts_left - cuts_left
    &&& !then.due
    &&& {
        ||| !(last.request is Complete) && swap.meaning(now) == then
        ||| !(last.request is NotMade) && swap.meaning(now) == then.asked()
        ||| !(last.request is NotMade) && swap.meaning(now) == then.asked().swapped()
    }
}

/// A boot that got through has found what the day before led to.
pub proof fn one_more_day<const W: usize, M: Marks<W>>(
    swap: &Swap<W, M>,
    days: Seq<Day<W>>,
    wishes: Seq<bool>,
    day: Day<W>,
)
    requires
        goes_on(swap, days, wishes, day.flash, day.cuts_left, day.number),
        !swap.meaning(day.flash).due,
    ensures
        leads_to(days.last(), day, swap.slots),
{
    let last = days.last();
    swap.slots.first_and_last(last.written);
    swap.slots.first_and_last(day.flash);
    assert(swap.elsewhere(last.written).len() == last.written.len());
    assert(swap.elsewhere(day.flash).len() == day.flash.len());
}

pub proof fn price_in_numbers<const W: usize, M: Marks<W>>(swap: &Swap<W, M>, steps: int)
    ensures
        swap.marks.mark_cost() == 0 ==> swap.price(steps) == steps,
        swap.marks.mark_cost() == 1 ==> swap.price(steps) == 2 * steps,
{
    let each = 1 + swap.marks.mark_cost();
    assert(each == 1 ==> each * steps == steps) by (nonlinear_arith);
    assert(each == 2 ==> each * steps == 2 * steps) by (nonlinear_arith);
}

/// The price of a cut: at most what one attempt costs. For a boot that is getting ready again, and
/// the step that the cut has hit.
pub open spec fn price_of_a_cut<const W: usize, M: Marks<W>>(marks: M) -> int {
    let a = marks.format_cost() as int;
    let b = marks.request_cost() as int;
    let c = (marks.resume_cost() + 1 + marks.mark_cost()) as int;
    if a >= b && a >= c {
        a
    } else if b >= c {
        b
    } else {
        c
    }
}

/// The erases since `before` are at most `plan`, and `price_of_a_cut` for each cut on the way.
pub open spec fn paid<const W: usize, M: Marks<W>>(
    marks: M,
    before: Run,
    after: Run,
    plan: int,
) -> bool {
    &&& after.contract == before.contract
    &&& after.cuts_left <= before.cuts_left
    &&& after.erases <= before.erases + plan + price_of_a_cut(marks) * (before.cuts_left
        - after.cuts_left)
}

/// One more attempt adds up: `extra` for progress that stays, and `price_of_a_cut` if it was cut.
pub proof fn one_more_attempt<const W: usize, M: Marks<W>>(
    marks: M,
    first: Run,
    before: Run,
    after: Run,
    plan: int,
    extra: int,
)
    requires
        paid(marks, first, before, plan),
        after.contract == before.contract,
        ({
            ||| after.cuts_left == before.cuts_left && after.erases <= before.erases + extra
            ||| after.cuts_left < before.cuts_left && after.erases <= before.erases + extra
                + price_of_a_cut(marks)
        }),
    ensures
        paid(marks, first, after, plan + extra),
{
    let each = price_of_a_cut(marks);
    let (x, y) = (first.cuts_left - before.cuts_left, first.cuts_left - after.cuts_left);
    if x < y {
        assert(each * y >= each * x + each) by (nonlinear_arith)
            requires
                x < y,
                each >= 0,
        ;
    }
}

} // verus!
