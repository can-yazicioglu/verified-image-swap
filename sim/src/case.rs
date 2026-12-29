//! A case: a layout of the marks, a contract of the flash, and a size.
use crate::content::{Content, Takes};
use crate::device::Call;
use std::str::FromStr;

/// The three ways to keep the progress marks, and a swap that has to be confirmed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Layout {
    /// One mark per step and a flag.
    L1,
    /// Three records, written in turn.
    L2,
    /// Two logs and a pointer.
    L3,
    /// L3 with twice the steps: the images are exchanged, and exchanged back if the new one does not
    /// confirm itself.
    Trial,
}

impl Layout {
    pub const ALL: [Layout; 4] = [Layout::L1, Layout::L2, Layout::L3, Layout::Trial];
}

/// What the flash promises about a unit that was programmed before or that a cut has hit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Contract {
    /// If a program step on it was cut and it still reads ONES, it can be programmed to ZEROS.
    C1,
    /// There is no second program step before the next erase.
    C2,
    /// As C2, and a unit that was cut can read differently every time.
    C3,
}

impl Contract {
    pub const ALL: [Contract; 3] = [Contract::C1, Contract::C2, Contract::C3];

    /// What a unit still takes before the next erase if a program step on it was cut and it holds this.
    pub fn takes_after_a_cut(self, content: Content) -> Takes {
        match self == Contract::C1 && content == Content::ONES {
            true => Takes::Zeros,
            false => Takes::Nothing,
        }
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
        let case = |units| Case {
            layout,
            contract,
            image_sectors,
            units,
        };
        let steps = case(0).steps();
        let units = match layout {
            Layout::L1 => vec![steps],
            Layout::L2 => vec![1, 2],
            Layout::Trial if image_sectors > 1 => vec![2, 3],
            // In the last one a log has room for a mark per step. The other two fill up.
            Layout::L3 | Layout::Trial => vec![2, 3, steps + 1],
        };
        units.into_iter().map(case).collect()
    }

    /// The steps that the marks count. Each of them copies a sector.
    pub fn steps(&self) -> u32 {
        match self.layout {
            Layout::Trial => 6 * self.image_sectors,
            _ => 3 * self.image_sectors,
        }
    }

    /// What the application can do after a boot that got through.
    pub fn calls(&self) -> &'static [Call] {
        match self.layout {
            Layout::Trial => &[Call::Ask, Call::Confirm],
            _ => &[Call::Ask],
        }
    }

    /// Whether the marks have room, and whether the simulation has names for all units.
    pub fn is_possible(&self) -> bool {
        if !(1..=60).contains(&self.image_sectors) {
            return false;
        }
        let room = match self.layout {
            Layout::L1 => self.steps(),
            Layout::L2 => 1,
            Layout::L3 | Layout::Trial => 2,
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
