//! The flash with all that the page shows about it, also what no read could tell.
use crate::life::Run;
use power_cuts::content::{Content, Unit};
use power_cuts::due::Order;
use power_cuts::flash::{Cut, Event, Op};
use power_cuts::places::{Places, Sector};
use power_cuts::replay::sector_of;

#[derive(Clone)]
pub struct Shown {
    pub memory: Vec<Unit>,
    /// Whether a cut has hit a unit since it was last written or erased: 1 in a write, 2 in an erase.
    pub hit: Vec<u8>,
    /// The version of the image from which a unit of a slot or of the scratch sector comes, or 0. It
    /// follows the data from copy to copy.
    pub version: Vec<u8>,
    /// The version of the data that was read last, or 0 if a loose unit has shown something else.
    carried: u8,
    newest: u8,
}

impl Shown {
    /// A new device, with version 1 in slot A and version 2 in slot B.
    pub fn new(places: &Places, memory: Vec<Unit>) -> Shown {
        let mut shown = Shown {
            hit: vec![0; memory.len()],
            version: vec![0; memory.len()],
            memory,
            carried: 0,
            newest: 0,
        };
        shown.fill_slot(places, Sector::A);
        shown.fill_slot(places, Sector::B);
        shown
    }

    /// The next version comes to this slot.
    fn fill_slot(&mut self, places: &Places, sector: impl Fn(u32) -> Sector) {
        self.newest = self.newest.saturating_add(1);
        let units = places.case.units as usize;
        for i in 0..places.case.image_sectors {
            let first = places.index_of(sector(i)) * units;
            self.version[first..][..units].fill(self.newest);
        }
    }

    /// The application writes a new image to slot B. In the simulation it takes over the name of the one
    /// that it replaces, and what the scratch sector still holds of that one counts as garbage. Gives the
    /// version of the new image, or 0 if one of the images is not complete.
    pub fn write_new_image(&mut self, places: &Places) -> u8 {
        let units = places.case.units as usize;
        let Some(order) = Order::of(places, |index| sector_of(places, &self.memory, index)) else {
            return 0;
        };
        let scratch = &mut self.memory[places.index_of(Sector::T) * units..][..units];
        scratch.copy_from_slice(&order.after_new_image(scratch));
        self.fill_slot(places, Sector::B);
        self.newest
    }

    /// One event of a run.
    pub fn follow(&mut self, places: &Places, event: &Event) {
        match *event {
            Event::Read {
                sector,
                unit,
                shown,
                ..
            } => {
                if sector.is_data() {
                    let unit = at(places, sector, unit);
                    let is_right = shown == self.memory[unit].content;
                    self.carried = if is_right { self.version[unit] } else { 0 };
                }
            }
            Event::Step { op, allowed, left } => {
                let units = units_of(places, op);
                self.version[units.clone()].fill(0);
                match op {
                    Op::Erase(_) => self.memory[units.clone()].fill(Unit::ERASED),
                    Op::Program(sector, _, written) => {
                        let unit = &mut self.memory[units.start];
                        unit.content = left;
                        unit.shaky = !allowed && !places.case.contract.reads_are_steady();
                        if sector.is_data() && left == written {
                            self.version[units.start] = self.carried;
                        }
                    }
                }
                if allowed {
                    self.hit[units].fill(0);
                }
            }
        }
    }

    /// Whether the contract allows this step now.
    pub fn allows(&self, places: &Places, op: Op) -> bool {
        match op {
            Op::Erase(_) => true,
            Op::Program(sector, unit, written) => {
                self.memory[at(places, sector, unit)].allows(written)
            }
        }
    }

    /// The end of a run. If the power has failed in the middle of a step, its units have not been seen yet.
    pub fn end(&mut self, places: &Places, run: &Run) {
        self.memory.clone_from(&run.after);
        let Some((_, op, cut)) = &run.cut else {
            return;
        };
        let units = units_of(places, *op);
        let in_an_erase = matches!(op, Op::Erase(_));
        self.hit[units.clone()].fill(1 + u8::from(in_an_erase));
        if let Cut::During(_) = cut {
            self.version[units.clone()].fill(0);
            if let Op::Program(sector, _, written) = *op {
                let left = self.memory[units.start].content;
                // What is left of an image that was replaced counts as garbage in the simulation. So the
                // content alone does not say whether a unit of it is finished.
                let is_finished =
                    left == written && (run.looks_finished || left != Content::GARBAGE);
                if sector.is_data() && is_finished {
                    self.version[units.start] = self.carried;
                }
            }
        }
    }
}

fn at(places: &Places, sector: Sector, unit: u32) -> usize {
    places.index_of(sector) * places.case.units as usize + unit as usize
}

/// The units on which a step works.
fn units_of(places: &Places, op: Op) -> std::ops::Range<usize> {
    match op {
        Op::Erase(sector) => at(places, sector, 0)..at(places, sector, places.case.units),
        Op::Program(sector, unit, _) => at(places, sector, unit)..at(places, sector, unit + 1),
    }
}
