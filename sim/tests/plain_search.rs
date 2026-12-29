//! The search again, as plain as possible. It keeps a full copy of the flash for every power-on
//! state, makes every single cut in a run of its own, and lists the contents of torn units on its
//! own. It is slow. For small sizes it has to find the same as the fast search.
use power_cuts::case::{Case, Contract, Layout};
use power_cuts::content::{Content, Image, Unit};
use power_cuts::device::{library, Call, Device, End, Reply};
use power_cuts::due::Failure;
use power_cuts::flash::{Cut, Event, Fate, Op};
use power_cuts::places::{Places, Sector};
use power_cuts::search::Search;
use std::collections::HashSet;

/// Cuts the power at one step. Shaky reads show what the picks say, and all picks are tried.
struct Plan {
    case: Case,
    cut: Option<(u32, Cut)>,
    /// For each shaky read which content it shows, and out of how many.
    picks: Vec<(usize, usize)>,
    used: usize,
}

impl Plan {
    fn new(case: Case) -> Plan {
        Plan {
            case,
            cut: None,
            picks: Vec::new(),
            used: 0,
        }
    }

    /// The same picks again, with a cut.
    fn with_cut(&self, step: u32, cut: Cut) -> Plan {
        Plan {
            cut: Some((step, cut)),
            picks: self.picks.clone(),
            ..Plan::new(self.case)
        }
    }

    /// Counts the picks up like the digits of a number. False when all were tried.
    fn count_up(&mut self) -> bool {
        self.used = 0;
        while let Some((pick, contents)) = self.picks.pop() {
            if pick + 1 < contents {
                self.picks.push((pick + 1, contents));
                return true;
            }
        }
        false
    }
}

impl Fate for Plan {
    fn power(&mut self, step: u32, _op: Op) -> Option<Cut> {
        self.cut
            .clone()
            .filter(|cut| cut.0 == step)
            .map(|cut| cut.1)
    }

    fn shaky_read(&mut self, _: u32, sector: Sector, unit: u32, left: Content) -> Content {
        let mut contents = torn_unit(self.case, sector, unit);
        contents.insert(left);
        let mut contents: Vec<Content> = contents.into_iter().collect();
        contents.sort();
        if self.used == self.picks.len() {
            self.picks.push((0, contents.len()));
        }
        self.used += 1;
        contents[self.picks[self.used - 1].0]
    }

    fn forbidden(&mut self, step: u32, op: Op, _old: Content) -> Option<Content> {
        panic!("step {step} is not allowed: {op:?}");
    }
}

/// The contents that a torn unit can have.
fn torn_unit(case: Case, sector: Sector, unit: u32) -> HashSet<Content> {
    let steps = match case.layout {
        Layout::Trial => 6 * case.image_sectors,
        _ => 3 * case.image_sectors,
    };
    let numbers = (0..=steps).map(Content::number);
    let mut contents = HashSet::from([Content::ONES, Content::GARBAGE]);
    match (sector, unit) {
        (Sector::A(_) | Sector::B(_) | Sector::T, _) => {}
        (Sector::M, unit) if unit < steps => {}
        (Sector::G(_), unit) if unit > 0 => {}
        (Sector::F | Sector::H, 0) => contents.extend([Content::ZEROS]),
        (Sector::R(_) | Sector::G(_), 0) => contents.extend(numbers),
        _ => contents = HashSet::from([Content::GARBAGE]),
    }
    contents
}

/// Everything that a cut during this step can leave behind.
fn torn(case: Case, op: Op, old: &[Unit]) -> HashSet<Vec<Content>> {
    match op {
        // One content is enough under C3. It is not what a read shows.
        Op::Program(_, _, written) if case.contract == Contract::C3 => {
            HashSet::from([vec![written]])
        }
        Op::Erase(_) if case.contract == Contract::C3 => {
            HashSet::from([old.iter().map(|unit| unit.content).collect()])
        }
        Op::Program(sector, unit, written) => {
            let contents = torn_unit(case, sector, unit);
            contents
                .into_iter()
                .chain([written])
                .map(|c| vec![c])
                .collect()
        }
        Op::Erase(sector) if sector.is_data() => HashSet::from([
            vec![Content::ONES; old.len()],
            vec![Content::GARBAGE; old.len()],
            old.iter().map(|unit| unit.content).collect(),
        ]),
        Op::Erase(sector) => {
            let mut all = HashSet::from([Vec::new()]);
            for unit in 0..case.units {
                let mut longer = HashSet::new();
                for contents in &all {
                    for content in torn_unit(case, sector, unit) {
                        longer.insert([&contents[..], &[content]].concat());
                    }
                }
                all = longer;
            }
            all
        }
    }
}

/// Whether the images are complete, in either order.
fn images_are_complete(places: &Places, memory: &[Unit]) -> bool {
    let (n, units) = (places.case.image_sectors, places.case.units);
    let slots = [(Image::X, Image::Y), (Image::Y, Image::X)].map(|(a, b)| {
        let of = |image| {
            (0..n).flat_map(move |i| (0..units).map(move |u| Content::of_image(image, i, u)))
        };
        of(a).chain(of(b)).collect::<Vec<_>>()
    });
    let held = &memory[..2 * (n * units) as usize];
    let contents: Vec<Content> = held.iter().map(|unit| unit.content).collect();
    slots.contains(&contents) && !held.iter().any(|unit| unit.shaky)
}

/// The flash after the application has written a new image to slot B, which gets the names of the old
/// one. So all that changes is what the scratch sector still holds of the old one.
fn with_new_image(places: &Places, memory: &[Unit]) -> Option<Vec<Unit>> {
    let sector = (places.case.image_sectors * places.case.units) as usize;
    let (in_slot_b, scratch) = (&memory[sector..2 * sector], 2 * sector);
    let old: HashSet<Content> = in_slot_b.iter().map(|unit| unit.content).collect();
    let mut memory = memory.to_vec();
    let mut is_another = false;
    for unit in &mut memory[scratch..][..places.case.units as usize] {
        if old.contains(&unit.content) {
            unit.content = Content::GARBAGE;
            is_another = true;
        }
    }
    is_another.then_some(memory)
}

/// Where the runs from one power-on state can lead to.
#[derive(Default)]
struct Reached {
    without_a_cut: HashSet<Vec<Unit>>,
    after_a_cut: HashSet<Vec<Unit>>,
    /// Pairs of a run and a way to cut it.
    cuts: u64,
    image_lost: bool,
}

/// Runs a call from this state with all picks, and again with a cut at every step.
fn run_all(device: &mut Device, call: Call, state: &[Unit], reached: &mut Reached) {
    let places = device.places;
    let units = places.case.units as usize;
    let mut plan = Plan::new(places.case);
    loop {
        device.memory = state.to_vec();
        let end = device.call(call, &mut plan);
        let after = device.memory.clone();
        let ops: Vec<Op> = device
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Step { op, .. } => Some(*op),
                Event::Read { .. } => None,
            })
            .collect();
        let mut again = |step, cut| {
            device.memory = state.to_vec();
            let end = device.call(call, &mut plan.with_cut(step, cut));
            assert_eq!(end, End::PowerCut);
            reached.after_a_cut.insert(device.memory.clone());
            reached.cuts += 1;
            device.memory.clone()
        };
        for (step, op) in (1..).zip(ops) {
            let before = again(step, Cut::Before);
            let old = &before[places.index_of(op.sector()) * units..][..units];
            for left in torn(places.case, op, old) {
                again(step, Cut::During(left));
            }
            again(step, Cut::After);
        }
        if let (End::Returned(reply), Call::Boot) = (&end, call) {
            let calls: &[Call] = match places.case.layout {
                Layout::Trial => &[Call::Ask, Call::Confirm],
                _ => &[Call::Ask],
            };
            for &call in calls {
                run_all(device, call, &after, reached);
            }
            // The old image stays in slot B while the new one is on trial.
            let is_free = *reply != Reply::OnTrial;
            if !images_are_complete(places, &after) {
                reached.image_lost = true;
            } else if let Some(state) = with_new_image(places, &after).filter(|_| is_free) {
                for &call in calls {
                    run_all(device, call, &state, reached);
                }
                reached.without_a_cut.insert(state);
            }
        } else if places.case.contract != Contract::C3 {
            let replies = match (places.case.layout, call) {
                (_, Call::Boot) => unreachable!("handled above"),
                (Layout::Trial, Call::Ask) => &[Reply::Asked, Reply::AlreadyDue][..],
                (_, Call::Ask) => &[Reply::Asked],
                (_, Call::Confirm) => &[Reply::Confirmed, Reply::NoTrial],
            };
            assert!(replies.iter().any(|&reply| end == End::Returned(reply)));
        }
        reached.without_a_cut.insert(after);
        if !plan.count_up() {
            return;
        }
    }
}

/// All states of a case that holds, and all ways to cut the runs that start there.
fn count(places: &Places) -> (u64, u64) {
    let program = library(places);
    let mut device = Device::new(places, &*program);
    let mut seen = HashSet::from([device.memory.clone()]);
    let mut waiting = vec![device.memory.clone()];
    let mut cuts = 0;
    while let Some(state) = waiting.pop() {
        let mut reached = Reached::default();
        run_all(&mut device, Call::Boot, &state, &mut reached);
        assert!(!reached.image_lost);
        cuts += reached.cuts;
        for state in reached.without_a_cut.into_iter().chain(reached.after_a_cut) {
            if seen.insert(state.clone()) {
                waiting.push(state);
            }
        }
    }
    (seen.len() as u64, cuts)
}

/// The smallest number of cuts after which an image is lost.
fn cuts_until_an_image_is_lost(places: &Places) -> u32 {
    let program = library(places);
    let mut device = Device::new(places, &*program);
    let mut seen = HashSet::from([device.memory.clone()]);
    let mut waiting = vec![device.memory.clone()];
    for cuts in 0.. {
        let mut after_one_more = HashSet::new();
        while let Some(state) = waiting.pop() {
            let mut reached = Reached::default();
            run_all(&mut device, Call::Boot, &state, &mut reached);
            if reached.image_lost {
                return cuts;
            }
            let without_a_cut = reached.without_a_cut.into_iter();
            waiting.extend(without_a_cut.filter(|state| seen.insert(state.clone())));
            after_one_more.extend(reached.after_a_cut);
        }
        waiting = after_one_more
            .into_iter()
            .filter(|state| seen.insert(state.clone()))
            .collect();
        assert!(!waiting.is_empty(), "no number of cuts is enough");
    }
    unreachable!("the numbers do not end")
}

fn places(layout: Layout, contract: Contract, image_sectors: u32, units: u32) -> Places {
    Places::new(Case {
        layout,
        contract,
        image_sectors,
        units,
    })
}

fn compare(layout: Layout, contract: Contract, image_sectors: u32, units: u32) {
    let places = places(layout, contract, image_sectors, units);
    let program = library(&places);
    let findings = Search::new(&places, &*program).run();
    if contract == Contract::C3 {
        let cuts = findings.failures[&Failure::ImageLost].cuts;
        assert_eq!(
            cuts_until_an_image_is_lost(&places),
            cuts,
            "{:?}",
            places.case
        );
    } else {
        assert!(findings.holds());
        let counted = (findings.states, findings.cuts);
        assert_eq!(count(&places), counted, "{:?}", places.case);
    }
}

#[test]
fn flag_and_marks() {
    compare(Layout::L1, Contract::C1, 1, 3);
}

#[test]
fn rotating_records() {
    compare(Layout::L2, Contract::C1, 1, 1);
    compare(Layout::L2, Contract::C2, 1, 1);
    compare(Layout::L2, Contract::C3, 1, 1);
}

#[test]
fn two_logs() {
    compare(Layout::L3, Contract::C2, 1, 2);
    compare(Layout::L3, Contract::C3, 1, 2);
}

#[test]
fn on_trial() {
    compare(Layout::Trial, Contract::C2, 1, 2);
    compare(Layout::Trial, Contract::C3, 1, 2);
}

/// Takes minutes even with optimisation: `cargo test --release -- --ignored`.
#[test]
#[ignore = "slow"]
fn larger_sizes() {
    compare(Layout::L1, Contract::C1, 2, 6);
    compare(Layout::L2, Contract::C2, 1, 2);
    compare(Layout::L2, Contract::C2, 2, 2);
    compare(Layout::L3, Contract::C2, 1, 3);
    compare(Layout::L3, Contract::C1, 1, 4);
    compare(Layout::L3, Contract::C3, 1, 4);
    compare(Layout::L3, Contract::C3, 2, 2);
}
