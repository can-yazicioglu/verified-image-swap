//! What the proofs add up to. This module exists only for the prover.
//!
//! The functions here are programs that nobody runs. Each one plays a story with a device whose
//! power fails whenever it likes, and its `ensures` clause is the theorem. The prover checks the
//! story for every device that keeps the promises of `flash.rs`. Whether it is the right story has to
//! be read: in `one_update` and `any_life`, and in `exchange`, `live`, `format_until_done` and
//! `boot_until_done`, which they call.
use crate::flash::*;
use crate::lemmas::*;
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

    /// `TwoLogs` keeps to its price if one log has room for the marks of all steps. The other two always
    /// do.
    pub open spec fn keeps_to_price<const W: usize>(self, m: Memory<W>, slots: Slots) -> bool {
        match self {
            Layout::TwoLogs { logs, .. } => 3 * slots.len < m[logs[0] as int].len(),
            _ => true,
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

    /// All sectors that an update uses.
    pub open spec fn used(self, slots: Slots) -> Seq<int> {
        let Slots { a, b, scratch, len } = slots;
        Seq::new(len as nat, |i: int| a + i) + Seq::new(len as nat, |i: int| b + i) + seq![
            scratch as int,
        ] + self.mark_sectors()
    }

    /// The sectors exist, none is used twice, and the marks have room. All sectors have the same number
    /// of units (`units_per_sector` in `flash.rs`), so it is enough to look at one of them.
    pub open spec fn fits<const W: usize>(self, m: Memory<W>, slots: Slots) -> bool {
        let used = self.used(slots);
        let len = slots.len;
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

/// One update. The marks are prepared, again and again until that gets through. Then the application
/// asks for a swap, once. From then on the device boots at each power-on, until a boot gets through.
/// Each of these runs can be cut at any point, also one that recovers from an earlier cut. The
/// program always ends.
///
/// If the request got through, the images have changed places. If it was cut, they have changed
/// places or they are where they were. Without a cut it gets through.
///
/// If `TwoLogs` does not keep to its price, it needs more erases. All else holds as well.
#[verus::trusted(spec)]
pub fn one_update<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    layout: Layout,
) -> (got_through: bool)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        ({
            let (before, after) = (old(device)@, final(device)@);
            ||| exchanged(before, after, slots.a, slots.b, slots.len)
            ||| !got_through && in_place(before, after, slots.a, slots.b, slots.len)
        }),
        old(device).run().cuts_left == 0 ==> got_through,
        untouched_but(old(device)@, final(device)@, layout.used(slots)),
        layout.keeps_to_price(old(device)@, slots) ==> {
            let cuts = old(device).run().cuts_left - final(device).run().cuts_left;
            final(device).run().erases <= old(device).run().erases + layout.price(
                slots.len as int,
                cuts,
            )
        },
{
    // This tells the prover that the numbers of all sectors fit into a `u32`.
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    proof {
        layout_fits(layout, device@, slots, units);
    }
    match layout {
        Layout::FlagAndMarks { marks, flag } => {
            if let Some(swap) = Swap::with_flag_and_marks(device, slots, marks, flag) {
                let got_through = exchange(&swap, device);
                proof {
                    price_in_numbers(&swap, 3 * slots.len);
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return got_through;
            }
        },
        Layout::RotatingRecords { records } => {
            if let Some(swap) = Swap::with_rotating_records(device, slots, records) {
                let got_through = exchange(&swap, device);
                proof {
                    price_in_numbers(&swap, 3 * slots.len);
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return got_through;
            }
        },
        Layout::TwoLogs { logs, pointer } => {
            if let Some(swap) = Swap::with_two_logs(device, slots, logs, pointer) {
                let got_through = exchange(&swap, device);
                proof {
                    price_in_numbers(&swap, 3 * slots.len);
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return got_through;
            }
        },
    }
    // Not reached, because the layout fits.
    assert(false);
    false
}

/// What became of the request after a boot.
#[verus::trusted]
pub enum Request {
    /// The application did not ask.
    NotMade,
    Complete,
    /// The power failed during it.
    Cut,
}

/// One time that a boot got through, and what the application did after it.
#[verus::trusted]
pub ghost struct Day<const W: usize> {
    /// The number of the power-on, counted from 0.
    pub number: int,
    /// How many cuts were still to come after the boot.
    pub cuts_left: nat,
    /// What the boot left in the flash.
    pub flash: Memory<W>,
    /// The same with what the application wrote to slot B.
    pub written: Memory<W>,
    pub request: Request,
}

/// What follows from a day for the next one. Without a request the images are where the application left
/// them. If the request got through, they have changed places. If it was cut, it is one or the other. If
/// power-ons are missing between the two days, a cut has hit each of them. Each cut has hit one boot or
/// one request.
#[verus::trusted]
pub open spec fn leads_to<const W: usize>(day: Day<W>, next: Day<W>, slots: Slots) -> bool {
    let Slots { a, b, len, .. } = slots;
    let missing = next.number - day.number - 1;
    let cut_requests: int = if day.request is Cut {
        1
    } else {
        0
    };
    &&& only_image_changed(day.flash, day.written, b, len)
    &&& missing >= 0
    &&& missing + cut_requests == day.cuts_left - next.cuts_left
    &&& match day.request {
        Request::NotMade => in_place(day.written, next.flash, a, b, len),
        Request::Complete => exchanged(day.written, next.flash, a, b, len),
        Request::Cut => {
            ||| in_place(day.written, next.flash, a, b, len)
            ||| exchanged(day.written, next.flash, a, b, len)
        },
    }
}

/// Any life of a device. At every power-on it boots. If the boot gets through, the application may
/// write a new image to slot B, and then it asks for a swap if it wishes to: `wishes` says at which
/// power-on it does. Every boot and every request can be cut. After the last wish the device boots until
/// one more boot gets through.
///
/// The days of this life are the power-ons at which a boot got through. Up to the first one nothing has
/// moved, and `leads_to` says what comes after each of them. The application has asked on a day exactly
/// if it wished to.
#[verus::trusted(spec)]
pub fn any_life<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    layout: Layout,
    wishes: &[bool],
) -> (days: Ghost<Seq<Day<W>>>)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        days@.len() > 0,
        0 <= days@[0].number <= old(device).run().cuts_left - days@[0].cuts_left,
        in_place(old(device)@, days@[0].flash, slots.a, slots.b, slots.len),
        forall|i: int| 1 <= i < days@.len() ==> leads_to(days@[i - 1], #[trigger] days@[i], slots),
        forall|i: int|
            0 <= i < days@.len() ==> {
                let Day { number, request, .. } = #[trigger] days@[i];
                request is NotMade <==> !(number < wishes@.len() && wishes@[number])
            },
        days@.last().number >= wishes@.len(),
        days@.last().flash == final(device)@,
        days@.last().cuts_left == final(device).run().cuts_left,
        untouched_but(old(device)@, final(device)@, layout.used(slots)),
{
    // This tells the prover that the numbers of all sectors fit into a `u32`.
    let _sectors = device.sectors();
    let units = device.units_per_sector();
    proof {
        layout_fits(layout, device@, slots, units);
    }
    match layout {
        Layout::FlagAndMarks { marks, flag } => {
            if let Some(swap) = Swap::with_flag_and_marks(device, slots, marks, flag) {
                let days = live(&swap, device, wishes);
                proof {
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return days;
            }
        },
        Layout::RotatingRecords { records } => {
            if let Some(swap) = Swap::with_rotating_records(device, slots, records) {
                let days = live(&swap, device, wishes);
                proof {
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return days;
            }
        },
        Layout::TwoLogs { logs, pointer } => {
            if let Some(swap) = Swap::with_two_logs(device, slots, logs, pointer) {
                let days = live(&swap, device, wishes);
                proof {
                    rest_is_untouched(&swap, old(device)@, device@, layout.used(slots));
                }
                return days;
            }
        },
    }
    // Not reached, because the layout fits.
    assert(false);
    Ghost(Seq::empty())
}

/// The story of `one_update`, for any layout.
fn exchange<const W: usize, M: Marks<W>, D: Device<W>>(
    swap: &Swap<W, M>,
    device: &mut D,
) -> (got_through: bool)
    requires
        swap.fits(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
    ensures
        ({
            let (before, after) = (old(device)@, final(device)@);
            let Slots { a, b, len, .. } = swap.slots;
            ||| exchanged(before, after, a, b, len)
            ||| !got_through && in_place(before, after, a, b, len)
        }),
        old(device).run().cuts_left == 0 ==> got_through,
        swap.elsewhere(final(device)@) == swap.elsewhere(old(device)@),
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
    device.power_on();
    let got_through = swap.request(device).is_ok();
    let ghost asked = *device;
    proof {
        let cost = swap.marks.request_cost() as int;
        one_more_attempt(swap.marks, formatted.run(), formatted.run(), asked.run(), 0, cost);
    }
    boot_until_done(swap, device);
    proof {
        swap.slots.first_and_last(formatted@);
        swap.slots.first_and_last(device@);
        assert(swap.elsewhere(formatted@).len() == swap.elsewhere(device@).len());
        let each = price_of_a_cut(swap.marks);
        let (c0, c1, c2, c3) = (
            old(device).run().cuts_left,
            formatted.run().cuts_left,
            asked.run().cuts_left,
            device.run().cuts_left,
        );
        assert(each * (c0 - c1) + each * (c1 - c2) + each * (c2 - c3) == each * (c0 - c3))
            by (nonlinear_arith);
    }
    got_through
}

/// The story of `any_life`, for any layout.
fn live<const W: usize, M: Marks<W>, D: Device<W>>(
    swap: &Swap<W, M>,
    device: &mut D,
    wishes: &[bool],
) -> (days: Ghost<Seq<Day<W>>>)
    requires
        swap.fits(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
    ensures
        ({
            let Slots { a, b, len, .. } = swap.slots;
            &&& days@.len() > 0
            &&& 0 <= days@[0].number <= old(device).run().cuts_left - days@[0].cuts_left
            &&& in_place(old(device)@, days@[0].flash, a, b, len)
            &&& days@.last().number >= wishes@.len()
            &&& days@.last().flash == final(device)@
            &&& days@.last().cuts_left == final(device).run().cuts_left
        }),
        forall|i: int|
            1 <= i < days@.len() ==> leads_to(days@[i - 1], #[trigger] days@[i], swap.slots),
        forall|i: int| 0 <= i < days@.len() ==> as_wished(#[trigger] days@[i], wishes@),
        swap.elsewhere(final(device)@) == swap.elsewhere(old(device)@),
{
    format_until_done(swap, device);
    // The time before the first power-on, as if it was a day without a request.
    let ghost before = Day {
        number: -1,
        cuts_left: device.run().cuts_left,
        flash: device@,
        written: device@,
        request: Request::NotMade,
    };
    let ghost mut days = seq![before];
    let mut i = 0;
    while i < wishes.len()
        invariant
            i <= wishes@.len(),
            goes_on(swap, days, wishes@, device@, device.run().cuts_left, i as int),
            days[0] == before,
            swap.marks.holds_under(device.run().contract),
        decreases wishes@.len() - i,
    {
        device.power_on();
        if swap.boot(device).is_ok() {
            let ghost (flash, cuts_left) = (device@, device.run().cuts_left);
            device.write_image(swap.slots.b, swap.slots.len);
            let ghost written = device@;
            proof {
                swap.a_new_image_may_come(flash, written);
            }
            let request = if !wishes[i] {
                Request::NotMade
            } else if swap.request(device).is_ok() {
                Request::Complete
            } else {
                Request::Cut
            };
            let ghost day = Day { number: i as int, cuts_left, flash, written, request };
            proof {
                one_more_day(swap, days, wishes@, day);
                days = days.push(day);
            }
        }
        i += 1;
    }
    let ghost mut number = i as int;
    loop
        invariant
            number >= wishes@.len(),
            goes_on(swap, days, wishes@, device@, device.run().cuts_left, number),
            days[0] == before,
            swap.marks.holds_under(device.run().contract),
        ensures
            number >= wishes@.len(),
            goes_on(swap, days, wishes@, device@, device.run().cuts_left, number),
            days[0] == before,
            !swap.meaning(device@).due,
        decreases device.run().cuts_left,
    {
        device.power_on();
        if swap.boot(device).is_ok() {
            break;
        }
        proof {
            number = number + 1;
        }
    }
    let ghost (flash, cuts_left) = (device@, device.run().cuts_left);
    let ghost day = Day { number, cuts_left, flash, written: flash, request: Request::NotMade };
    proof {
        one_more_day(swap, days, wishes@, day);
        days = days.push(day);
    }
    Ghost(days.drop_first())
}

fn format_until_done<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.fits(old(device)@),
    ensures
        swap.recoverable(final(device)@),
        !swap.meaning(final(device)@).due,
        in_place(old(device)@, final(device)@, swap.slots.a, swap.slots.b, swap.slots.len),
        swap.elsewhere(final(device)@) == swap.elsewhere(old(device)@),
        paid(swap.marks, old(device).run(), final(device).run(), swap.marks.format_cost() as int),
{
    loop
        invariant
            swap.fits(device@),
            in_place(old(device)@, device@, swap.slots.a, swap.slots.b, swap.slots.len),
            swap.elsewhere(device@) == swap.elsewhere(old(device)@),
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

fn boot_until_done<const W: usize, M: Marks<W>, D: Device<W>>(swap: &Swap<W, M>, device: &mut D)
    requires
        swap.recoverable(old(device)@),
        swap.marks.holds_under(old(device).run().contract),
        swap.meaning(old(device)@).due ==> swap.progress(old(device)@) == 0,
    ensures
        swap.recoverable(final(device)@),
        ({
            let before = swap.meaning(old(device)@);
            let after = swap.meaning(final(device)@);
            after == if before.due {
                before.swapped()
            } else {
                before
            }
        }),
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
        let (each, steps) = (1 + swap.marks.mark_cost(), swap.slots.steps());
        assert(each * steps >= 0) by (nonlinear_arith)
            requires
                each >= 0,
                steps >= 0,
        ;
    }
    loop
        invariant
            swap.recoverable(device@),
            swap.marks.holds_under(device.run().contract),
            ({
                ||| swap.meaning(device@) == start
                ||| start.due && swap.meaning(device@) == start.swapped()
            }),
            start == swap.meaning(old(device)@),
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
