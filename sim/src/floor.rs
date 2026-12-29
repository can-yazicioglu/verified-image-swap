//! Every power cut in the life of the lowest version, on the compiled library.
//!
//! This search is much smaller than the one for the images and needs no shortcuts. It keeps a full
//! copy of the flash for each power-on, and makes every cut in a run of its own. The flash is that of
//! L3 with images of one sector, which nobody touches here. Its records can hold the versions 0 to 3.
use crate::case::{Case, Contract, Layout};
use crate::choices::{Options, Script, Scripted};
use crate::content::Unit;
use crate::explore::readable;
use crate::flash::{Cut, Event, NoCuts, Op, SimFlash, Stop};
use crate::places::{Places, Sector};
use crate::torn;
use image_swap::Floor;
use std::collections::{BTreeSet, HashSet};

/// The highest version that is ever asked for.
const HIGHEST: u32 = 3;

/// A power-on: what the flash holds, and all versions that a read may give there. After a call that
/// got through this is one version, and after a cut it can be the old or the new one.
#[derive(Clone, PartialEq, Eq, Hash)]
struct PowerOn {
    memory: Vec<Unit>,
    right: BTreeSet<u32>,
}

/// What the search has found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Findings {
    pub contract: Contract,
    pub units: u32,
    /// Different contents of the flash when the power comes on, and all ways to cut the runs that
    /// start there. Only counted if nothing goes wrong.
    pub counted: Option<(u64, u64)>,
    /// The smallest number of cuts after which a read gives a lower version than it must.
    pub goes_down: Option<u32>,
    /// The same for a version that is too high.
    pub too_high: Option<u32>,
}

impl Findings {
    pub fn holds(&self) -> bool {
        self.goes_down.is_none() && self.too_high.is_none()
    }

    /// The proofs ask for steady reads.
    pub fn is_as_expected(&self) -> bool {
        self.holds() == self.contract.reads_are_steady()
    }

    /// One line of the table.
    pub fn row(&self) -> String {
        let name = format!("version under {:?}", self.contract);
        let (states, cuts) = self.counted.unzip();
        let counted = format!("{:>9}{:>12}", readable(states), readable(cuts));
        let goes_down = readable(self.goes_down.map(u64::from));
        let units = self.units;
        format!(
            "{name:<18}{units:>2}{counted}  {:<7}{goes_down:>6}",
            self.verdict()
        )
    }

    pub fn verdict(&self) -> &'static str {
        match self.holds() {
            true => "holds",
            false => "broken",
        }
    }
}

/// What stands above the rows.
pub fn head() -> String {
    let counted = format!("{:>9}{:>12}", "states", "cuts");
    format!(
        "\nThe lowest version that may run, and the cuts until it goes down\n\n{:<18}{:>2}{counted}  {:<7}{:>6}",
        "", "U", "verdict", "down"
    )
}

/// All contracts and sizes.
pub fn search_all() -> Vec<Findings> {
    let sizes = |contract| [2, 3].map(|units| search(contract, units));
    Contract::ALL.into_iter().flat_map(sizes).collect()
}

struct Search {
    places: Places,
    options: Options,
    floor: Floor,
}

/// One run of the library.
struct Run<T> {
    result: Result<T, Stop>,
    after: Vec<Unit>,
    steps: Vec<Op>,
}

impl Search {
    fn run<T>(
        &self,
        memory: &[Unit],
        script: &mut Script,
        cut: Option<(u32, Cut)>,
        call: impl Fn(&Floor, &mut SimFlash) -> Result<T, Stop>,
    ) -> Run<T> {
        let (mut after, mut events) = (memory.to_vec(), Vec::new());
        let mut fate = Scripted {
            places: &self.places,
            options: &self.options,
            script,
            cut,
        };
        let mut flash = SimFlash::new(&self.places, &mut after, &mut fate, &mut events);
        let result = call(&self.floor, &mut flash);
        let step = |event: Event| match event {
            Event::Step { op, allowed, .. } => {
                assert!(allowed, "{op:?} is not allowed");
                Some(op)
            }
            Event::Read { .. } => None,
        };
        Run {
            result,
            after,
            steps: events.into_iter().filter_map(step).collect(),
        }
    }

    /// Every way to cut a run with these steps. `memory` is the flash before the first one.
    fn cuts(&self, memory: &[Unit], steps: &[Op]) -> Vec<(u32, Cut)> {
        let units = self.places.case.units as usize;
        let mut now = memory.to_vec();
        let mut cuts = Vec::new();
        for (number, &op) in (1..).zip(steps) {
            let sector = &mut now[self.places.index_of(op.sector()) * units..][..units];
            let contents = |units: Vec<Unit>| units.iter().map(|unit| unit.content).collect();
            let left: Vec<Vec<_>> = match op {
                Op::Erase(name) => {
                    let torn = torn::by_erase(&self.places, name, sector);
                    sector.fill(Unit::ERASED);
                    torn.into_iter().map(contents).collect()
                }
                Op::Program(name, unit, written) => {
                    let torn = torn::by_program(&self.places, name, unit, written);
                    sector[unit as usize] = Unit::programmed(written);
                    torn.into_iter().map(|unit| contents(vec![unit])).collect()
                }
            };
            cuts.push((number, Cut::Before));
            cuts.extend(left.into_iter().map(|left| (number, Cut::During(left))));
            cuts.push((number, Cut::After));
        }
        cuts
    }
}

/// Goes through every life in which the device reads the lowest version at each power-on and then
/// raises it to one of the versions, or does not.
pub fn search(contract: Contract, units: u32) -> Findings {
    let places = Places::new(Case {
        layout: Layout::L3,
        contract,
        image_sectors: 1,
        units,
    });
    let [first, second, pointer] =
        [Sector::G(0), Sector::G(1), Sector::H].map(|sector| places.number_of(sector));
    let (mut memory, mut events, mut fate) = (places.at_the_start(), Vec::new(), NoCuts);
    let mut flash = SimFlash::new(&places, &mut memory, &mut fate, &mut events);
    let floor = Floor::new(&flash, [first, second], pointer).expect("these sectors fit");
    floor.format(&mut flash).expect("format without a cut");
    let search = Search {
        options: Options::new(&places),
        places,
        floor,
    };

    let mut found = Findings {
        contract,
        units,
        counted: None,
        goes_down: None,
        too_high: None,
    };
    let start = PowerOn {
        memory,
        right: BTreeSet::from([0]),
    };
    let mut seen = HashSet::from([start.clone()]);
    let (mut level, mut cuts, mut ways) = (vec![start], 0, std::collections::HashMap::new());
    while !level.is_empty() {
        let mut after_a_cut = Vec::new();
        while let Some(power_on) = level.pop() {
            let mut count = 0;
            let mut reads = Script::default();
            while reads.next_run() {
                let read = search.run(&power_on.memory, &mut reads, None, |floor, flash| {
                    floor.get(flash)
                });
                let version = read.result.expect("a read without a cut");
                if power_on.right.iter().all(|&right| version < right) {
                    found.goes_down.get_or_insert(cuts);
                } else if !power_on.right.contains(&version) {
                    found.too_high.get_or_insert(cuts);
                }
                for wish in 1..=HIGHEST {
                    let raise = |floor: &Floor, flash: &mut SimFlash| floor.raise(flash, wish);
                    let higher = version.max(wish);
                    let mut script = Script::default();
                    while script.next_run() {
                        let whole = search.run(&power_on.memory, &mut script, None, raise);
                        assert_eq!(whole.result, Ok(()));
                        let next = PowerOn {
                            memory: whole.after,
                            right: BTreeSet::from([higher]),
                        };
                        if seen.insert(next.clone()) {
                            level.push(next);
                        }
                        for (step, cut) in search.cuts(&power_on.memory, &whole.steps) {
                            count += 1;
                            let cut = Some((step, cut));
                            let run =
                                search.run(&power_on.memory, &mut script.same_picks(), cut, raise);
                            assert_eq!(run.result, Err(Stop::PowerCut));
                            after_a_cut.push(PowerOn {
                                memory: run.after,
                                right: BTreeSet::from([version, higher]),
                            });
                        }
                    }
                }
            }
            ways.insert(power_on.memory, count);
        }
        if !found.holds() {
            return found;
        }
        level = after_a_cut
            .into_iter()
            .filter(|next| seen.insert(next.clone()))
            .collect();
        cuts += 1;
    }
    found.counted = Some((ways.len() as u64, ways.values().sum()));
    found
}
