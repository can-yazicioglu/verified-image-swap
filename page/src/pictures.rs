//! What the page draws: the flash after each step of a run, in plain bytes.
//!
//! A picture is four bytes about the step and four bytes for each unit of each sector:
//!
//! - step: 1 for an erase or 2 for a program step, the sector, the unit, and what went wrong: 1 if the
//!   power failed in it, plus 2 if the contract does not allow it
//! - unit: what it shows (0 erased, 1 the image that is X in the simulation, 2 the one that is Y, 3 an
//!   image that was replaced, 4 a number, 5 set, 6 garbage), the version of the image or the number, 1 if
//!   a cut has hit its write or 2 if one has hit its erase, and 1 if it can read differently every time
//!
//! Picture 0 shows the flash before the first step, and there the step is empty.
use crate::life::{Life, Run};
use crate::shown::Shown;
use power_cuts::content::{Content, Image};
use power_cuts::flash::{Cut, Event, Op};
use power_cuts::places::Places;

pub struct Pictures {
    bytes: Vec<u8>,
    count: u32,
}

impl Pictures {
    /// The flash as it is, without a run.
    pub fn at_rest(life: &Life) -> Pictures {
        let mut pictures = Pictures {
            bytes: Vec::new(),
            count: 0,
        };
        pictures.add([0; 4], &life.places, &life.flash);
        pictures
    }

    /// A run that starts from the present state of the device.
    pub fn of(life: &Life, run: &Run) -> Pictures {
        let mut pictures = Pictures::at_rest(life);
        let (places, mut flash) = (&life.places, life.flash.clone());
        for event in &run.events {
            flash.follow(places, event);
            if let Event::Step { op, allowed, .. } = *event {
                pictures.add(step(places, op, false, allowed), places, &flash);
            }
        }
        if let Some((_, op, Cut::During(_))) = run.cut {
            let allowed = flash.allows(places, op);
            flash.end(places, run);
            pictures.add(step(places, op, true, allowed), places, &flash);
        }
        pictures
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn steps(&self) -> u32 {
        self.count - 1
    }

    pub fn bytes_each(&self) -> u32 {
        self.bytes.len() as u32 / self.count
    }

    fn add(&mut self, step: [u8; 4], places: &Places, flash: &Shown) {
        self.count += 1;
        self.bytes.extend(step);
        let units = places.case.units as usize;
        for (at, unit) in flash.memory.iter().enumerate() {
            let (sector, number) = (at / units, (at % units) as u32);
            let [shows, number] = look(places, sector, number, unit.content, flash.version[at]);
            self.bytes
                .extend([shows, number, flash.hit[at], unit.shaky.into()]);
        }
    }
}

fn step(places: &Places, op: Op, was_cut: bool, allowed: bool) -> [u8; 4] {
    let sector = places.index_of(op.sector()) as u8;
    let verdict = u8::from(was_cut) + 2 * u8::from(!allowed);
    match op {
        Op::Erase(_) => [1, sector, 0, verdict],
        Op::Program(_, unit, _) => [2, sector, unit as u8, verdict],
    }
}

/// What a unit shows, and the version of its image or the number that it holds.
fn look(places: &Places, sector: usize, unit: u32, content: Content, version: u8) -> [u8; 2] {
    let sector = places.sectors[sector];
    let number = u32::from_le_bytes(content.0);
    if content == Content::ONES {
        [0, 0]
    } else if sector.is_data() {
        match content.in_image() {
            Some((Image::X, ..)) => [1, version],
            Some((Image::Y, ..)) => [2, version],
            None if version > 0 => [3, version],
            None => [6, 0],
        }
    } else if sector.holds_number(unit) && number <= places.case.steps() {
        [4, number as u8]
    } else if content == Content::ZEROS {
        [5, 0]
    } else {
        [6, 0]
    }
}
