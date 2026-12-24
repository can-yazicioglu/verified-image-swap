//! A case: a layout of the marks, a contract of the flash, and a size.
use crate::content::{Content, Unit};
use std::str::FromStr;

/// The three ways to keep the progress marks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Layout {
    /// One mark per step and a flag.
    L1,
    /// Three records, written in turn.
    L2,
    /// Two logs and a pointer.
    L3,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::L1, Layout::L2, Layout::L3];
}

/// What the flash promises about a unit on which a program step was started before.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Contract {
    /// If a cut has hit it and it still reads ONES, it can be programmed to ZEROS.
    C1,
    /// There is no second program step before the next erase.
    C2,
    /// As C2, and a unit that was cut can read differently every time.
    C3,
}

impl Contract {
    pub const ALL: [Contract; 3] = [Contract::C1, Contract::C2, Contract::C3];

    /// Whether the library may start to program `written` into this unit. Nobody programs ONES into a
    /// mark, so a mark that was started and reads ONES is one that a cut has hit.
    pub fn allows(self, unit: Unit, written: Content) -> bool {
        let retry =
            self == Contract::C1 && unit.content == Content::ONES && written == Content::ZEROS;
        !unit.started || retry
    }

    /// Whether a unit that was cut reads the same every time.
    pub fn reads_are_steady(self) -> bool {
        self != Contract::C3
    }
}

impl FromStr for Layout {
    type Err = ();

    fn from_str(name: &str) -> Result<Layout, ()> {
        let mut layouts = Layout::ALL.into_iter();
        layouts
            .find(|layout| format!("{layout:?}") == name)
            .ok_or(())
    }
}

impl FromStr for Contract {
    type Err = ();

    fn from_str(name: &str) -> Result<Contract, ()> {
        let mut contracts = Contract::ALL.into_iter();
        contracts
            .find(|contract| format!("{contract:?}") == name)
            .ok_or(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Case {
    pub layout: Layout,
    pub contract: Contract,
    /// Sectors in each image. Tables and files call it `n`.
    pub image_sectors: u32,
    /// Write units in each sector. Tables and files call it `U`.
    pub units: u32,
}

impl Case {
    /// The sizes that are looked at, with images of this many sectors.
    pub fn of_size(layout: Layout, contract: Contract, image_sectors: u32) -> Vec<Case> {
        let steps = 3 * image_sectors;
        let units = match layout {
            Layout::L1 => vec![steps],
            Layout::L2 => vec![1, 2],
            // In the last one a log has room for a mark per step. The other two fill up.
            Layout::L3 => vec![2, 3, steps + 1],
        };
        let case = |units| Case {
            layout,
            contract,
            image_sectors,
            units,
        };
        units.into_iter().map(case).collect()
    }

    /// The steps of one swap. Each of them copies a sector.
    pub fn steps(&self) -> u32 {
        3 * self.image_sectors
    }

    /// Whether the marks have room, and whether the simulation has names for all units.
    pub fn is_possible(&self) -> bool {
        if !(1..=60).contains(&self.image_sectors) {
            return false;
        }
        let room = match self.layout {
            Layout::L1 => self.steps(),
            Layout::L2 => 1,
            Layout::L3 => 2,
        };
        (room..=65536).contains(&self.units)
    }

    /// Whether the proofs say that this case holds. The search does not use this, it is only
    /// compared with the outcome.
    pub fn should_hold(&self) -> bool {
        match self.contract {
            Contract::C1 => true,
            Contract::C2 => self.layout != Layout::L1,
            Contract::C3 => false,
        }
    }
}
