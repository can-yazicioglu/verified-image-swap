//! Tests of the trusted definitions. This module exists only for the prover.
//!
//! - There is a flash that keeps all the promises of `flash.rs`, and the theorem says something
//!   about an update on it. So the promises do not contradict each other.
//! - A power cut can do its worst: whatever content one names, a cut can leave it behind.
extern crate alloc;

use self::alloc::vec::Vec;
use crate::flash::*;
use crate::model::*;
use crate::slots::Slots;
use crate::theorems::*;
use vstd::prelude::*;

verus! {

/// What a power cut makes of the operation that it hits.
#[derive(Clone, Copy)]
pub enum Damage {
    /// The operation had not started.
    NotStarted,
    /// It was under way. Every byte that it was working on now reads as this one.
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
                forall|s: int, u: int, i: int|
                    0 <= s < memory@.len() && 0 <= u < units && 0 <= i < W
                        ==> #[trigger] memory@[s]@[u].data[i] == s,
            decreases sectors - memory@.len(),
        {
            let byte = memory.len() as u8;
            memory.push(Self::sector_of(units, Unit { data: [byte;W], started: true }));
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
            sector.push(Unit { data: unit.data, started: unit.started });
        }
        sector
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
            r is Some ==> final(self).cuts@.len() < old(self).cuts@.len(),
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
                new.push(Unit { data: unit.data, started: unit.started });
            } else {
                new.push(Unit { data: old[u].data, started: old[u].started });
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
        let (byte, started) = match cut {
            Some(Damage::NotStarted) => return Err(Damage::NotStarted),
            Some(Damage::Torn(byte)) => (byte, true),
            _ => (0xff, false),
        };
        let sector_now = Self::sector_of(self.units, Unit { data: [byte;W], started });
        self.erases = Ghost(self.erases@ + 1);
        self.put(sector, sector_now);
        match cut {
            Some(damage) => Err(damage),
            None => Ok(()),
        }
    }

    fn program(&mut self, sector: u32, unit: u32, data: &[u8; W]) -> Result<(), Damage> {
        proof {
            use_type_invariant(&*self);
        }
        let cut = self.is_cut();
        let data = match cut {
            Some(Damage::NotStarted) => return Err(Damage::NotStarted),
            Some(Damage::Torn(byte)) => [byte;W],
            _ => *data,
        };
        let sector_now = Self::with_unit(
            &self.memory[sector as usize],
            unit as usize,
            Unit { data, started: true },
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
}

/// One update on this flash. Whatever the plan of cuts is, the two images of two sectors each have
/// changed places at the end.
pub fn an_update(cuts: Vec<(u32, Damage)>) -> (ram: Ram<4>)
    ensures
        ram@[0][0].data[0] == 2 && ram@[1][0].data[0] == 3,
        ram@[2][0].data[0] == 0 && ram@[3][0].data[0] == 1,
{
    let mut ram = Ram::numbered(8, 7, Contract::OneAttempt, cuts);
    let ghost before = ram@;
    let slots = Slots { a: 0, b: 2, scratch: 4, len: 2 };
    let layout = Layout::TwoLogs { logs: [5, 6], pointer: 7 };
    one_update(&mut ram, slots, layout);
    proof {
        let after = ram@;
        assert(image(after, 0, 2) == image(before, 2, 2) && image(after, 2, 2) == image(
            before,
            0,
            2,
        ));
        assert forall|s: int| 0 <= s < 4 implies #[trigger] content(after[s]) == content(
            before[(s + 2) % 4],
        ) by {
            if s < 2 {
                assert(image(after, 0, 2)[s] == image(before, 2, 2)[s]);
            } else {
                assert(image(after, 2, 2)[s - 2] == image(before, 0, 2)[s - 2]);
            }
        }
        assert forall|s: int| 0 <= s < 4 implies #[trigger] after[s][0].data[0] == (s + 2) % 4 by {
            assert(content(after[s]).len() == 7);
            assert(content(after[s])[0] == content(before[(s + 2) % 4])[0]);
            assert(before[(s + 2) % 4][0].data[0] == (s + 2) % 4);
        }
    }
    ram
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
    let sector = Seq::new(left.len(), |u: int| Unit { data: left[u], started: true });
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
    before.update(s, before[s].update(u, Unit { data: left, started: true }))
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
