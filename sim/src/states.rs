//! Power-on states in little memory.
//!
//! A power-on state is the whole flash. Few different sectors occur in one search, so each of them
//! is stored once and gets a number. A state is the list of these numbers. What a step makes of a
//! sector is worked out once and then looked up.
use crate::content::{Content, Takes, Unit};
use crate::flash::Op;
use crate::places::Places;
use crate::torn;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

/// The number of a stored sector.
pub type SectorId = u16;

/// Stands for a sector of marks with any of the contents that a cut erase can leave.
pub const ANY_TORN: SectorId = SectorId::MAX;

/// Enough for images of four sectors with every layout.
pub const MOST_SECTORS: usize = 12;

/// The whole flash: one number for each sector in use.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct State([SectorId; MOST_SECTORS]);

impl State {
    pub const EMPTY: State = State([0; MOST_SECTORS]);

    pub fn sector(&self, index: usize) -> SectorId {
        self.0[index]
    }

    pub fn with(mut self, index: usize, id: SectorId) -> State {
        self.0[index] = id;
        self
    }

    /// The index of the sector that stands for any torn contents, if there is one.
    pub fn any_torn(&self) -> Option<usize> {
        self.0.iter().position(|&id| id == ANY_TORN)
    }
}

/// What one step makes of a sector.
#[derive(Clone)]
pub struct Change {
    pub if_completed: SectorId,
    /// Everything that the sector can hold if the power is cut during the step.
    pub if_cut: Rc<[SectorId]>,
}

/// Every different sector that has occurred, and every change of one.
pub struct Sectors<'a> {
    places: &'a Places,
    stored: Vec<Box<[Unit]>>,
    ids: Map<Box<[Unit]>, SectorId>,
    changes: Vec<Change>,
    change_ids: Map<(SectorId, Op, Content), usize>,
    /// For each sector of marks what a cut erase can leave. This does not depend on what was there.
    torn_marks: Vec<Rc<[SectorId]>>,
}

impl<'a> Sectors<'a> {
    pub fn new(places: &'a Places) -> Sectors<'a> {
        let mut sectors = Sectors {
            places,
            stored: Vec::new(),
            ids: Map::default(),
            changes: Vec::new(),
            change_ids: Map::default(),
            torn_marks: Vec::new(),
        };
        for &sector in &places.sectors {
            let torn = match sector.is_data() {
                true => Vec::new(),
                false => torn::by_erase(places, sector, &[]),
            };
            let torn = torn.iter().map(|units| sectors.store(units)).collect();
            sectors.torn_marks.push(torn);
        }
        sectors
    }

    /// The number of a sector. A new one is stored.
    pub fn store(&mut self, units: &[Unit]) -> SectorId {
        if let Some(&id) = self.ids.get(units) {
            return id;
        }
        let id = self.stored.len() as SectorId;
        assert!(id < ANY_TORN, "too many different sectors");
        self.stored.push(units.into());
        self.ids.insert(units.into(), id);
        id
    }

    pub fn units(&self, id: SectorId) -> &[Unit] {
        &self.stored[id as usize]
    }

    /// The numbers of all contents that a cut erase can leave in a sector of marks.
    pub fn torn_marks(&self, index: usize) -> &Rc<[SectorId]> {
        &self.torn_marks[index]
    }

    /// What this step makes of a sector. `left` is what it leaves in the unit that it programs.
    pub fn change(&mut self, before: SectorId, op: Op, left: Content) -> &Change {
        let id = match self.change_ids.get(&(before, op, left)) {
            Some(&id) => id,
            None => {
                let change = self.work_out(before, op, left);
                self.changes.push(change);
                self.change_ids
                    .insert((before, op, left), self.changes.len() - 1);
                self.changes.len() - 1
            }
        };
        &self.changes[id]
    }

    fn work_out(&mut self, before: SectorId, op: Op, left: Content) -> Change {
        let places = self.places;
        match op {
            Op::Erase(sector) => {
                let erased = vec![Unit::ERASED; places.case.units as usize];
                let if_cut = if sector.is_data() {
                    let torn = torn::by_erase(places, sector, self.units(before));
                    torn.iter().map(|units| self.store(units)).collect()
                } else {
                    self.torn_marks[places.index_of(sector)].clone()
                };
                Change {
                    if_completed: self.store(&erased),
                    if_cut,
                }
            }
            Op::Program(sector, unit, written) => {
                let mut units = self.units(before).to_vec();
                let at = unit as usize;
                let allowed = units[at].allows(written);
                let mut with = |changed| {
                    units[at] = changed;
                    self.store(&units)
                };
                let torn = torn::by_program(places, sector, unit, written);
                Change {
                    if_cut: torn.into_iter().map(&mut with).collect(),
                    if_completed: with(match allowed {
                        true => Unit::programmed(torn::one_name(places, sector, unit, written)),
                        false => torn::damaged(places, sector, unit, left, Takes::Nothing),
                    }),
                }
            }
        }
    }
}

/// A map with a small fixed hash function. The usual one starts from random numbers and is slower.
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

pub type Set<K> = HashSet<K, BuildHasherDefault<Mix>>;

/// Multiplies, and folds the two halves of the product together.
#[derive(Default, Clone)]
pub struct Mix(u64);

impl Mix {
    fn add(&mut self, word: u64) {
        let product = u128::from(self.0 ^ word ^ 0x9e37_79b9_7f4a_7c15) * 0xd6e8_feb8_6659_fd93;
        self.0 = product as u64 ^ (product >> 64) as u64;
    }
}

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, number: u8) {
        self.add(number.into());
    }

    fn write_u16(&mut self, number: u16) {
        self.add(number.into());
    }

    fn write_u32(&mut self, number: u32) {
        self.add(number.into());
    }

    fn write_u64(&mut self, number: u64) {
        self.add(number);
    }

    fn write_usize(&mut self, number: usize) {
        self.add(number as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
