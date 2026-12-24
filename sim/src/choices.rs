//! All ways in which the open points of a run can turn out.
//!
//! Where the rules leave something open, a run picks one of several options. To see all of them the
//! same run is repeated, each time with the next combination of picks.
use crate::content::Content;
use crate::flash::{Cut, Fate, Op};
use crate::places::{Places, Sector};
use crate::torn;

/// One combination of picks after the other. A run without open points happens once.
#[derive(Clone, Default, Debug)]
pub struct Script {
    /// What was picked, and out of how many options.
    picks: Vec<(usize, usize)>,
    used: usize,
    begun: bool,
}

impl Script {
    /// Gets ready for the next run. Returns false when there is none.
    pub fn next_run(&mut self) -> bool {
        self.picks.truncate(self.used);
        self.used = 0;
        if !self.begun {
            self.begun = true;
            return true;
        }
        // The last pick changes first.
        while let Some((pick, options)) = self.picks.pop() {
            if pick + 1 < options {
                self.picks.push((pick + 1, options));
                return true;
            }
        }
        false
    }

    /// The picks of the last run once more.
    pub fn same_picks(&self) -> Script {
        Script {
            used: 0,
            ..self.clone()
        }
    }

    /// Whether anything was open in the last run.
    pub fn has_picks(&self) -> bool {
        self.used > 0
    }

    fn pick(&mut self, options: usize) -> usize {
        if self.used == self.picks.len() {
            self.picks.push((0, options));
        }
        let (pick, _) = self.picks[self.used];
        self.used += 1;
        pick
    }
}

/// The contents that a torn unit can show, for every unit of the flash.
pub struct Options {
    listed: Vec<Vec<Vec<Content>>>,
}

impl Options {
    pub fn new(places: &Places) -> Options {
        let of_sector = |&sector: &Sector| {
            let units = 0..places.case.units;
            units
                .map(|unit| torn::listed(places, sector, unit))
                .collect()
        };
        Options {
            listed: places.sectors.iter().map(of_sector).collect(),
        }
    }
}

/// A run in which every open point follows a script. It has one cut or none.
pub struct Scripted<'a> {
    pub places: &'a Places,
    pub options: &'a Options,
    pub script: &'a mut Script,
    /// The number of the step that is hit, and the cut.
    pub cut: Option<(u32, Cut)>,
}

impl Scripted<'_> {
    /// Picks one of `first`, or one of the other contents that are listed for this unit.
    fn pick(&mut self, sector: Sector, unit: u32, first: &[Content]) -> Content {
        let listed = &self.options.listed[self.places.index_of(sector)][unit as usize];
        let mut others = listed.iter().filter(|content| !first.contains(content));
        let pick = self.script.pick(first.len() + others.clone().count());
        match pick.checked_sub(first.len()) {
            None => first[pick],
            Some(other) => *others.nth(other).expect("one of the options"),
        }
    }
}

impl Fate for Scripted<'_> {
    fn power(&mut self, step: u32, _op: Op) -> Option<Cut> {
        let (_, cut) = self.cut.take_if(|(hit, _)| *hit == step)?;
        Some(cut)
    }

    fn shaky_read(&mut self, _read: u32, sector: Sector, unit: u32, left: Content) -> Content {
        self.pick(sector, unit, &[left])
    }

    fn forbidden(&mut self, _step: u32, op: Op, old: Content) -> Option<Content> {
        let Op::Program(sector, unit, written) = op else {
            unreachable!("an erase is always allowed");
        };
        if self.places.case.contract.reads_are_steady() {
            // The first pick is a step that has no effect at all.
            let first = [old, written];
            let first = &first[usize::from(old == written)..];
            Some(self.pick(sector, unit, first))
        } else {
            // The unit is shaky now. What it shows is picked at every read.
            Some(written)
        }
    }
}
