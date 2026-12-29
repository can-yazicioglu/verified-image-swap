//! Tests of the trusted definitions. This module exists only for the prover.
//!
//! - There is a flash that keeps all the promises of `flash.rs`, and the theorems say something about
//!   an update and a life on it. So the promises do not contradict each other.
//! - The theorems are said once more in other words, sector by sector, for any device. So
//!   none of them asks for more than it seems to, or promises less. The same goes for what one boot and
//!   one request of a swap promise on their own.
//! - A power cut can do its worst: whatever content one names, a cut can leave it behind.
//! - Each erase is counted, also one that is cut.
//! - No contract allows another second attempt than the one that C1 names.
extern crate alloc;

use self::alloc::vec::Vec;
use crate::flash::*;
use crate::marks::Marks;
use crate::model::*;
use crate::slots::Slots;
use crate::swap::{Boot, Swap};
use crate::theorems::*;
use crate::trial_theorems::*;
use vstd::prelude::*;

verus! {

/// What a power cut makes of the operation that it hits.
#[derive(Clone, Copy)]
pub enum Damage {
    /// The operation had not started.
    NotStarted,
    /// It was under way. What it leaves is made from this byte.
    Torn(u8),
    /// It was complete.
    Complete,
}

/// A flash in RAM whose power fails according to a plan.
pub struct Ram<const W: usize> {
    memory: Vec<Vec<Unit<W>>>,
    units: u32,
    contract: Contract,
    on: bool,
    /// The cuts that are still to come, the next one last: how many operations succeed before it,
    /// and what it does.
    cuts: Vec<(u32, Damage)>,
    erases: Ghost<nat>,
}

/// Every byte is this number.
spec fn is_number<const W: usize>(data: [u8; W], number: int) -> bool {
    forall|i: int| 0 <= i < W ==> #[trigger] data[i] == number
}

impl<const W: usize> Ram<W> {
    #[verifier::type_invariant]
    spec fn is_sound(self) -> bool {
        &&& self.memory@.len() <= u32::MAX
        &&& forall|s: int|
            0 <= s < self.memory@.len() ==> (#[trigger] self.memory@[s])@.len() == self.units
    }

    /// Every byte of sector `s` reads as the number `s`.
    pub fn numbered(sectors: u8, units: u32, contract: Contract, cuts: Vec<(u32, Damage)>) -> (ram:
        Self)
        ensures
            ram@.len() == sectors,
            forall|s: int| 0 <= s < sectors ==> (#[trigger] ram@[s]).len() == units,
            forall|s: int, u: int, i: int|
                0 <= s < sectors && 0 <= u < units && 0 <= i < W ==> #[trigger] ram@[s][u].data[i]
                    == s,
            ram.run() == (Run { contract, on: true, cuts_left: cuts@.len(), erases: 0 }),
    {
        let mut memory: Vec<Vec<Unit<W>>> = Vec::new();
        while memory.len() < sectors as usize
            invariant
                memory@.len() <= sectors,
                forall|s: int| 0 <= s < memory@.len() ==> (#[trigger] memory@[s])@.len() == units,
                forall|s: int, u: int|
                    0 <= s < memory@.len() && 0 <= u < units ==> is_number(
                        (#[trigger] memory@[s]@[u]).data,
                        s,
                    ),
            decreases sectors - memory@.len(),
        {
            let data = [memory.len() as u8;W];
            memory.push(Self::sector_of(units, Unit { data, past: Past::Programmed }));
        }
        Ram { memory, units, contract, on: true, cuts, erases: Ghost(0) }
    }

    /// A sector in which every unit is like this one.
    fn sector_of(units: u32, unit: Unit<W>) -> (sector: Vec<Unit<W>>)
        ensures
            sector@.len() == units,
            forall|u: int| 0 <= u < units ==> #[trigger] sector@[u] == unit,
    {
        let mut sector: Vec<Unit<W>> = Vec::new();
        while sector.len() < units as usize
            invariant
                sector@.len() <= units,
                forall|u: int| 0 <= u < sector@.len() ==> #[trigger] sector@[u] == unit,
            decreases units - sector@.len(),
        {
            sector.push(Unit { data: unit.data, past: unit.past });
        }
        sector
    }

    /// A sector with something in each unit.
    fn sector_of_something(units: u32, byte: u8) -> (sector: Vec<Unit<W>>)
        ensures
            sector@.len() == units,
            forall|u: int| 0 <= u < units ==> (#[trigger] sector@[u]).past is CutInErase,
    {
        let mut sector: Vec<Unit<W>> = Vec::new();
        while sector.len() < units as usize
            invariant
                sector@.len() <= units,
                forall|u: int|
                    0 <= u < sector@.len() ==> (#[trigger] sector@[u]).past is CutInErase,
            decreases units - sector@.len(),
        {
            let data = Self::something(byte, sector.len());
            sector.push(Unit { data, past: Past::CutInErase });
        }
        sector
    }

    /// What unit `u` holds after a cut or in a new image. This function says nothing about its result.
    /// So Verus refuses a `flash.rs` that promises more about such a unit than it does now.
    fn something(byte: u8, u: usize) -> [u8; W] {
        let mut data = [0;W];
        if u < W {
            data[u] = byte;
        }
        data
    }

    /// Whether the power fails in this operation, and how.
    fn is_cut(&mut self) -> (r: Option<Damage>)
        requires
            old(self).on,
        ensures
            final(self).memory == old(self).memory,
            final(self).units == old(self).units,
            final(self).contract == old(self).contract,
            final(self).erases == old(self).erases,
            final(self).on == (r is None),
            r is None ==> final(self).cuts@.len() == old(self).cuts@.len(),
            r is Some ==> final(self).cuts@.len() + 1 == old(self).cuts@.len(),
    {
        proof {
            use_type_invariant(&*self);
        }
        match self.cuts.pop() {
            None => None,
            Some((wait, damage)) => {
                if wait == 0 {
                    self.on = false;
                    Some(damage)
                } else {
                    self.cuts.push((wait - 1, damage));
                    None
                }
            },
        }
    }

    fn put(&mut self, at: u32, sector: Vec<Unit<W>>)
        requires
            at < old(self)@.len(),
            sector@.len() == old(self).units,
        ensures
            final(self)@ == old(self)@.update(at as int, sector@),
            final(self).run() == old(self).run(),
            final(self).units == old(self).units,
    {
        proof {
            use_type_invariant(&*self);
        }
        let mut memory = Vec::new();
        core::mem::swap(&mut self.memory, &mut memory);
        memory.set(at as usize, sector);
        self.memory = memory;
        assert(self@ =~= old(self)@.update(at as int, sector@));
    }

    /// The same sector with another unit `at`.
    fn with_unit(old: &Vec<Unit<W>>, at: usize, unit: Unit<W>) -> (new: Vec<Unit<W>>)
        requires
            at < old@.len(),
        ensures
            new@ == old@.update(at as int, unit),
    {
        let mut new: Vec<Unit<W>> = Vec::new();
        while new.len() < old.len()
            invariant
                at < old@.len(),
                new@.len() <= old@.len(),
                forall|u: int|
                    0 <= u < new@.len() ==> #[trigger] new@[u] == old@.update(at as int, unit)[u],
            decreases old@.len() - new@.len(),
        {
            let u = new.len();
            if u == at {
                new.push(Unit { data: unit.data, past: unit.past });
            } else {
                new.push(Unit { data: old[u].data, past: old[u].past });
            }
        }
        assert(new@ =~= old@.update(at as int, unit));
        new
    }
}

impl<const W: usize> Flash<W> for Ram<W> {
    type Error = Damage;

    closed spec fn view(&self) -> Memory<W> {
        Seq::new(self.memory@.len(), |s: int| self.memory@[s]@)
    }

    closed spec fn run(&self) -> Run {
        Run {
            contract: self.contract,
            on: self.on,
            cuts_left: self.cuts@.len(),
            erases: self.erases@,
        }
    }

    fn sectors(&self) -> u32 {
        proof {
            use_type_invariant(self);
        }
        self.memory.len() as u32
    }

    fn units_per_sector(&self) -> u32 {
        proof {
            use_type_invariant(self);
        }
        self.units
    }

    fn read(&mut self, sector: u32, unit: u32) -> Result<[u8; W], Damage> {
        if let Some(damage) = self.is_cut() {
            return Err(damage);
        }
        Ok(self.memory[sector as usize][unit as usize].data)
    }

    fn erase(&mut self, sector: u32) -> Result<(), Damage> {
        proof {
            use_type_invariant(&*self);
        }
        let cut = self.is_cut();
        self.erases = Ghost(self.erases@ + 1);
        let sector_now = match cut {
            Some(Damage::NotStarted) => return Err(Damage::NotStarted),
            Some(Damage::Torn(byte)) => Self::sector_of_something(self.units, byte),
            _ => Self::sector_of(self.units, Unit { data: [0xff;W], past: Past::Erased }),
        };
        self.put(sector, sector_now);
        match cut {
            Some(damage) => Err(damage),
            None => Ok(()),
        }
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; W]) -> Result<(), Damage> {
        proof {
            use_type_invariant(&*self);
            // This flash counts on it.
            assert(self.contract.allows(self@[sector as int][unit as int], *data));
        }
        let cut = self.is_cut();
        let (data, past) = match cut {
            Some(Damage::NotStarted) => return Err(Damage::NotStarted),
            Some(Damage::Torn(byte)) => (Self::something(byte, unit as usize), Past::CutInProgram),
            _ => (*data, Past::Programmed),
        };
        let sector_now = Self::with_unit(
            &self.memory[sector as usize],
            unit as usize,
            Unit { data, past },
        );
        self.put(sector, sector_now);
        match cut {
            Some(damage) => Err(damage),
            None => Ok(()),
        }
    }
}

impl<const W: usize> Device<W> for Ram<W> {
    fn power_on(&mut self) {
        proof {
            use_type_invariant(&*self);
        }
        self.on = true;
    }

    /// An image made from the number 42.
    fn write_image(&mut self, first: u32, len: u32) {
        proof {
            use_type_invariant(&*self);
        }
        let mut s = 0;
        while s < self.sectors()
            invariant
                s <= self@.len() <= u32::MAX,
                self.run() == old(self).run(),
                self.units == old(self).units,
                forall|t: int|
                    0 <= t < self@.len() ==> (#[trigger] old(self)@[t]).len() == self.units,
                only_image_changed(old(self)@, self@, first, len),
            decreases self@.len() - s,
        {
            if first <= s && s - first < len {
                let sector = Self::sector_of_something(self.units, 42);
                self.put(s, sector);
            }
            s += 1;
        }
    }
}

/// The sectors for the tests below: three for each image, one for the copies, three for the marks,
/// and a last one that no update has anything to do with.
pub open spec fn is_a_test(layout: Layout, contract: Contract) -> bool {
    match layout {
        Layout::FlagAndMarks { marks, flag } => marks == 7 && flag == 8 && contract is ZeroRetry,
        Layout::RotatingRecords { records } => records[0] == 7 && records[1] == 8 && records[2]
            == 9,
        Layout::TwoLogs { logs, pointer } => logs[0] == 7 && logs[1] == 8 && pointer == 9,
    }
}

const SLOTS: Slots = Slots { a: 0, b: 3, scratch: 6, len: 3 };

/// One update on this flash, in each layout. Whatever the plan of cuts is, the two images have changed
/// places at the end if the request got through, and both are complete in any case. Without a cut it
/// gets through.
pub fn an_update(layout: Layout, contract: Contract, cuts: Vec<(u32, Damage)>) -> (r: (
    Ram<4>,
    bool,
))
    requires
        is_a_test(layout, contract),
    ensures
        cuts@.len() == 0 ==> r.1,
        r.1 ==> shows(r.0@, [3, 4, 5, 0, 1, 2]),
        shows(r.0@, [3, 4, 5, 0, 1, 2]) || shows(r.0@, [0, 1, 2, 3, 4, 5]),
        r.0@[10][0].data[0] == 10,
{
    let mut ram = Ram::numbered(11, 10, contract, cuts);
    let ghost before = ram@;
    proof {
        fits_the_test(layout, contract, before);
    }
    let got_through = one_update(&mut ram, SLOTS, layout);
    proof {
        images_show(
            before,
            ram@,
            if exchanged(before, ram@, 0, 3, 3) {
                3
            } else {
                0
            },
        );
        assert(ram@[10] == before[10]);
    }
    (ram, got_through)
}

/// What a day leads to, said with nothing but the images. The one that stands in slot B when a request
/// gets through runs next, and the one that ran before is in slot B then. Without a request both stay,
/// and after a request that was cut it is one or the other. The application never changes slot A.
pub open spec fn follows(day: Day<4>, next: Day<4>) -> bool {
    let (runs, waits) = (image(day.flash, 0, 3), image(day.written, 3, 3));
    let stay = image(next.flash, 0, 3) == runs && image(next.flash, 3, 3) == waits;
    let change_places = image(next.flash, 0, 3) == waits && image(next.flash, 3, 3) == runs;
    match day.request {
        Request::NotMade => stay,
        Request::Complete => change_places,
        Request::Cut => stay || change_places,
    }
}

/// A life with this flash in which the application writes to slot B each day and may ask twice. A day
/// is missing only if a cut has hit it, and on each of the others the application asks if it wishes
/// to. Without a cut each wish becomes a request that gets through.
pub fn a_life(
    layout: Layout,
    contract: Contract,
    cuts: Vec<(u32, Damage)>,
    wishes: [bool; 2],
) -> (r: (Ram<4>, Ghost<Seq<Day<4>>>))
    requires
        is_a_test(layout, contract),
    ensures
        r.1@.len() + cuts@.len() >= 3,
        shows(r.1@[0].flash, [0, 1, 2, 3, 4, 5]),
        forall|i: int| 1 <= i < r.1@.len() ==> follows(r.1@[i - 1], #[trigger] r.1@[i]),
        forall|i: int|
            0 <= i < r.1@.len() && (#[trigger] r.1@[i]).number < 2 ==> r.1@[i].request is NotMade
                == !wishes[r.1@[i].number],
        r.0@ == r.1@.last().flash,
        cuts@.len() == 0 ==> forall|i: int|
            0 <= i < r.1@.len() ==> (#[trigger] r.1@[i]).number == i && !(r.1@[i].request is Cut),
        cuts@.len() == 0 && wishes[0] ==> slot_shows(r.1@[1].flash, 3, [0, 1, 2]),
        cuts@.len() == 0 && !wishes[0] ==> slot_shows(r.1@[1].flash, 0, [0, 1, 2]),
        r.0@[10][0].data[0] == 10,
{
    let mut ram = Ram::numbered(11, 10, contract, cuts);
    let ghost before = ram@;
    proof {
        fits_the_test(layout, contract, before);
    }
    let days = any_life(&mut ram, SLOTS, layout, &wishes);
    proof {
        images_show(before, days@[0].flash, 0);
        assert forall|i: int| 1 <= i < days@.len() implies follows(
            days@[i - 1],
            #[trigger] days@[i],
        ) by {
            one_day(days@, i, cuts@.len());
        }
        assert forall|i: int| 0 <= i < days@.len() implies i <= (#[trigger] days@[i]).number <= i
            + cuts@.len() && (cuts@.len() == 0 ==> !(days@[i].request is Cut)) by {
            one_day(days@, i, cuts@.len());
            if i + 1 < days@.len() {
                one_day(days@, i + 1, cuts@.len());
            }
        }
        if cuts@.len() == 0 {
            one_day(days@, 1, 0);
            image_shows(
                before,
                days@[1].flash,
                if wishes[0] {
                    3
                } else {
                    0
                },
            );
        }
        assert(ram@[10] == before[10]);
    }
    (ram, days)
}

/// What `any_life` says about one day after the other, added up.
proof fn one_day(days: Seq<Day<4>>, i: int, cuts: nat)
    requires
        0 <= i < days.len(),
        days[0].flash.len() == 11,
        0 <= days[0].number <= cuts - days[0].cuts_left,
        forall|j: int| 0 < j < days.len() ==> leads_to(days[j - 1], #[trigger] days[j], SLOTS),
    ensures
        days[i].flash.len() == 11,
        i <= days[i].number <= i + cuts - days[i].cuts_left,
        i > 0 ==> follows(days[i - 1], days[i]),
        i > 0 && cuts == 0 ==> !(days[i - 1].request is Cut),
    decreases i,
{
    if i > 0 {
        one_day(days, i - 1, cuts);
        let day = days[i - 1];
        assert(leads_to(day, days[i], SLOTS));
        assert(image(day.written, 0, 3) =~= image(day.flash, 0, 3));
    }
}

/// Each sector of slot A holds now what the same sector of slot B held before, and the other way round.
spec fn each_sector_moved<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    slots: Slots,
) -> bool {
    let Slots { a, b, len, .. } = slots;
    &&& forall|i: int| 0 <= i < len ==> content(#[trigger] after[a + i]) == content(before[b + i])
    &&& forall|i: int| 0 <= i < len ==> content(#[trigger] after[b + i]) == content(before[a + i])
}

/// Each sector of both slots holds what it held before.
spec fn each_sector_stayed<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    slots: Slots,
) -> bool {
    let Slots { a, b, len, .. } = slots;
    &&& forall|i: int| 0 <= i < len ==> content(#[trigger] after[a + i]) == content(before[a + i])
    &&& forall|i: int| 0 <= i < len ==> content(#[trigger] after[b + i]) == content(before[b + i])
}

proof fn sector_by_sector<const W: usize>(before: Memory<W>, after: Memory<W>, slots: Slots)
    ensures
        exchanged(before, after, slots.a, slots.b, slots.len) ==> each_sector_moved(
            before,
            after,
            slots,
        ),
        in_place(before, after, slots.a, slots.b, slots.len) ==> each_sector_stayed(
            before,
            after,
            slots,
        ),
{
    let Slots { a, b, len, .. } = slots;
    assert forall|slot: u32, home: u32, i: int|
        image(after, slot, len) == image(before, home, len) && 0 <= i < len implies content(
        #[trigger] after[slot + i],
    ) == content(#[trigger] before[home + i]) by {
        assert(image(after, slot, len)[i] == image(before, home, len)[i]);
    }
}

/// The theorems ask for nothing but this, whatever the flash holds and however often its power fails.
/// What they promise holds for images of any length, and so does the price.
fn one_update_of_any_device<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    layout: Layout,
) -> (got_through: bool)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        each_sector_moved(old(device)@, final(device)@, slots) || !got_through
            && each_sector_stayed(old(device)@, final(device)@, slots),
        old(device).run().cuts_left == 0 ==> got_through,
        forall|s: int|
            0 <= s < old(device)@.len() && !layout.used(slots).contains(s)
                ==> #[trigger] final(device)@[s] == old(device)@[s],
        ({
            let (before, after) = (old(device).run(), final(device).run());
            let (cuts, n) = (before.cuts_left - after.cuts_left, slots.len);
            match layout {
                Layout::FlagAndMarks { .. } => after.erases <= before.erases + 3 * n + 3 + 2 * cuts,
                Layout::RotatingRecords { .. } => after.erases <= before.erases + 6 * n + 4 + 3
                    * cuts,
                Layout::TwoLogs { logs, .. } => 3 * n < old(device)@[logs[0] as int].len()
                    ==> after.erases <= before.erases + 3 * n + 6 + 3 * cuts,
            }
        }),
{
    let got_through = one_update(device, slots, layout);
    proof {
        sector_by_sector(old(device)@, device@, slots);
    }
    got_through
}

/// What a day leads to, sector by sector. The application writes to slot B only, and each cut has hit the
/// request of this day or the boot of a power-on that is missing.
spec fn leads_each_sector_to<const W: usize>(day: Day<W>, next: Day<W>, slots: Slots) -> bool {
    let Slots { b, len, .. } = slots;
    let moved = each_sector_moved(day.written, next.flash, slots);
    let stayed = each_sector_stayed(day.written, next.flash, slots);
    let boots_cut = next.number - day.number - 1;
    let cuts = day.cuts_left - next.cuts_left;
    &&& forall|s: int|
        0 <= s < day.flash.len() && !(b <= s < b + len) ==> #[trigger] day.written[s]
            == day.flash[s]
    &&& boots_cut >= 0
    &&& match day.request {
        Request::NotMade => stayed && cuts == boots_cut,
        Request::Complete => moved && cuts == boots_cut,
        Request::Cut => (moved || stayed) && cuts == boots_cut + 1,
    }
}

proof fn one_day_of_any_device<const W: usize>(day: Day<W>, next: Day<W>, slots: Slots)
    requires
        leads_to(day, next, slots),
    ensures
        leads_each_sector_to(day, next, slots),
{
    sector_by_sector(day.written, next.flash, slots);
}

fn any_life_of_any_device<const W: usize, D: Device<W>>(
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
        each_sector_stayed(old(device)@, days@[0].flash, slots),
        forall|i: int|
            1 <= i < days@.len() ==> leads_each_sector_to(days@[i - 1], #[trigger] days@[i], slots),
        forall|i: int|
            0 <= i < days@.len() ==> {
                let Day { number, request, .. } = #[trigger] days@[i];
                request is NotMade <==> !(number < wishes@.len() && wishes@[number])
            },
        days@.last().number >= wishes@.len(),
        days@.last().flash == final(device)@,
        days@.last().cuts_left == final(device).run().cuts_left,
        forall|s: int|
            0 <= s < old(device)@.len() && !layout.used(slots).contains(s)
                ==> #[trigger] final(device)@[s] == old(device)@[s],
{
    hide(leads_to);
    hide(leads_each_sector_to);
    let days = any_life(device, slots, layout, wishes);
    proof {
        sector_by_sector(old(device)@, days@[0].flash, slots);
        assert forall|i: int| 1 <= i < days@.len() implies leads_each_sector_to(
            days@[i - 1],
            #[trigger] days@[i],
            slots,
        ) by {
            one_day_of_any_device(days@[i - 1], days@[i], slots);
        }
    }
    days
}

/// What a boot promises on its own, whatever the layout. Slot by slot the images are where they belong,
/// before or after the swap. A boot that finds nothing to do leaves every sector as it was and erases
/// nothing, and no cut throws the progress back.
fn one_boot_of_any_swap<const W: usize, M: Marks<W>, F: Flash<W>>(
    swap: &Swap<W, M>,
    flash: &mut F,
) -> (r: Result<Boot, F::Error>)
    requires
        old(flash).run().on,
        swap.recoverable(old(flash)@),
        swap.marks.holds_under(old(flash).run().contract),
    ensures
        swap.recoverable(final(flash)@),
        swap.progress(final(flash)@) >= swap.progress(old(flash)@),
        ({
            let (before, after) = (swap.meaning(old(flash)@), swap.meaning(final(flash)@));
            let stayed = after.a == before.a && after.b == before.b && after.due == before.due;
            let moved = after.a == before.b && after.b == before.a && !after.due;
            &&& after.elsewhere == before.elsewhere
            &&& before.due && moved || stayed
            &&& match r {
                Ok(Boot::NothingToDo) => !before.due && final(flash)@ == old(flash)@
                    && final(flash).run().erases == old(flash).run().erases,
                Ok(Boot::Swapped) => before.due && moved,
                Err(_) => true,
            }
        }),
{
    swap.boot(flash)
}

/// Every unit of both slots has had its program step in full, or none since the last complete erase.
spec fn no_unit_was_cut<const W: usize>(m: Memory<W>, slots: Slots) -> bool {
    forall|s: int, u: int|
        (slots.a <= s < slots.a + slots.len || slots.b <= s < slots.b + slots.len) && 0 <= u
            < m[s].len() ==> (#[trigger] m[s][u]).past is Erased || m[s][u].past is Programmed
}

/// The library copies no unit that was cut. If neither image had one when nothing was due, then none has
/// one after a boot that gets through, however many boots before it were cut.
fn no_boot_copies_a_unit_that_was_cut<const W: usize, M: Marks<W>, F: Flash<W>>(
    swap: &Swap<W, M>,
    flash: &mut F,
) -> (r: Result<Boot, F::Error>)
    requires
        old(flash).run().on,
        swap.recoverable(old(flash)@),
        swap.marks.holds_under(old(flash).run().contract),
    ensures
        !swap.meaning(old(flash)@).due && no_unit_was_cut(old(flash)@, swap.slots)
            ==> swap.images_are_whole(old(flash)@),
        swap.images_are_whole(old(flash)@) ==> swap.images_are_whole(final(flash)@),
        swap.images_are_whole(old(flash)@) && r is Ok ==> no_unit_was_cut(
            final(flash)@,
            swap.slots,
        ),
{
    let r = swap.boot(flash);
    proof {
        let Slots { a, b, .. } = swap.slots;
        assert(swap.marks.job(old(flash)@) is None == !swap.meaning(old(flash)@).due);
        if swap.images_are_whole(old(flash)@) && r is Ok {
            assert forall|s: int, u: int|
                (a <= s < a + swap.slots.len || b <= s < b + swap.slots.len) && 0 <= u
                    < flash@[s].len() implies (#[trigger] flash@[s][u]).past is Erased
                || flash@[s][u].past is Programmed by {
                let i = if a <= s < a + swap.slots.len {
                    s - a
                } else {
                    s - b
                };
                assert(crate::slots::whole(flash@[swap.slots.home_a(0, i)]));
                assert(crate::slots::whole(flash@[swap.slots.home_b(0, i)]));
            }
        }
    }
    r
}

/// What a request promises on its own. It moves no image. If a swap is due already, every sector stays
/// as it was, and otherwise the swap that is due now starts from its first step.
fn one_request_of_any_swap<const W: usize, M: Marks<W>, F: Flash<W>>(
    swap: &Swap<W, M>,
    flash: &mut F,
) -> (r: Result<(), F::Error>)
    requires
        old(flash).run().on,
        swap.recoverable(old(flash)@),
        swap.marks.holds_under(old(flash).run().contract),
    ensures
        swap.recoverable(final(flash)@),
        ({
            let (before, after) = (swap.meaning(old(flash)@), swap.meaning(final(flash)@));
            &&& after.a == before.a && after.b == before.b && after.elsewhere == before.elsewhere
            &&& r is Ok ==> after.due
            &&& if before.due {
                final(flash)@ == old(flash)@
            } else {
                after.due ==> swap.progress(final(flash)@) == 0
            }
        }),
{
    swap.request(flash)
}

/// While nothing is due, the application can write a new image to slot B. After that the flash means
/// this image and the one in slot A.
proof fn a_new_image_changes_slot_b_only<const W: usize, M: Marks<W>>(
    swap: &Swap<W, M>,
    before: Memory<W>,
    after: Memory<W>,
)
    requires
        swap.recoverable(before),
        !swap.meaning(before).due,
        only_image_changed(before, after, swap.slots.b, swap.slots.len),
    ensures
        swap.recoverable(after),
        !swap.meaning(after).due,
        swap.meaning(after).a == swap.meaning(before).a,
        swap.meaning(after).b == image(after, swap.slots.b, swap.slots.len),
        swap.meaning(after).elsewhere == swap.meaning(before).elsewhere,
{
    swap.a_new_image_may_come(before, after);
}

/// One trial on this flash. If the new image does not work, the old one is back at the end. If it works
/// and there is no cut, it stays.
pub fn a_trial(contract: Contract, cuts: Vec<(u32, Damage)>, works: bool) -> (r: (Ram<4>, bool))
    ensures
        works && cuts@.len() == 0 ==> r.1,
        r.1 ==> shows(r.0@, [3, 4, 5, 0, 1, 2]),
        !works ==> shows(r.0@, [0, 1, 2, 3, 4, 5]),
        r.0@[10][0].data[0] == 10,
{
    let mut ram = Ram::numbered(11, 10, contract, cuts);
    let ghost before = ram@;
    let ghost layout = Layout::TwoLogs { logs: [7, 8], pointer: 9 };
    proof {
        fits_the_test(layout, contract, before);
    }
    let confirmed = one_trial(&mut ram, SLOTS, [7, 8], 9, works);
    proof {
        if confirmed {
            images_show(before, ram@, 3);
        }
        if !works {
            images_show(before, ram@, 0);
        }
        assert(ram@[10] == before[10]);
    }
    (ram, confirmed)
}

/// What a moment leads to, said with nothing but the images. The one that stands in slot B when a trial
/// gets through is in slot A next, and the one that ran before is in slot B then. It stays there while the
/// new one is on trial. An image on trial that has said that it works stays, until it asks for the next
/// trial. One that has not goes back.
pub open spec fn tries(now: Moment<4>, next: Moment<4>) -> bool {
    let (runs, waits) = (image(now.flash, 0, 3), image(now.written, 3, 3));
    let stay = image(next.flash, 0, 3) == runs && image(next.flash, 3, 3) == waits;
    let change_places = image(next.flash, 0, 3) == waits && image(next.flash, 3, 3) == runs;
    &&& stay || change_places
    &&& !now.is_on_trial ==> now.is_kept
    &&& now.is_on_trial && now.wish.confirms && now.got_through ==> now.is_kept
    &&& now.is_kept ==> !now.is_on_trial || now.wish.confirms
    &&& now.is_kept && !now.wish.asks ==> stay
    &&& next.is_on_trial ==> now.is_kept && now.wish.asks && change_places
    &&& now.is_on_trial && !now.wish.confirms ==> change_places && waits == image(now.flash, 3, 3)
}

/// A life with this flash in which the application may ask for trials and confirm them. A power-on is
/// missing only if its boot was cut. Without a cut each wish gets through.
pub fn some_trials(contract: Contract, cuts: Vec<(u32, Damage)>, wishes: [Wish; 4]) -> (r: (
    Ram<4>,
    Ghost<Seq<Moment<4>>>,
))
    ensures
        r.1@.len() + cuts@.len() >= 5,
        shows(r.1@[0].flash, [0, 1, 2, 3, 4, 5]),
        forall|i: int| 0 < i < r.1@.len() ==> tries(r.1@[i - 1], #[trigger] r.1@[i]),
        forall|i: int|
            0 <= i < r.1@.len() && (#[trigger] r.1@[i]).number < 4 ==> r.1@[i].wish
                == wishes[r.1@[i].number],
        r.0@ == r.1@.last().flash,
        cuts@.len() == 0 ==> forall|i: int|
            0 <= i < r.1@.len() ==> (#[trigger] r.1@[i]).number == i && (i + 1 < r.1@.len()
                ==> r.1@[i].got_through),
        forall|i: int| 0 <= i < r.1@.len() ==> (#[trigger] r.1@[i]).runs,
        cuts@.len() == 0 && wishes[0].asks ==> r.1@[1].is_on_trial && slot_shows(
            r.1@[1].flash,
            3,
            [0, 1, 2],
        ),
        cuts@.len() == 0 && wishes[0].asks && !wishes[1].confirms ==> slot_shows(
            r.1@[2].flash,
            0,
            [0, 1, 2],
        ),
        // It says that it works, and in the same run it asks for the trial of another image.
        cuts@.len() == 0 && wishes[0].asks && wishes[1].confirms && wishes[1].asks
            ==> r.1@[2].is_on_trial && image(r.1@[2].flash, 3, 3) == image(r.1@[1].flash, 0, 3),
        r.0@[10][0].data[0] == 10,
{
    hide(next_boot);
    let mut ram = Ram::numbered(11, 10, contract, cuts);
    let ghost before = ram@;
    let ghost layout = Layout::TwoLogs { logs: [7, 8], pointer: 9 };
    proof {
        fits_the_test(layout, contract, before);
    }
    let life = any_trials(&mut ram, SLOTS, [7, 8], 9, &wishes);
    proof {
        images_show(before, life@[0].flash, 0);
        assert forall|i: int| 0 < i < life@.len() implies tries(
            life@[i - 1],
            #[trigger] life@[i],
        ) by {
            one_moment(life@, i, cuts@.len());
        }
        assert forall|i: int| 0 <= i < life@.len() implies i <= (#[trigger] life@[i]).number <= i
            + cuts@.len() && (cuts@.len() == 0 && i + 1 < life@.len() ==> life@[i].got_through) by {
            one_moment(life@, i, cuts@.len());
            if i + 1 < life@.len() {
                one_moment(life@, i + 1, cuts@.len());
            }
        }
        if cuts@.len() == 0 && wishes[0].asks {
            one_moment(life@, 1, 0);
            one_moment(life@, 2, 0);
            image_shows(before, life@[1].flash, 3);
            if !wishes[1].confirms {
                image_shows(before, life@[2].flash, 0);
            }
        }
        one_moment(life@, life@.len() - 1, cuts@.len());
        assert(ram@[10] == before[10]);
    }
    (ram, life)
}

/// What `any_trials` says about one moment after the other, added up.
#[verifier::rlimit(40)]
proof fn one_moment(life: Seq<Moment<4>>, i: int, cuts: nat)
    requires
        0 <= i < life.len(),
        life[0].flash.len() >= 6,
        0 <= life[0].number <= cuts - life[0].cuts_left,
        forall|j: int| 0 < j < life.len() ==> next_boot(life[j - 1], #[trigger] life[j], SLOTS),
        forall|j: int| 0 <= j < life.len() ==> is_right(#[trigger] life[j], SLOTS),
    ensures
        life[i].flash.len() == life[0].flash.len(),
        i <= life[i].number <= i + cuts - life[i].cuts_left,
        i > 0 ==> tries(life[i - 1], life[i]),
        i > 0 && cuts == 0 ==> life[i - 1].got_through,
        i > 0 && cuts == 0 && life[i - 1].is_kept && life[i - 1].wish.asks ==> life[i].is_on_trial,
    decreases i,
{
    if i > 0 {
        one_moment(life, i - 1, cuts);
        let now = life[i - 1];
        assert(next_boot(now, life[i], SLOTS));
        assert(image(now.written, 0, 3) =~= image(now.flash, 0, 3));
    }
}

/// A new image runs after this moment if the power does not fail: the image that is kept asks for a trial,
/// and the one that waits is not older.
pub open spec fn begins(now: Moment<4>) -> bool {
    let (runs, waits) = (image(now.flash, 0, 3), image(now.written, 3, 3));
    now.is_kept && now.wish.asks && version(runs) <= version(waits) < u32::MAX
}

/// The sectors 0 to 12 of this flash.
spec fn places() -> Places {
    Places { slots: SLOTS, logs: [7, 8], pointer: 9, records: [10, 11], record_pointer: 12 }
}

/// A life with this flash in which no image runs that is older than one that was kept. Without a cut a new
/// image runs exactly when it should.
pub fn some_updates(contract: Contract, cuts: Vec<(u32, Damage)>, wishes: [Wish; 4]) -> (r: (
    Ram<4>,
    Ghost<Seq<Moment<4>>>,
))
    ensures
        r.1@.len() + cuts@.len() >= 5,
        shows(r.1@[0].flash, [0, 1, 2, 3, 4, 5]),
        forall|i: int| 0 < i < r.1@.len() ==> tries(r.1@[i - 1], #[trigger] r.1@[i]),
        forall|i: int| 0 <= i < r.1@.len() && !(#[trigger] r.1@[i]).is_on_trial ==> r.1@[i].runs,
        forall|i: int, j: int|
            0 <= i < j < r.1@.len() && !(#[trigger] r.1@[i]).is_on_trial && (
            #[trigger] r.1@[j]).runs ==> version(image(r.1@[i].flash, 0, 3)) <= version(
                image(r.1@[j].flash, 0, 3),
            ),
        cuts@.len() == 0 ==> forall|i: int|
            0 < i < r.1@.len() ==> ((#[trigger] r.1@[i]).is_on_trial && r.1@[i].runs <==> begins(
                r.1@[i - 1],
            )),
        r.0@ == r.1@.last().flash,
        r.0@[13][0].data[0] == 13,
{
    hide(next_boot);
    hide(version);
    let mut ram = Ram::numbered(14, 10, contract, cuts);
    let ghost before = ram@;
    proof {
        these_places_fit(before);
        first_version(before);
    }
    let places = Places {
        slots: SLOTS,
        logs: [7, 8],
        pointer: 9,
        records: [10, 11],
        record_pointer: 12,
    };
    let life = any_updates(&mut ram, places, &wishes);
    proof {
        images_show(before, life@[0].flash, 0);
        assert forall|i: int| 0 < i < life@.len() implies tries(
            life@[i - 1],
            #[trigger] life@[i],
        ) by {
            one_moment(life@, i, cuts@.len());
        }
        if cuts@.len() == 0 {
            assert forall|i: int| 0 < i < life@.len() implies ((#[trigger] life@[i]).is_on_trial
                && life@[i].runs <==> begins(life@[i - 1])) by {
                one_moment(life@, i, 0);
            }
        }
        one_moment(life@, life@.len() - 1, cuts@.len());
        assert(!places.used().contains(13));
        assert(ram@[13] == before[13]);
    }
    (ram, life)
}

/// The same flash when all but the lowest version can change at any time.
pub fn some_starts(contract: Contract, cuts: Vec<(u32, Damage)>, power_ons: u32) -> (r: Ghost<
    Seq<Start>,
>)
    ensures
        forall|i: int, j: int|
            0 <= i < j < r@.len() && !(#[trigger] r@[i]).is_on_trial ==> r@[i].version <= (
            #[trigger] r@[j]).version,
{
    let mut ram: Ram<4> = Ram::numbered(14, 10, contract, cuts);
    proof {
        these_places_fit(ram@);
    }
    let places = Places {
        slots: SLOTS,
        logs: [7, 8],
        pointer: 9,
        records: [10, 11],
        record_pointer: 12,
    };
    whatever_is_written(&mut ram, places, power_ons)
}

proof fn these_places_fit(m: Memory<4>)
    requires
        m.len() == 14,
        forall|s: int| 0 <= s < 14 ==> (#[trigger] m[s]).len() == 10,
    ensures
        places().fit(m),
        !places().used().contains(13),
{
    let used = places().used();
    assert forall|i: int| 0 <= i < used.len() implies #[trigger] used[i] == i by {}
    assert((Layout::TwoLogs { logs: [7, 8], pointer: 9 }).used(SLOTS) =~= used.take(10));
}

/// The other sectors hold what they held before.
spec fn no_other_sector_changed<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    used: Seq<int>,
) -> bool {
    forall|s: int| 0 <= s < before.len() && !used.contains(s) ==> #[trigger] after[s] == before[s]
}

/// What a moment leads to, sector by sector and for images of any length. Each power-on that is missing
/// between the two has cost a cut, and so has a confirmation or a request that did not get through.
spec fn leads_on<const W: usize>(now: Moment<W>, next: Moment<W>, slots: Slots) -> bool {
    let moved = each_sector_moved(now.written, next.flash, slots);
    let stayed = each_sector_stayed(now.written, next.flash, slots);
    let confirms = now.wish.confirms;
    let cuts = now.cuts_left - next.cuts_left;
    &&& now.number < next.number <= now.number + 1 + cuts
    &&& now.got_through || next.number <= now.number + cuts
    &&& now.is_kept ==> !now.is_on_trial || confirms
    &&& !now.is_kept ==> now.is_on_trial && now.written == now.flash && !(confirms
        && now.got_through)
    &&& match (now.is_kept, now.wish.asks) {
        (true, true) => moved && next.is_on_trial || stayed && !next.is_on_trial && cuts > 0,
        (true, false) => stayed && !next.is_on_trial,
        (false, _) => (moved || confirms && stayed) && !next.is_on_trial,
    }
}

/// At this moment the application does what it wishes to, if it runs, and otherwise nothing.
spec fn obeys<const W: usize>(moment: Moment<W>, wishes: Seq<Wish>) -> bool {
    let Moment { number, runs, wish, .. } = moment;
    if runs && 0 <= number < wishes.len() {
        wish.confirms == wishes[number].confirms && wish.asks == wishes[number].asks
    } else {
        !wish.confirms && !wish.asks
    }
}

proof fn one_moment_of_any_device<const W: usize>(now: Moment<W>, next: Moment<W>, slots: Slots)
    requires
        next_boot(now, next, slots),
        is_right(now, slots),
    ensures
        leads_on(now, next, slots),
{
    sector_by_sector(now.written, next.flash, slots);
}

proof fn moments_of_any_device<const W: usize>(
    before: Memory<W>,
    cuts_left: nat,
    life: Seq<Moment<W>>,
    wishes: Seq<Wish>,
    after: Memory<W>,
    slots: Slots,
)
    requires
        is_a_life(before, cuts_left, life, wishes, after, slots),
    ensures
        life.len() > 0,
        0 <= life[0].number <= cuts_left - life[0].cuts_left,
        each_sector_stayed(before, life[0].flash, slots),
        forall|i: int| 0 < i < life.len() ==> leads_on(life[i - 1], #[trigger] life[i], slots),
        forall|i: int| 0 <= i < life.len() ==> obeys(#[trigger] life[i], wishes),
        life.last().number >= wishes.len(),
        life.last().flash == after,
        !life.last().is_on_trial,
{
    hide(next_boot);
    hide(is_right);
    hide(leads_on);
    sector_by_sector(before, life[0].flash, slots);
    assert forall|i: int| 0 < i < life.len() implies leads_on(
        life[i - 1],
        #[trigger] life[i],
        slots,
    ) by {
        assert(next_boot(life[i - 1], life[i], slots) && is_right(life[i - 1], slots));
        one_moment_of_any_device(life[i - 1], life[i], slots);
    }
}

/// The theorems about trials ask for nothing but this, and promise it for images of any length.
fn one_trial_of_any_device<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    works: bool,
) -> (confirmed: bool)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
    ensures
        ({
            ||| works && each_sector_moved(old(device)@, final(device)@, slots)
            ||| !confirmed && each_sector_stayed(old(device)@, final(device)@, slots)
        }),
        works && old(device).run().cuts_left == 0 ==> confirmed,
        no_other_sector_changed(
            old(device)@,
            final(device)@,
            (Layout::TwoLogs { logs, pointer }).used(slots),
        ),
{
    let confirmed = one_trial(device, slots, logs, pointer, works);
    proof {
        sector_by_sector(old(device)@, device@, slots);
    }
    confirmed
}

fn any_trials_of_any_device<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    wishes: &[Wish],
) -> (life: Ghost<Seq<Moment<W>>>)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
    ensures
        life@.len() > 0,
        0 <= life@[0].number <= old(device).run().cuts_left - life@[0].cuts_left,
        each_sector_stayed(old(device)@, life@[0].flash, slots),
        forall|i: int| 0 < i < life@.len() ==> leads_on(life@[i - 1], #[trigger] life@[i], slots),
        forall|i: int| 0 <= i < life@.len() ==> obeys(#[trigger] life@[i], wishes@),
        forall|i: int| 0 <= i < life@.len() ==> (#[trigger] life@[i]).runs,
        life@.last().number >= wishes@.len(),
        life@.last().flash == final(device)@,
        !life@.last().is_on_trial,
        no_other_sector_changed(
            old(device)@,
            final(device)@,
            (Layout::TwoLogs { logs, pointer }).used(slots),
        ),
{
    hide(is_a_life);
    hide(leads_on);
    hide(obeys);
    let life = any_trials(device, slots, logs, pointer, wishes);
    proof {
        let before = old(device);
        moments_of_any_device(before@, before.run().cuts_left, life@, wishes@, device@, slots);
    }
    life
}

/// The slots, the logs and the pointer of the trial, and those of the lowest version.
spec fn all_sectors(
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    records: [u32; 2],
    record_pointer: u32,
) -> Seq<int> {
    (Layout::TwoLogs { logs, pointer }).used(slots) + seq![
        records[0] as int,
        records[1] as int,
        record_pointer as int,
    ]
}

fn any_updates_of_any_device<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    records: [u32; 2],
    record_pointer: u32,
    wishes: &[Wish],
) -> (life: Ghost<Seq<Moment<W>>>)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
        ({
            let used = all_sectors(slots, logs, pointer, records, record_pointer);
            &&& used.no_duplicates()
            &&& forall|i: int| 0 <= i < used.len() ==> 0 <= #[trigger] used[i] < old(device)@.len()
        }),
        version(image(old(device)@, slots.a, slots.len)) < u32::MAX,
    ensures
        life@.len() > 0,
        0 <= life@[0].number <= old(device).run().cuts_left - life@[0].cuts_left,
        each_sector_stayed(old(device)@, life@[0].flash, slots),
        forall|i: int| 0 < i < life@.len() ==> leads_on(life@[i - 1], #[trigger] life@[i], slots),
        forall|i: int| 0 <= i < life@.len() ==> obeys(#[trigger] life@[i], wishes@),
        forall|i: int|
            0 <= i < life@.len() ==> {
                let Moment { flash, is_on_trial, runs, .. } = #[trigger] life@[i];
                let [a, b] = [
                    version(image(flash, slots.a, slots.len)),
                    version(image(flash, slots.b, slots.len)),
                ];
                runs <==> !is_on_trial || b <= a < u32::MAX
            },
        life@.last().number >= wishes@.len(),
        forall|i: int, j: int|
            0 <= i < j < life@.len() && (#[trigger] life@[i]).is_kept && (#[trigger] life@[j]).runs
                ==> version(image(life@[i].flash, slots.a, slots.len)) <= version(
                image(life@[j].flash, slots.a, slots.len),
            ),
        life@.last().flash == final(device)@,
        !life@.last().is_on_trial,
        no_other_sector_changed(
            old(device)@,
            final(device)@,
            all_sectors(slots, logs, pointer, records, record_pointer),
        ),
{
    hide(is_a_life);
    hide(leads_on);
    hide(obeys);
    let places = Places { slots, logs, pointer, records, record_pointer };
    let life = any_updates(device, places, wishes);
    proof {
        let before = old(device);
        moments_of_any_device(before@, before.run().cuts_left, life@, wishes@, device@, slots);
    }
    life
}

/// If an older image starts after a newer one, the newer one was on trial.
fn whatever_is_written_of_any_device<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    logs: [u32; 2],
    pointer: u32,
    records: [u32; 2],
    record_pointer: u32,
    power_ons: u32,
) -> (starts: Ghost<Seq<Start>>)
    requires
        (Layout::TwoLogs { logs, pointer }).fits(old(device)@, slots),
        6 * slots.len <= u32::MAX,
        ({
            let used = all_sectors(slots, logs, pointer, records, record_pointer);
            &&& used.no_duplicates()
            &&& forall|i: int| 0 <= i < used.len() ==> 0 <= #[trigger] used[i] < old(device)@.len()
        }),
    ensures
        forall|i: int, j: int|
            0 <= i < j < starts@.len() && (#[trigger] starts@[j]).version < (
            #[trigger] starts@[i]).version ==> starts@[i].is_on_trial,
{
    let places = Places { slots, logs, pointer, records, record_pointer };
    whatever_is_written(device, places, power_ons)
}

/// The first image has the version 0.
proof fn first_version(m: Memory<4>)
    requires
        m.len() == 14,
        m[0].len() == 10,
        forall|i: int| 0 <= i < 4 ==> #[trigger] m[0][0].data[i] == 0,
    ensures
        version(image(m, 0, 3)) == 0,
{
    assert(image(m, 0, 3)[0][0] == m[0][0].data);
}

/// The numbers in the first bytes of the slots.
pub open spec fn shows(m: Memory<4>, numbers: [u8; 6]) -> bool {
    forall|s: int| 0 <= s < 6 ==> #[trigger] m[s][0].data[0] == numbers[s]
}

/// The numbers in the first bytes of the slot that begins with this sector.
pub open spec fn slot_shows(m: Memory<4>, first: int, numbers: [u8; 3]) -> bool {
    forall|i: int| 0 <= i < 3 ==> #[trigger] m[first + i][0].data[0] == numbers[i]
}

proof fn fits_the_test(layout: Layout, contract: Contract, m: Memory<4>)
    requires
        is_a_test(layout, contract),
        m.len() == 11,
        forall|s: int| 0 <= s < 11 ==> (#[trigger] m[s]).len() == 10,
    ensures
        layout.fits(m, SLOTS),
        layout.holds_under(contract),
        !layout.used(SLOTS).contains(10),
{
    let used = layout.used(SLOTS);
    assert forall|i: int| 0 <= i < used.len() implies #[trigger] used[i] == i by {}
}

/// The theorems speak of many more devices than this one. Any sectors will do that exist and are all
/// different, in any order and with others between them, for images of any length up to a third of all
/// numbers in a `u32`. A sector may have any number of units, as long as the marks have room. A unit has
/// at least 4 bytes, and in the first layout 1 byte is enough.
proof fn any_places_fit<const W: usize>(layout: Layout, m: Memory<W>, slots: Slots)
    requires
        ({
            let Slots { a, b, scratch, len } = slots;
            let marks = layout.mark_sectors();
            let is_free = |s: int| 0 <= s < m.len() && !(a <= s < a + len) && !(b <= s < b + len);
            &&& 1 <= len <= u32::MAX / 3
            &&& a + len <= m.len() && b + len <= m.len()
            &&& a + len <= b || b + len <= a
            &&& is_free(scratch as int)
            &&& forall|i: int|
                0 <= i < marks.len() ==> is_free(#[trigger] marks[i]) && marks[i] != scratch
            &&& forall|i: int, j: int|
                0 <= i < j < marks.len() ==> #[trigger] marks[i] != #[trigger] marks[j]
        }),
        match layout {
            Layout::FlagAndMarks { marks, .. } => W >= 1 && m[marks as int].len() >= 3 * slots.len,
            Layout::RotatingRecords { records } => W >= 4 && m[records[0] as int].len() >= 1,
            Layout::TwoLogs { logs, .. } => W >= 4 && m[logs[0] as int].len() >= 2,
        },
    ensures
        layout.fits(m, slots),
{
    let (used, marks) = (layout.used(slots), layout.mark_sectors());
    assert forall|i: int| 2 * slots.len < i < used.len() implies #[trigger] used[i] == marks[i - 2
        * slots.len - 1] by {}
}

/// Each sector that is not in the list is as it was, the first one as well as the last.
proof fn others_are_untouched<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    sectors: Seq<int>,
    s: int,
)
    requires
        untouched_but(before, after, sectors),
        0 <= s < before.len(),
        !sectors.contains(s),
    ensures
        after[s] == before[s],
{
}

proof fn images_show(before: Memory<4>, after: Memory<4>, by: int)
    requires
        before.len() >= 6,
        forall|s: int| 0 <= s < 6 ==> (#[trigger] before[s]).len() == 10,
        forall|s: int, u: int, i: int|
            0 <= s < 6 && 0 <= u < 10 && 0 <= i < 4 ==> #[trigger] before[s][u].data[i] == s,
        by == 0 && in_place(before, after, 0, 3, 3) || by == 3 && exchanged(before, after, 0, 3, 3),
    ensures
        by == 0 ==> shows(after, [0, 1, 2, 3, 4, 5]),
        by == 3 ==> shows(after, [3, 4, 5, 0, 1, 2]),
{
    assert forall|s: int| 0 <= s < 6 implies #[trigger] after[s][0].data[0] == (s + by) % 6 by {
        let from = (s + by) % 6;
        let (slot, i) = (
            if s < 3 {
                0u32
            } else {
                3u32
            },
            s % 3,
        );
        let other = if from < 3 {
            0u32
        } else {
            3u32
        };
        assert(image(after, slot, 3)[i] == image(before, other, 3)[i]);
        assert(content(after[s]) == content(before[from]));
        assert(content(after[s]).len() == 10);
        assert(content(after[s])[0] == content(before[from])[0]);
    }
}

/// The image that was in slot A at the start is in this slot now.
proof fn image_shows(before: Memory<4>, after: Memory<4>, slot: u32)
    requires
        before.len() == 11,
        after.len() == 11,
        forall|s: int| 0 <= s < 11 ==> (#[trigger] before[s]).len() == 10,
        forall|s: int, u: int, i: int|
            0 <= s < 11 && 0 <= u < 10 && 0 <= i < 4 ==> #[trigger] before[s][u].data[i] == s,
        slot <= 8,
        image(after, slot, 3) == image(before, 0, 3),
    ensures
        slot_shows(after, slot as int, [0, 1, 2]),
{
    assert forall|i: int| 0 <= i < 3 implies #[trigger] after[slot + i][0].data[0] == i by {
        assert(image(after, slot, 3)[i] == image(before, 0, 3)[i]);
        assert(content(after[slot + i]) == content(before[i]));
        assert(content(after[slot + i]).len() == 10);
        assert(content(after[slot + i])[0] == content(before[i])[0]);
    }
}

/// The flash counts every erase, also one that is cut. Otherwise a bound on this number says nothing.
fn every_erase_counts<const W: usize, F: Flash<W>>(flash: &mut F, sector: u32)
    requires
        old(flash).run().on,
        sector < old(flash)@.len(),
    ensures
        final(flash).run().erases == old(flash).run().erases + 1,
{
    let _ = flash.erase(sector);
}

/// The only second attempt that a contract allows: C1 lets a unit be set to zeros if a program step on it
/// was cut and it still reads as erased.
proof fn second_attempts<const W: usize>(contract: Contract, unit: Unit<W>, data: [u8; W])
    requires
        contract.allows(unit, data),
        !(unit.past is Erased),
    ensures
        contract is ZeroRetry,
        unit.past is CutInProgram,
        is_ones(unit.data),
        is_zeros(data),
{
}

/// An erase that is cut can leave any content in any unit of the sector.
proof fn cut_erase_leaves_anything<const W: usize>(
    before: Memory<W>,
    s: int,
    left: Seq<[u8; W]>,
) -> (after: Memory<W>)
    requires
        0 <= s < before.len(),
        left.len() == before[s].len(),
    ensures
        cut_in_erase(before, s, after),
        content(after[s]) == left,
{
    let sector = Seq::new(left.len(), |u: int| Unit { data: left[u], past: Past::CutInErase });
    let after = before.update(s, sector);
    assert(content(after[s]) =~= left);
    after
}

/// A program step that is cut can leave any content in the unit. The unit has had its attempt: only
/// C1 allows another one, with zeros, and only if the unit reads as erased.
proof fn cut_program_step_leaves_anything<const W: usize>(
    before: Memory<W>,
    s: int,
    u: int,
    left: [u8; W],
) -> (after: Memory<W>)
    requires
        0 <= s < before.len(),
        0 <= u < before[s].len(),
    ensures
        cut_in_program(before, s, u, after),
        after[s][u].data == left,
        forall|data: [u8; W]| !(#[trigger] Contract::OneAttempt.allows(after[s][u], data)),
        forall|data: [u8; W]| #[trigger]
            Contract::ZeroRetry.allows(after[s][u], data) <==> is_ones(left) && is_zeros(data),
{
    before.update(s, before[s].update(u, Unit { data: left, past: Past::CutInProgram }))
}

/// The application can write any image, also one in which every program step got through.
proof fn a_new_image_can_be_anything<const W: usize>(
    before: Memory<W>,
    new: Seq<Sector<W>>,
    a: u32,
) -> (after: Memory<W>)
    requires
        a + new.len() <= before.len(),
        new.len() <= u32::MAX,
        forall|i: int| 0 <= i < new.len() ==> (#[trigger] new[i]).len() == before[a + i].len(),
    ensures
        only_image_changed(before, after, a, new.len() as u32),
        forall|i: int| 0 <= i < new.len() ==> #[trigger] after[a + i] == new[i],
{
    Seq::new(
        before.len(),
        |s: int|
            if a <= s < a + new.len() {
                new[s - a]
            } else {
                before[s]
            },
    )
}

/// Images that have changed places are not where they were, unless they are the same.
proof fn exchanged_is_not_in_place<const W: usize>(
    before: Memory<W>,
    after: Memory<W>,
    a: u32,
    b: u32,
    n: u32,
)
    requires
        exchanged(before, after, a, b, n),
        in_place(before, after, a, b, n),
    ensures
        image(before, a, n) == image(before, b, n),
{
}

} // verus!
