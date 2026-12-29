//! The steps of the proofs in `trial_theorems.rs`. Nobody has to read them. This module exists only for
//! the prover.
use crate::floor::*;
use crate::lemmas::layout_fits;
use crate::marks::*;
use crate::model::*;
use crate::slots::Slots;
use crate::theorems::Layout;
use crate::trial::*;
use crate::trial_theorems::*;
use vstd::prelude::*;

verus! {

/// The trial and the lowest version, if there is one, fit the flash and do not share a sector.
pub open spec fn both_fit<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    m: Memory<W>,
) -> bool {
    &&& trial.fits(m)
    &&& floor matches Some(floor) ==> floor.fits(m) && apart(trial, floor)
}

pub open spec fn apart<const W: usize>(trial: &Trial<W>, floor: &Floor) -> bool {
    forall|s: int| #[trigger]
        Marks::<W>::sectors(&floor.marks).contains(s) ==> !trial.slots.owns(s) && !Marks::<
            W,
        >::sectors(&trial.marks).contains(s)
}

/// At most the sectors of the trial and of the lowest version have changed.
pub open spec fn rest_is_same<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    before: Memory<W>,
    after: Memory<W>,
) -> bool {
    &&& after.len() == before.len()
    &&& forall|s: int|
        0 <= s < before.len() && !trial.slots.owns(s) && !Marks::<W>::sectors(
            &trial.marks,
        ).contains(s) && (floor matches Some(floor) ==> !Marks::<W>::sectors(&floor.marks).contains(
            s,
        )) ==> #[trigger] after[s] == before[s]
}

/// The trial has worked. The lowest version has not changed.
pub proof fn trial_worked<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    before: Memory<W>,
    after: Memory<W>,
)
    requires
        both_fit(trial, floor, before),
        trial.fits(after),
        trial.elsewhere(after) == trial.elsewhere(before),
    ensures
        both_fit(trial, floor, after),
        rest_is_same(trial, floor, before, after),
        floor matches Some(floor) ==> floor.version(after) == floor.version(before),
{
    assert(trial.elsewhere(before).len() == before.len());
    assert(trial.elsewhere(after).len() == after.len());
    assert forall|s: int|
        0 <= s < before.len() && !trial.slots.owns(s) && !Marks::<W>::sectors(
            &trial.marks,
        ).contains(s) implies #[trigger] after[s] == before[s] by {
        assert(trial.elsewhere(before)[s] == Some(before[s]));
        assert(trial.elsewhere(after)[s] == Some(after[s]));
    }
    if let Some(floor) = floor {
        Marks::<W>::in_range(&floor.marks, before);
        Marks::<W>::own_sectors_are_enough(&floor.marks, before, after);
    }
}

/// The lowest version has worked. The trial has not changed.
pub proof fn floor_worked<const W: usize>(
    trial: &Trial<W>,
    floor: &Floor,
    before: Memory<W>,
    after: Memory<W>,
)
    requires
        both_fit(trial, Some(floor), before),
        floor.fits(after),
        only_changed_in(before, after, Marks::<W>::sectors(&floor.marks)),
    ensures
        both_fit(trial, Some(floor), after),
        rest_is_same(trial, Some(floor), before, after),
        trial.on_trial(after) == trial.on_trial(before),
        here(trial, after) == here(trial, before),
{
    Marks::<W>::in_range(&trial.marks, before);
    Marks::<W>::own_sectors_are_enough(&trial.marks, before, after);
    let k = match trial.job(before) {
        None => 0,
        Some(k) => k,
    };
    if k < trial.half() {
        trial.slots.homes_are_enough(before, after, k);
    } else {
        trial.slots.homes_are_enough(before, after, k - trial.half());
    }
}

/// From a list without duplicates to a trial that fits the flash.
pub proof fn trial_fits<const W: usize>(
    logs: [u32; 2],
    pointer: u32,
    m: Memory<W>,
    slots: Slots,
    units: u32,
)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(m, slots),
        6 * slots.len <= u32::MAX,
        m.len() <= u32::MAX,
        forall|s: int| 0 <= s < m.len() ==> (#[trigger] m[s]).len() == units,
    ensures
        ({
            let marks = TwoLogs { logs, pointer, steps: (6 * slots.len) as u32, units };
            let trial = Trial { slots, marks, units };
            trial.fits(m) && works_in(&trial, (Layout::TwoLogs { logs, pointer }).used(slots))
        }),
{
    layout_fits(Layout::TwoLogs { logs, pointer }, m, slots, units);
    let short = TwoLogs { logs, pointer, steps: (3 * slots.len) as u32, units };
    let marks = TwoLogs { logs, pointer, steps: (6 * slots.len) as u32, units };
    assert(Marks::<W>::sectors(&short) == Marks::<W>::sectors(&marks));
}

/// The trial works in these sectors only.
pub open spec fn works_in<const W: usize>(trial: &Trial<W>, used: Seq<int>) -> bool {
    &&& forall|s: int| #[trigger] trial.slots.owns(s) ==> used.contains(s)
    &&& forall|s: int| #[trigger] Marks::<W>::sectors(&trial.marks).contains(s) ==> used.contains(s)
}

/// From a list without duplicates to a trial and a lowest version that do not share a sector.
pub proof fn places_fit<const W: usize>(m: Memory<W>, places: Places, units: u32)
    requires
        places.fit(m),
        m.len() <= u32::MAX,
        forall|s: int| 0 <= s < m.len() ==> (#[trigger] m[s]).len() == units,
    ensures
        ({
            let Places { slots, logs, pointer, records, record_pointer } = places;
            let marks = TwoLogs { logs, pointer, steps: (6 * slots.len) as u32, units };
            let trial = Trial { slots, marks, units };
            let marks = TwoLogs { logs: records, pointer: record_pointer, steps: u32::MAX, units };
            let floor = Floor { marks };
            &&& both_fit(&trial, Some(&floor), m)
            &&& works_in(&trial, places.used())
            &&& forall|s: int| #[trigger]
                Marks::<W>::sectors(&floor.marks).contains(s) ==> places.used().contains(s)
        }),
{
    let Places { slots, logs, pointer, records, record_pointer } = places;
    trial_fits(logs, pointer, m, slots, units);
    let first = (Layout::TwoLogs { logs, pointer }).used(slots);
    let all = places.used();
    let n = first.len() as int;
    assert(all[n] == records[0] && all[n + 1] == records[1] && all[n + 2] == record_pointer);
    assert forall|s: int| first.contains(s) implies all.contains(s) && s != records[0] && s
        != records[1] && s != record_pointer by {
        let i = choose|i: int| 0 <= i < n && first[i] == s;
        assert(all[i] == s);
    }
}

/// What the theorems promise for the sectors that are not in use.
pub proof fn rest_is_untouched<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    before: Memory<W>,
    after: Memory<W>,
    used: Seq<int>,
)
    requires
        rest_is_same(trial, floor, before, after),
        works_in(trial, used),
        floor matches Some(floor) ==> forall|s: int| #[trigger]
            Marks::<W>::sectors(&floor.marks).contains(s) ==> used.contains(s),
    ensures
        untouched_but(before, after, used),
{
}

/// Which images are in the slots when a boot got through.
pub proof fn in_the_slots<const W: usize>(trial: &Trial<W>, m: Memory<W>)
    requires
        trial.fits(m),
        trial.meaning(m).phase is Idle || trial.on_trial(m),
    ensures
        ({
            let (now, Slots { a, b, len, .. }) = (trial.meaning(m), trial.slots);
            if now.phase is Idle {
                now.a == image(m, a, len) && now.b == image(m, b, len)
            } else {
                now.a == image(m, b, len) && now.b == image(m, a, len)
            }
        }),
{
    trial.seams(m);
}

/// How many exchanges are still to come if nobody confirms.
pub open spec fn still_to_come(phase: Phase) -> int {
    match phase {
        Phase::Idle => 0,
        Phase::Due => 2,
        Phase::Back => 1,
    }
}

pub open spec fn no_wish() -> Wish {
    Wish { confirms: false, asks: false }
}

/// A moment at which nothing is on trial and nobody wishes anything.
pub open spec fn at_rest<const W: usize>(
    flash: Memory<W>,
    cuts_left: nat,
    number: int,
    runs: bool,
) -> Moment<W> {
    Moment {
        number,
        cuts_left,
        flash,
        is_on_trial: false,
        runs,
        wish: no_wish(),
        is_kept: true,
        written: flash,
        got_through: true,
    }
}

/// The time before the first power-on, as if it was a moment.
pub open spec fn before_the_first<const W: usize>(flash: Memory<W>, cuts_left: nat) -> Moment<W> {
    at_rest(flash, cuts_left, -1, true)
}

/// What the flash means for the trial, whatever the other sectors hold.
pub open spec fn here<const W: usize>(trial: &Trial<W>, m: Memory<W>) -> Meant<W> {
    Meant { elsewhere: Seq::empty(), ..trial.meaning(m) }
}

/// What a boot has made of the images.
pub open spec fn booted<const W: usize>(
    trial: &Trial<W>,
    before: Memory<W>,
    after: Memory<W>,
    got_through: bool,
) -> bool {
    let (then, means) = (here(trial, before), here(trial, after));
    match then.phase {
        Phase::Idle => means == then,
        Phase::Due => {
            ||| !got_through && means == then
            ||| trial.on_trial(after) && means == Trial::later(then, Phase::Back)
        },
        Phase::Back => {
            ||| !got_through && means == then
            ||| means == Trial::later(then, Phase::Idle)
        },
    }
}

/// What the boot loader has made of the lowest version. If it got through, `runs` says whether the
/// image in slot A may run.
pub open spec fn raised<const W: usize>(
    trial: &Trial<W>,
    floor: &Floor,
    before: Memory<W>,
    after: Memory<W>,
    runs: Option<bool>,
) -> bool {
    let (low, high) = (floor.version(before), floor.version(after));
    let kept = version(trial.meaning(after).a);
    &&& low <= high
    &&& high == low || high == kept
    &&& runs matches Some(runs) ==> {
        &&& kept <= Floor::LARGEST ==> kept <= high
        &&& runs == (high <= version_in_a(after, trial.slots) <= Floor::LARGEST)
    }
}

/// What the image in slot A has done at this moment has made this flash.
pub open spec fn has_made<const W: usize>(
    trial: &Trial<W>,
    now: Moment<W>,
    after: Memory<W>,
    cuts_left: nat,
) -> bool {
    let (then, means) = (here(trial, now.written), here(trial, after));
    let cuts: int = if now.got_through {
        0
    } else {
        1
    };
    &&& is_right(now, trial.slots)
    &&& cuts_left + cuts == now.cuts_left
    &&& after.len() == now.written.len()
    &&& if now.is_kept {
        &&& then.phase is Idle
        &&& {
            ||| now.wish.asks && means == Trial::later(then, Phase::Due)
            ||| !(now.wish.asks && now.got_through) && means == then
        }
    } else {
        &&& trial.on_trial(now.written)
        &&& {
            ||| means == then
            ||| now.wish.confirms && means == Trial::confirmed(then)
        }
    }
}

/// The life up to now, before the power-on with this number. Since the last moment the flash means what
/// can have become of it.
#[verifier::opaque]
pub open spec fn goes_on<const W: usize>(
    trial: &Trial<W>,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    now: Memory<W>,
    cuts_left: nat,
    number: int,
) -> bool {
    let last = life.last();
    let then = here(trial, last.written);
    let means = here(trial, now);
    let missing = number - last.number - 1;
    let cut_wishes: int = if last.got_through {
        0
    } else {
        1
    };
    &&& life.len() > 0
    &&& forall|i: int|
        0 < i < life.len() ==> next_boot(life[i - 1], #[trigger] life[i], trial.slots)
    &&& forall|i: int|
        0 < i < life.len() ==> is_right(#[trigger] life[i], trial.slots) && life[i].wish == wish_at(
            wishes,
            life[i],
        )
    &&& is_right(last, trial.slots)
    &&& last.written.len() == now.len()
    &&& missing >= 0
    &&& missing + cut_wishes == last.cuts_left - cuts_left
    &&& if last.is_kept {
        &&& then.phase is Idle
        &&& {
            ||| last.wish.asks && means == Trial::later(then, Phase::Due)
            ||| last.wish.asks && cuts_left < last.cuts_left && means == Trial::later(
                then,
                Phase::Back,
            )
            ||| (last.wish.asks ==> cuts_left < last.cuts_left) && means == then
        }
    } else {
        &&& trial.on_trial(last.written)
        &&& {
            ||| means == then
            ||| means == Trial::later(then, Phase::Idle)
            ||| last.wish.confirms && means == Trial::confirmed(then)
        }
    }
}

/// What the versions of the images have to do with each other, up to now.
#[verifier::opaque]
pub open spec fn kept_so_far<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    life: Seq<Moment<W>>,
    now: Memory<W>,
) -> bool {
    let slots = trial.slots;
    &&& forall|i: int|
        0 < i < life.len() ==> (#[trigger] life[i]).runs == (floor is None || may_run(
            life[i],
            slots,
        ))
    &&& floor matches Some(floor) ==> {
        let kept = version(trial.meaning(now).a);
        &&& floor.version(now) <= kept <= Floor::LARGEST
        &&& forall|i: int|
            0 < i < life.len() && (#[trigger] life[i]).is_kept ==> version_in_a(
                life[i].flash,
                slots,
            ) <= kept
        &&& forall|i: int, j: int|
            0 < i < j < life.len() && (#[trigger] life[i]).is_kept && (#[trigger] life[j]).runs
                ==> version_in_a(life[i].flash, slots) <= version_in_a(life[j].flash, slots)
    }
}

pub proof fn life_begins<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    wishes: Seq<Wish>,
    flash: Memory<W>,
    cuts_left: nat,
)
    requires
        both_fit(trial, floor, flash),
        trial.meaning(flash).phase is Idle,
        floor matches Some(floor) ==> floor.version(flash) == 0 && version_in_a(flash, trial.slots)
            <= Floor::LARGEST,
    ensures
        ({
            let life = seq![before_the_first(flash, cuts_left)];
            &&& goes_on(trial, life, wishes, flash, cuts_left, 0)
            &&& kept_so_far(trial, floor, life, flash)
        }),
{
    reveal(goes_on);
    reveal(kept_so_far);
    in_the_slots(trial, flash);
}

/// A power-on that was not cut has found what `next_boot` says, and what the image did then leaves the
/// flash as `goes_on` says.
pub proof fn one_more_moment<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    before: Memory<W>,
    now: Moment<W>,
    after: Memory<W>,
    cuts_left: nat,
)
    requires
        trial.fits(before),
        trial.fits(now.flash),
        now.flash.len() == before.len(),
        goes_on(trial, life, wishes, before, now.cuts_left, now.number),
        kept_so_far(trial, floor, life, before),
        booted(trial, before, now.flash, true),
        now.is_on_trial == trial.meaning(before).phase is Due,
        match floor {
            Some(floor) => raised(trial, floor, before, now.flash, Some(now.runs)) && floor.version(
                after,
            ) == floor.version(now.flash),
            None => now.runs,
        },
        now.wish == wish_at(wishes, now),
        has_made(trial, now, after, cuts_left),
    ensures
        goes_on(trial, life.push(now), wishes, after, cuts_left, now.number + 1),
        kept_so_far(trial, floor, life.push(now), after),
{
    let longer = life.push(now);
    let n = life.len() as int;
    assert(longer[n] == now);
    assert(forall|i: int| 0 <= i < n ==> #[trigger] longer[i] == life[i]);
    assert(next_boot(life.last(), now, trial.slots)) by {
        reveal(goes_on);
        trial.seams(before);
        trial.seams(now.flash);
        trial.seams(life.last().written);
    }
    assert(goes_on(trial, longer, wishes, after, cuts_left, now.number + 1)) by {
        reveal(goes_on);
        assert forall|i: int| 0 < i < longer.len() implies next_boot(
            longer[i - 1],
            #[trigger] longer[i],
            trial.slots,
        ) by {
            if i < n {
                assert(longer[i - 1] == life[i - 1]);
            }
        }
    }
    assert(kept_so_far(trial, floor, longer, after)) by {
        reveal(kept_so_far);
        in_the_slots(trial, now.flash);
        trial.seams(now.written);
    }
}

/// A power-on that was cut leaves the flash as `goes_on` says.
pub proof fn a_power_on_was_cut<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    before: Memory<W>,
    cuts_left: nat,
    after: Memory<W>,
    number: int,
)
    requires
        goes_on(trial, life, wishes, before, cuts_left, number),
        kept_so_far(trial, floor, life, before),
        cuts_left > 0,
        after.len() == before.len(),
        booted(trial, before, after, false),
        floor matches Some(floor) ==> raised(trial, floor, before, after, None),
    ensures
        goes_on(trial, life, wishes, after, (cuts_left - 1) as nat, number + 1),
        kept_so_far(trial, floor, life, after),
{
    reveal(goes_on);
    reveal(kept_so_far);
}

/// The time before the first power-on was only an aid.
pub proof fn the_first_is_left_out<const W: usize>(
    trial: &Trial<W>,
    floor: Option<&Floor>,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    now: Memory<W>,
    cuts_left: nat,
    number: int,
)
    requires
        goes_on(trial, life, wishes, now, cuts_left, number),
        kept_so_far(trial, floor, life, now),
        life.len() > 1,
        life[0] == before_the_first(life[0].flash, life[0].cuts_left),
    ensures
        ({
            let (first, rest, slots) = (life[0], life.drop_first(), trial.slots);
            &&& rest.len() > 0
            &&& 0 <= rest[0].number <= first.cuts_left - rest[0].cuts_left
            &&& in_place(first.flash, rest[0].flash, slots.a, slots.b, slots.len)
            &&& !rest[0].is_on_trial
            &&& forall|i: int|
                0 < i < rest.len() ==> next_boot(rest[i - 1], #[trigger] rest[i], slots)
            &&& forall|i: int|
                0 <= i < rest.len() ==> is_right(#[trigger] rest[i], slots) && rest[i].wish
                    == wish_at(wishes, rest[i])
            &&& forall|i: int|
                0 <= i < rest.len() ==> (#[trigger] rest[i]).runs == (floor is None || may_run(
                    rest[i],
                    slots,
                ))
            &&& floor is Some ==> forall|i: int, j: int|
                0 <= i < j < rest.len() && (#[trigger] rest[i]).is_kept && (#[trigger] rest[j]).runs
                    ==> version_in_a(rest[i].flash, slots) <= version_in_a(rest[j].flash, slots)
        }),
{
    reveal(goes_on);
    reveal(kept_so_far);
    let rest = life.drop_first();
    assert(forall|i: int| 0 <= i < rest.len() ==> #[trigger] rest[i] == life[i + 1]);
    assert(next_boot(life[0], life[1], trial.slots));
}

} // verus!
