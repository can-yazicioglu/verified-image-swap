//! What the proofs add up to. This module exists only for the prover.
//!
//! The functions here are programs that nobody runs. Each one plays a story with a device whose
//! power fails whenever it likes, and its `ensures` clause is the theorem. The prover checks the
//! story for every device that keeps the promises of `flash.rs`.
use crate::flash::*;
use crate::marks::*;
use crate::model::*;
use crate::slots::Slots;
use crate::swap::*;
use vstd::prelude::*;

verus! {

/// The three layouts, with the sectors that hold the marks.
#[verus::trusted]
pub enum Layout {
    FlagAndMarks { marks: u32, flag: u32 },
    RotatingRecords { records: [u32; 3] },
    TwoLogs { logs: [u32; 2], pointer: u32 },
}

#[verus::trusted]
impl Layout {
    /// The table of results. The one pair that is missing has a counterexample.
    pub open spec fn holds_under(self, contract: Contract) -> bool {
        match self {
            Layout::FlagAndMarks { .. } => contract is ZeroRetry,
            Layout::RotatingRecords { .. } => true,
            Layout::TwoLogs { .. } => true,
        }
    }

    /// The most erases that one update of `len` sectors needs if it is cut `cuts` times. The first
    /// term is the copying, the second one the marks, format and request included.
    pub open spec fn price(self, len: int, cuts: int) -> int {
        match self {
            Layout::FlagAndMarks { .. } => 3 * len + 3 + 2 * cuts,
            Layout::RotatingRecords { .. } => 3 * len + (3 * len + 4) + 3 * cuts,
            Layout::TwoLogs { .. } => 3 * len + 6 + 3 * cuts,
        }
    }

    pub open spec fn mark_sectors(self) -> Seq<int> {
        match self {
            Layout::FlagAndMarks { marks, flag } => seq![marks as int, flag as int],
            Layout::RotatingRecords { records } => seq![
                records[0] as int,
                records[1] as int,
                records[2] as int,
            ],
            Layout::TwoLogs { logs, pointer } => seq![
                logs[0] as int,
                logs[1] as int,
                pointer as int,
            ],
        }
    }

    /// All sectors exist, none is used twice, and the marks have room.
    pub open spec fn fits<const W: usize>(self, m: Memory<W>, slots: Slots) -> bool {
        let Slots { a, b, scratch, len } = slots;
        let used = Seq::new(len as nat, |i: int| a + i) + Seq::new(len as nat, |i: int| b + i)
            + seq![scratch as int] + self.mark_sectors();
        &&& 1 <= len <= u32::MAX / 3
        &&& used.no_duplicates()
        &&& forall|i: int| 0 <= i < used.len() ==> 0 <= #[trigger] used[i] < m.len()
        &&& match self {
            Layout::FlagAndMarks { marks, .. } => W >= 1 && m[marks as int].len() >= 3 * len,
            Layout::RotatingRecords { records } => W >= 4 && m[records[0] as int].len() >= 1,
            Layout::TwoLogs { logs, .. } => W >= 4 && m[logs[0] as int].len() >= 2,
        }
    }
}

/// One update, from two images to the same images exchanged: format the marks, ask for a swap,
/// boot. Each of these runs can be cut at any point, also one that recovers from an earlier cut.
/// The program goes on until each of them has got through once, and it always ends.
///
/// The price of `TwoLogs` counts on room for a mark per step in one log. Without that room the
/// layout also works, with more erases.
#[verus::trusted(spec)]
pub fn one_update<const W: usize, D: Device<W>>(device: &mut D, slots: Slots, layout: Layout)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        exchanged(old(device)@, final(device)@, slots.a, slots.b, slots.len),
        (layout matches Layout::TwoLogs { logs, .. } ==> 3 * slots.len < old(
            device,
        )@[logs[0] as int].len()) ==> {
            let cuts = old(device).run().cuts_left - final(device).run().cuts_left;
            final(device).run().erases <= old(device).run().erases + layout.price(
                slots.len as int,
                cuts,
            )
        },
{
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    let ghost steps = (3 * slots.len) as u32;
    proof {
        sectors_are_apart(layout, device@, slots);
    }
    match layout {
        Layout::FlagAndMarks { marks, flag } => {
            let ghost marks_and_flag = FlagAndMarks { marks, flag, steps };
            assert(Swap { slots, marks: marks_and_flag, units }.fits(device@));
            let made = Swap::with_flag_and_marks(device, slots, marks, flag);
            assert(made is Some);
            if let Some(swap) = made {
                exchange(&swap, device);
                proof {
                    in_figures(&swap, 3 * slots.len);
                }
            }
        },
        Layout::RotatingRecords { records } => {
            assert(Swap { slots, marks: RotatingRecords { records, steps }, units }.fits(device@));
            let made = Swap::with_rotating_records(device, slots, records);
            assert(made is Some);
            if let Some(swap) = made {
                exchange(&swap, device);
                proof {
                    in_figures(&swap, 3 * slots.len);
                }
            }
        },
        Layout::TwoLogs { logs, pointer } => {
            assert(Swap { slots, marks: TwoLogs { logs, pointer, steps, units }, units }.fits(
                device@,
            ));
            let made = Swap::with_two_logs(device, slots, logs, pointer);
            assert(made is Some);
            if let Some(swap) = made {
                exchange(&swap, device);
                proof {
                    in_figures(&swap, 3 * slots.len);
                }
            }
        },
    }
}

/// Any life of a device. At every power-on it boots, and if the boot gets through, the application
/// may ask for a swap: `wishes` says at which power-on it does. Every boot and every request can
/// be cut. In the end one more boot gets through.
///
/// Whatever happened, both images are complete. If nobody ever asked, they are where they were.
#[verus::trusted(spec)]
pub fn any_life<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    layout: Layout,
    wishes: &[bool],
)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        ({
            ||| in_place(old(device)@, final(device)@, slots.a, slots.b, slots.len)
            ||| exchanged(old(device)@, final(device)@, slots.a, slots.b, slots.len)
        }),
        (forall|i: int| 0 <= i < wishes@.len() ==> !#[trigger] wishes@[i]) ==> in_place(
            old(device)@,
            final(device)@,
            slots.a,
            slots.b,
            slots.len,
        ),
{
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    let ghost steps = (3 * slots.len) as u32;
    proof {
        sectors_are_apart(layout, device@, slots);
    }
    match layout {
        Layout::FlagAndMarks { marks, flag } => {
            let ghost marks_and_flag = FlagAndMarks { marks, flag, steps };
            assert(Swap { slots, marks: marks_and_flag, units }.fits(device@));
            let made = Swap::with_flag_and_marks(device, slots, marks, flag);
            assert(made is Some);
            if let Some(swap) = made {
                live(&swap, device, wishes);
            }
        },
        Layout::RotatingRecords { records } => {
            assert(Swap { slots, marks: RotatingRecords { records, steps }, units }.fits(device@));
            let made = Swap::with_rotating_records(device, slots, records);
            assert(made is Some);
            if let Some(swap) = made {
                live(&swap, device, wishes);
            }
        },
        Layout::TwoLogs { logs, pointer } => {
            assert(Swap { slots, marks: TwoLogs { logs, pointer, steps, units }, units }.fits(
                device@,
            ));
            let made = Swap::with_two_logs(device, slots, logs, pointer);
            assert(made is Some);
            if let Some(swap) = made {
                live(&swap, device, wishes);
            }
        },
    }
}

/// From a list without duplicates to sectors that do not overlap.
proof fn sectors_are_apart<const W: usize>(layout: Layout, m: Memory<W>, slots: Slots)
    requires
        layout.fits(m, slots),
        m.len() <= u32::MAX,
    ensures
        slots.fit(m.len() as int),
        forall|i: int|
            0 <= i < layout.mark_sectors().len() ==> {
                let s = #[trigger] layout.mark_sectors()[i];
                0 <= s < m.len() && !slots.owns(s)
            },
        layout.mark_sectors().no_duplicates(),
{
    let Slots { a, b, scratch, len } = slots;
    let used = Seq::new(len as nat, |i: int| a + i) + Seq::new(len as nat, |i: int| b + i) + seq![
        scratch as int,
    ] + layout.mark_sectors();
    assert forall|s: int| #[trigger] slots.owns(s) implies 0 <= s < m.len() && exists|i: int|
        0 <= i <= 2 * len && #[trigger] used[i] == s by {
        if a <= s < a + len {
            assert(used[s - a] == s);
        } else if b <= s < b + len {
            assert(used[len + s - b] == s);
        } else {
            assert(used[2 * len] == s);
        }
    }
    assert(forall|i: int|
        0 <= i < layout.mark_sectors().len() ==> #[trigger] layout.mark_sectors()[i] == used[2 * len
            + 1 + i]);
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
}

fn live<const W: usize, M: Marks<W>, D: Device<W>>(
    swap: &Swap<W, M>,
    device: &mut D,
    wishes: &[bool],
)
    requires
        swap.fits(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
    ensures
        ({
            let Slots { a, b, len, .. } = swap.slots;
            let nobody_asked = forall|i: int| 0 <= i < wishes@.len() ==> !#[trigger] wishes@[i];
            ||| in_place(old(device)@, final(device)@, a, b, len)
            ||| !nobody_asked && exchanged(old(device)@, final(device)@, a, b, len)
        }),
{
    format_until_done(swap, device);
    let ghost start = swap.meaning(device@);
    let ghost formatted = device@;
    let mut asked = false;
    let mut i = 0;
    while i < wishes.len()
        invariant
            i <= wishes@.len(),
            swap.recoverable(device@),
            swap.marks.holds_under(device.run().contract),
            !start.due,
            one_of(swap, start, swap.meaning(device@), asked),
            asked ==> exists|j: int| 0 <= j < i && #[trigger] wishes@[j],
        decreases wishes@.len() - i,
    {
        device.power_on();
        if swap.boot(device).is_ok() && wishes[i] {
            let _ = swap.request(device);
            asked = true;
        }
        i += 1;
    }
    loop
        invariant
            swap.recoverable(device@),
            swap.marks.holds_under(device.run().contract),
            !start.due,
            one_of(swap, start, swap.meaning(device@), asked),
        ensures
            one_of(swap, start, swap.meaning(device@), asked),
            !swap.meaning(device@).due,
        decreases device.run().cuts_left,
    {
        device.power_on();
        if swap.boot(device).is_ok() {
            break;
        }
    }
    proof {
        swap.slots.first_and_last(formatted);
        swap.slots.first_and_last(device@);
    }
}

/// The two images in one order or the other. If nobody has asked yet, nothing has changed.
pub open spec fn one_of<const W: usize, M: Marks<W>>(
    swap: &Swap<W, M>,
    start: Meaning<W>,
    now: Meaning<W>,
    asked: bool,
) -> bool {
    &&& now.sectors == start.sectors
    &&& {
        ||| now == start
        ||| asked && now.a == start.a && now.b == start.b
        ||| asked && now.a == start.b && now.b == start.a
    }
}

proof fn in_figures<const W: usize, M: Marks<W>>(swap: &Swap<W, M>, steps: int)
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
pub open spec fn worst<const W: usize, M: Marks<W>>(marks: M) -> int {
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

/// The erases since `before` are at most `plan`, and `worst` for each cut on the way.
pub open spec fn paid<const W: usize, M: Marks<W>>(
    marks: M,
    before: Run,
    after: Run,
    plan: int,
) -> bool {
    &&& after.contract == before.contract
    &&& after.cuts_left <= before.cuts_left
    &&& after.erases <= before.erases + plan + worst(marks) * (before.cuts_left - after.cuts_left)
}

/// One more attempt adds up: `extra` for progress that stays, and `worst` if it was cut.
proof fn one_more_attempt<const W: usize, M: Marks<W>>(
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
            ||| after.cuts_left < before.cuts_left && after.erases <= before.erases + extra + worst(
                marks,
            )
        }),
    ensures
        paid(marks, first, after, plan + extra),
{
    let each = worst(marks);
    let (x, y) = (first.cuts_left - before.cuts_left, first.cuts_left - after.cuts_left);
    if x < y {
        assert(each * y >= each * x + each) by (nonlinear_arith)
            requires
                x < y,
                each >= 0,
        ;
    }
}

/// The story for any layout.
fn exchange<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.fits(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
    ensures
        exchanged(old(device)@, final(device)@, swap.slots.a, swap.slots.b, swap.slots.len),
        paid(
            swap.marks,
            old(device).run(),
            final(device).run(),
            swap.marks.format_cost() + swap.marks.request_cost() + swap.marks.resume_cost()
                + swap.price(swap.slots.steps()),
        ),
{
    format_until_done(swap, device);
    let ghost formatted = *device;
    request_until_done(swap, device);
    let ghost asked = *device;
    boot_until_done(swap, device);
    proof {
        swap.slots.first_and_last(formatted@);
        swap.slots.first_and_last(device@);
        let each = worst(swap.marks);
        let (c0, c1, c2, c3) = (
            old(device).run().cuts_left,
            formatted.run().cuts_left,
            asked.run().cuts_left,
            device.run().cuts_left,
        );
        assert(each * (c0 - c1) + each * (c1 - c2) + each * (c2 - c3) == each * (c0 - c3))
            by (nonlinear_arith);
    }
}

fn format_until_done<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.fits(old(device)@),
    ensures
        swap.recoverable(final(device)@),
        !swap.meaning(final(device)@).due,
        in_place(old(device)@, final(device)@, swap.slots.a, swap.slots.b, swap.slots.len),
        paid(swap.marks, old(device).run(), final(device).run(), swap.marks.format_cost() as int),
{
    loop
        invariant
            swap.fits(device@),
            in_place(old(device)@, device@, swap.slots.a, swap.slots.b, swap.slots.len),
            paid(swap.marks, old(device).run(), device.run(), 0),
        decreases device.run().cuts_left,
    {
        let ghost before = device.run();
        device.power_on();
        let formatted = swap.format(device);
        let ghost extra = if formatted is Ok {
            swap.marks.format_cost() as int
        } else {
            0
        };
        proof {
            one_more_attempt(swap.marks, old(device).run(), before, device.run(), 0, extra);
        }
        if formatted.is_ok() {
            return;
        }
    }
}

fn request_until_done<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.recoverable(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
        !swap.meaning(old(device)@).due,
    ensures
        swap.recoverable(final(device)@),
        swap.meaning(final(device)@) == Swap::<W, M>::asked(swap.meaning(old(device)@)),
        swap.progress(final(device)@) == 0,
        paid(swap.marks, old(device).run(), final(device).run(), swap.marks.request_cost() as int),
{
    let ghost start = swap.meaning(device@);
    loop
        invariant
            swap.recoverable(device@),
            swap.marks.holds_under(device.run().contract),
            ({
                ||| swap.meaning(device@) == start
                ||| swap.meaning(device@) == Swap::<W, M>::asked(start) && swap.progress(device@)
                    == 0
            }),
            start == swap.meaning(old(device)@),
            !start.due,
            paid(swap.marks, old(device).run(), device.run(), 0),
        decreases device.run().cuts_left,
    {
        let ghost before = device.run();
        device.power_on();
        let asked = swap.request(device);
        let ghost extra = if asked is Ok {
            swap.marks.request_cost() as int
        } else {
            0
        };
        proof {
            one_more_attempt(swap.marks, old(device).run(), before, device.run(), 0, extra);
        }
        if asked.is_ok() {
            return;
        }
    }
}

fn boot_until_done<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.recoverable(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
        swap.meaning(old(device)@).due,
        swap.progress(old(device)@) == 0,
    ensures
        swap.recoverable(final(device)@),
        swap.meaning(final(device)@) == Swap::<W, M>::swapped(swap.meaning(old(device)@)),
        paid(
            swap.marks,
            old(device).run(),
            final(device).run(),
            swap.marks.resume_cost() + swap.price(swap.slots.steps()),
        ),
{
    let ghost start = swap.meaning(device@);
    proof {
        swap.prices_add_up(0, 0);
    }
    loop
        invariant
            swap.recoverable(device@),
            swap.marks.holds_under(device.run().contract),
            ({
                ||| swap.meaning(device@) == start
                ||| swap.meaning(device@) == Swap::<W, M>::swapped(start)
            }),
            start == swap.meaning(old(device)@),
            start.due,
            paid(swap.marks, old(device).run(), device.run(), swap.price(swap.progress(device@))),
        decreases device.run().cuts_left,
    {
        let ghost before = device.run();
        let ghost progress = swap.progress(device@);
        device.power_on();
        let booted = swap.boot(device);
        proof {
            let steps = swap.progress(device@) - progress;
            let extra = swap.price(steps) + if booted is Ok {
                swap.marks.resume_cost() as int
            } else {
                0
            };
            swap.prices_add_up(progress, steps);
            one_more_attempt(
                swap.marks,
                old(device).run(),
                before,
                device.run(),
                swap.price(progress),
                extra,
            );
        }
        if booted.is_ok() {
            return;
        }
    }
}

} // verus!
