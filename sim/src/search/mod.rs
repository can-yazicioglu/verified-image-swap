//! The exhaustive search over all power-on states of a case.
//!
//! From every power-on state the library runs without a cut. This run also shows what every cut
//! does: until the cut nothing is different, and after it the RAM is lost. So the contents of the
//! flash before, during and after every step are the next power-on states. To see that the library
//! does stop there, the same run is made again with a real cut at each of these points.
mod count;
mod real_cuts;
mod shortest;

use crate::choices::{Options, Script, Scripted};
use crate::content::{Content, Image, Unit};
use crate::device::{Call, Device, End, Fault, Program, Reply};
use crate::due::{Due, Failure, Order};
use crate::flash::{Cut, Event, Op};
use crate::places::{Places, Sector};
use crate::states::{Map, Sectors, Set, State, ANY_TORN, MOST_SECTORS};
use crate::torn;
use real_cuts::CutRuns;
use std::collections::BTreeMap;

/// How far a power-on is from the start. Fewer cuts come first, then fewer power-ons.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Distance {
    pub cuts: u32,
    /// With the present one.
    pub power_ons: u32,
}

/// The result of a search.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Findings {
    /// Different power-on states.
    pub states: u64,
    /// Pairs of a power-on state and one way to cut the run that starts there.
    pub cuts: u64,
    /// The smallest distance of each kind of failure. If the search is complete, a kind that is
    /// missing cannot happen.
    pub failures: BTreeMap<Failure, Distance>,
    pub is_complete: bool,
    /// The first failure of any other kind. One that is wrong on any flash comes before the others.
    pub fault: Option<(Distance, Fault)>,
}

impl Findings {
    pub fn holds(&self) -> bool {
        self.failures.is_empty() && self.fault.is_none()
    }

    /// Whether the library has done something that is wrong on any flash.
    pub fn has_misbehaved(&self) -> bool {
        self.fault
            .as_ref()
            .is_some_and(|(_, fault)| fault.is_always_wrong())
    }
}

/// How often a search has called the library. In the largest cases this is far less than once for each
/// state. States that differ only in what a cut erase has left in a sector of marks are run together, as
/// long as the library does not look at this sector.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Work {
    pub runs: u64,
    /// So many of the runs were cut.
    pub cut_runs: u64,
}

/// A power-on state and what is due there. Nothing is due any more once an image is lost.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    state: State,
    due: Option<Due>,
}

struct Node {
    key: Key,
    distance: Distance,
    /// The power-on before this one.
    from: Option<u32>,
    done: bool,
    /// Other nodes have taken the place of this one.
    split: bool,
    /// In how many ways the run that starts here can be cut.
    ways: u64,
}

/// All different runs of one call from one state.
struct Runs {
    call: Call,
    state: State,
    script: Script,
    /// The steps and the reply of each run so far.
    seen: Set<(Vec<Event>, Option<Reply>)>,
}

impl Runs {
    fn new(call: Call, state: State) -> Runs {
        Runs {
            call,
            state,
            script: Script::default(),
            seen: Set::default(),
        }
    }
}

/// How one run went. It was not cut.
struct Run {
    /// What the call returned, if it did.
    reply: Option<Reply>,
    after: State,
    /// In how many ways the run can be cut.
    ways: u64,
}

/// One way to cut a run.
#[derive(Clone, Copy)]
struct Way {
    /// The step that is hit, as an index in the list of events.
    event: usize,
    moment: Moment,
    /// What the cut leaves.
    state: State,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Moment {
    Before,
    During,
    After,
}

/// The library has looked at the content of a sector that was still open.
#[derive(Debug)]
struct LookedInside;

pub struct Search<'a> {
    places: &'a Places,
    device: Device<'a>,
    options: Options,
    sectors: Sectors<'a>,
    /// Keep all contents of a torn sector of marks together until the library looks at them.
    grouped: bool,
    nodes: Vec<Node>,
    seen: Map<Key, u32>,
    waiting: BTreeMap<Distance, Vec<u32>>,
    /// The node that is being looked at.
    now: u32,
    /// All ways to cut the last run.
    ways: Vec<Way>,
    cut_runs: CutRuns,
    /// What the application has done already, after which boots, and in how many ways that can be cut.
    /// The library keeps nothing in RAM between two calls, so only the state counts.
    called: Map<(Call, Key), u64>,
    findings: Findings,
    failed_at: BTreeMap<Failure, u32>,
    work: Work,
}

impl<'a> Search<'a> {
    pub fn new(places: &'a Places, program: &'a dyn Program) -> Search<'a> {
        assert!(
            places.sectors.len() <= MOST_SECTORS,
            "the images are too large for a search"
        );
        let mut search = Search {
            places,
            device: Device::new(places, program),
            options: Options::new(places),
            sectors: Sectors::new(places),
            grouped: true,
            nodes: Vec::new(),
            seen: Map::default(),
            waiting: BTreeMap::new(),
            now: 0,
            ways: Vec::new(),
            cut_runs: CutRuns::default(),
            called: Map::default(),
            findings: Findings::default(),
            failed_at: BTreeMap::new(),
            work: Work::default(),
        };
        let state = search.state_of_device();
        let due = Some(Due::at_rest(places.case.layout, Order::XY));
        let distance = Distance {
            cuts: 0,
            power_ons: 1,
        };
        search.add(Key { state, due }, distance, None);
        search
    }

    /// Treats every content of a torn sector as a state of its own from the beginning. This takes
    /// longer and gives the same numbers.
    pub fn one_by_one(mut self) -> Search<'a> {
        self.grouped = false;
        self
    }

    /// Looks at every state that can be reached, those after fewer cuts first. Stops early if there
    /// is nothing more to learn.
    pub fn run(&mut self) -> Findings {
        while let Some((distance, nodes)) = self.waiting.pop_first() {
            for node in nodes {
                self.now = node;
                if std::mem::replace(&mut self.nodes[node as usize].done, true) {
                    continue;
                }
                if let Err(LookedInside) = self.visit() {
                    self.split();
                }
                // The first failure of each kind is the one with the fewest cuts.
                let all_found = self.failed_at.len() == Failure::ALL.len();
                if all_found || self.is_hopeless(distance) {
                    self.count();
                    self.findings.is_complete = all_found;
                    return self.findings.clone();
                }
            }
        }
        self.count();
        self.findings.is_complete = true;
        self.findings.clone()
    }

    pub fn work(&self) -> Work {
        self.work
    }

    /// A library that fails without a cut, or goes on after the first one, is wrong in itself.
    fn is_hopeless(&self, distance: Distance) -> bool {
        distance.cuts == 0 && !self.findings.holds()
    }

    /// Runs a boot from the present state, and after it whatever the application can do, with and
    /// without a new image before.
    fn visit(&mut self) -> Result<(), LookedInside> {
        let Key { state, due } = self.nodes[self.now as usize].key;
        if due.is_some() && !self.images_matter(state) {
            self.leave_data_out();
            return Ok(());
        }
        let mut boots = Runs::new(Call::Boot, state);
        while let Some(boot) = self.next_run(&mut boots)? {
            let after_cut = due.map(|due| due.after_cut(Call::Boot));
            self.reach_all_ways(after_cut);
            let mut ways = boot.ways;
            if let Some(reply) = boot.reply {
                let due = self.judge(boot.after, reply, due);
                self.reach(boot.after, due, 0);
                ways += self.calls_after_boot(boot.after, due)?;
                if let Some(state) = self.with_new_image(boot.after, due) {
                    self.reach(state, due, 0);
                    ways += self.calls_after_boot(state, due)?;
                }
            } else {
                self.reach(boot.after, after_cut, 0);
            }
            let node = &mut self.nodes[self.now as usize];
            node.ways = ways;
            // Every step that is not allowed can end in several ways, and there can be many of them.
            let distance = node.distance;
            if self.is_hopeless(distance) {
                break;
            }
        }
        Ok(())
    }

    /// The state after the application has written a new image to slot B, if that is another state. No
    /// new image comes after one was lost, or while an image is on trial.
    fn with_new_image(&mut self, state: State, due: Option<Due>) -> Option<State> {
        let index = self.places.index_of(Sector::T);
        let scratch = self.sectors.units(state.sector(index));
        let renamed = due?.order_at_rest()?.after_new_image(scratch);
        let renamed = state.with(index, self.sectors.store(&renamed));
        (renamed != state).then_some(renamed)
    }

    /// Everything that the application can do after a boot that returned. Gives the number of ways to
    /// cut it.
    fn calls_after_boot(&mut self, state: State, due: Option<Due>) -> Result<u64, LookedInside> {
        let calls = self.places.case.calls().iter();
        calls
            .map(|&call| self.call_after_boot(call, state, due))
            .sum()
    }

    fn call_after_boot(
        &mut self,
        call: Call,
        state: State,
        due: Option<Due>,
    ) -> Result<u64, LookedInside> {
        let key = Key { state, due };
        if let Some(&ways) = self.called.get(&(call, key)) {
            return Ok(ways);
        }
        let mut ways = 0;
        let mut runs = Runs::new(call, state);
        while let Some(run) = self.next_run(&mut runs)? {
            self.reach_all_ways(due.map(|due| due.after_cut(call)));
            let due = due.map(|due| match run.reply {
                Some(reply) => {
                    if !due.allows(call, reply) {
                        self.note_fault(Fault::wrong_reply(call, reply), 0);
                    }
                    due.after(call, reply)
                }
                None => due.after_cut(call),
            });
            self.reach(run.after, due, 0);
            ways = run.ways;
        }
        self.called.insert((call, key), ways);
        Ok(ways)
    }

    /// Makes the next run that is different from the ones before, and collects all ways to cut it.
    fn next_run(&mut self, runs: &mut Runs) -> Result<Option<Run>, LookedInside> {
        while runs.script.next_run() {
            let end = self.call(runs.call, runs.state, &mut runs.script, None);
            let open = runs.state.any_torn();
            if open.is_some_and(|index| self.device.consulted & (1 << index) != 0) {
                return Err(LookedInside);
            }
            let reply = match end {
                End::Returned(reply) => Some(reply),
                End::Fault(fault) => {
                    self.note_fault(fault, 0);
                    None
                }
                End::PowerCut | End::Forbidden => unreachable!("nothing stops this run"),
            };
            // Shaky reads can show many things that make no difference.
            let steps = self
                .device
                .events
                .iter()
                .filter(|e| matches!(e, Event::Step { .. }));
            if runs.script.has_picks() && !runs.seen.insert((steps.copied().collect(), reply)) {
                continue;
            }
            let forbidden = |event: &Event| matches!(event, Event::Step { allowed: false, .. });
            if self.device.events.iter().any(forbidden) {
                self.note(Failure::ForbiddenStep);
            }
            let (after, ways) = self.follow(runs.state);
            debug_assert!(
                self.describes_device(after),
                "the state is what the flash holds"
            );
            self.cut_for_real(runs);
            return Ok(Some(Run { reply, after, ways }));
        }
        Ok(None)
    }

    /// Runs a call from this state, with a cut or without one.
    fn call(
        &mut self,
        call: Call,
        state: State,
        script: &mut Script,
        cut: Option<(u32, Cut)>,
    ) -> End {
        self.work.runs += 1;
        self.work.cut_runs += u64::from(cut.is_some());
        let units = self.places.case.units as usize;
        for (index, sector) in self.device.memory.chunks_mut(units).enumerate() {
            let id = match state.sector(index) {
                // The library must not look at it, so any of the contents will do.
                ANY_TORN => self.sectors.torn_marks(index)[0],
                id => id,
            };
            sector.copy_from_slice(self.sectors.units(id));
        }
        let mut fate = Scripted {
            places: self.places,
            options: &self.options,
            script,
            cut,
        };
        self.device.call(call, &mut fate)
    }

    /// Follows the steps of the last run from this state, and collects what each cut leaves.
    fn follow(&mut self, mut state: State) -> (State, u64) {
        self.ways.clear();
        let mut count = 0;
        for (event, &happened) in self.device.events.iter().enumerate() {
            let Event::Step { op, allowed, left } = happened else {
                continue;
            };
            let index = self.places.index_of(op.sector());
            let only_open = state.any_torn().is_none_or(|open| open == index);
            let mut way = |moment, state| {
                self.ways.push(Way {
                    event,
                    moment,
                    state,
                })
            };
            let change = self.sectors.change(state.sector(index), op, left);
            way(Moment::Before, state);
            count += 2;
            // A step that is not allowed leaves anything, also if it is not cut.
            if allowed {
                count += change.if_cut.len() as u64;
                let marks = matches!(op, Op::Erase(sector) if !sector.is_data());
                if self.grouped && marks && only_open {
                    way(Moment::During, state.with(index, ANY_TORN));
                } else {
                    for &id in change.if_cut.iter() {
                        way(Moment::During, state.with(index, id));
                    }
                }
            }
            state = state.with(index, change.if_completed);
            way(Moment::After, state);
        }
        (state, count)
    }

    /// Compares the images after a boot with what was due. Gives what is due from now on.
    fn judge(&mut self, state: State, reply: Reply, due: Option<Due>) -> Option<Due> {
        let due = due?;
        let order = self.order(state);
        match order {
            None => self.note(Failure::ImageLost),
            Some(order) if !due.right_orders(reply).contains(&order) => {
                self.note(Failure::WrongOrder);
            }
            Some(_) if !due.allows(Call::Boot, reply) => {
                self.note_fault(Fault::wrong_reply(Call::Boot, reply), 0);
            }
            Some(_) => {}
        }
        order.map(|order| due.after_boot(reply, order))
    }

    /// The order of the images, if both are complete.
    fn order(&self, state: State) -> Option<Order> {
        Order::of(self.places, |index| match state.sector(index) {
            // Only a sector of marks can be open.
            ANY_TORN => &[],
            id => self.sectors.units(id),
        })
    }

    fn note(&mut self, failure: Failure) {
        let distance = self.nodes[self.now as usize].distance;
        self.findings.failures.entry(failure).or_insert(distance);
        self.failed_at.entry(failure).or_insert(self.now);
    }

    /// Notes a failure of another kind, so many cuts after the present power-on.
    fn note_fault(&mut self, fault: Fault, more_cuts: u32) {
        let mut distance = self.nodes[self.now as usize].distance;
        distance.cuts += more_cuts;
        if self.findings.fault.is_none()
            || fault.is_always_wrong() && !self.findings.has_misbehaved()
        {
            self.findings.fault = Some((distance, fault));
        }
    }

    /// Whether something new about the images can still be found out from this state.
    fn images_matter(&self, state: State) -> bool {
        let found = |failure| self.failed_at.contains_key(&failure);
        if !found(Failure::ImageLost) {
            return true;
        }
        // The wrong order needs both images. What is nowhere in flash does not come back.
        !found(Failure::WrongOrder) && self.images_exist(state)
    }

    /// Whether every unit of both images is still somewhere in the slots or in the scratch sector.
    fn images_exist(&self, state: State) -> bool {
        let sectors = self.places.sectors.iter().enumerate();
        let data = sectors.filter(|(_, sector)| sector.is_data());
        let units = data.flat_map(|(index, _)| self.sectors.units(state.sector(index)));
        let held: Set<Content> = units.map(|unit| unit.content).collect();
        (0..self.places.case.image_sectors).all(|sector| {
            (0..self.places.case.units).all(|unit| {
                let mut images = [Image::X, Image::Y].into_iter();
                images.all(|image| held.contains(&Content::of_image(image, sector, unit)))
            })
        })
    }

    fn reach_all_ways(&mut self, due: Option<Due>) {
        let ways = std::mem::take(&mut self.ways);
        // The state after a step is also the state before the next one.
        for same in ways.chunk_by(|one, next| one.state == next.state) {
            self.reach(same[0].state, due, 1);
        }
        self.ways = ways;
    }

    /// From the present node the next power-on can find this state, after so many more cuts.
    fn reach(&mut self, state: State, due: Option<Due>, more_cuts: u32) {
        let Distance { cuts, power_ons } = self.nodes[self.now as usize].distance;
        let distance = Distance {
            cuts: cuts + more_cuts,
            power_ons: power_ons + 1,
        };
        let key = self.key(state, due);
        self.add(key, distance, Some(self.now));
    }

    /// When an image is lost, only forbidden steps are left to be found. Then the data makes no
    /// difference: it is only copied, and each copy begins with an erase.
    fn key(&mut self, state: State, due: Option<Due>) -> Key {
        if due.is_some() && self.images_matter(state) {
            return Key { state, due };
        }
        let garbage = Unit::programmed(Content::GARBAGE);
        let garbage = self
            .sectors
            .store(&vec![garbage; self.places.case.units as usize]);
        let mut state = state;
        for (index, sector) in self.places.sectors.iter().enumerate() {
            if sector.is_data() {
                state = state.with(index, garbage);
            }
        }
        Key { state, due: None }
    }

    fn add(&mut self, key: Key, distance: Distance, from: Option<u32>) {
        let new = self.nodes.len() as u32;
        let node = *self.seen.entry(key).or_insert(new);
        if node == new {
            self.nodes.push(Node {
                key,
                distance,
                from,
                done: false,
                split: false,
                ways: 0,
            });
        } else {
            let old = &mut self.nodes[node as usize];
            if old.done || old.distance <= distance {
                return;
            }
            old.distance = distance;
            old.from = from;
        }
        self.waiting.entry(distance).or_default().push(node);
    }

    /// Puts one node for each content of the open sector in the place of the present node.
    fn split(&mut self) {
        let node = &mut self.nodes[self.now as usize];
        node.split = true;
        let (key, distance, from) = (node.key, node.distance, node.from);
        let open = key.state.any_torn().expect("an open sector");
        for &id in self.sectors.torn_marks(open).clone().iter() {
            let state = key.state.with(open, id);
            self.add(Key { state, ..key }, distance, from);
        }
    }

    /// Puts a node without the images in the place of the present node.
    fn leave_data_out(&mut self) {
        let node = &mut self.nodes[self.now as usize];
        node.split = true;
        let (state, distance, from) = (node.key.state, node.distance, node.from);
        let key = self.key(state, None);
        self.add(key, distance, from);
    }

    /// Whether this state says the same as the simulated flash.
    fn describes_device(&self, state: State) -> bool {
        let units = self.places.case.units as usize;
        let mut sectors = self.device.memory.chunks(units).enumerate();
        sectors.all(|(index, held)| {
            let sector = self.places.sectors[index];
            let id = state.sector(index);
            if id == ANY_TORN {
                return true;
            }
            let mut units = (0..).zip(self.sectors.units(id).iter().zip(held));
            units.all(|(unit, (known, held))| {
                let content = torn::one_name(self.places, sector, unit, held.content);
                // What a shaky unit holds means nothing.
                (known.takes, known.shaky) == (held.takes, held.shaky)
                    && (known.content == content || held.shaky)
            })
        })
    }

    fn state_of_device(&mut self) -> State {
        let units = self.places.case.units as usize;
        let mut state = State::EMPTY;
        for (index, sector) in self.device.memory.chunks(units).enumerate() {
            state = state.with(index, self.sectors.store(sector));
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case::{Case, Contract, Layout};
    use crate::device::library;
    use crate::replay::replay;

    /// When both kinds of wrong images are known, the search goes on without the data. It has to
    /// find the same forbidden step, and the run that is written down has to have the right data.
    #[test]
    fn without_the_data_the_same_step_is_forbidden() {
        for (contract, image_sectors) in [(Contract::C2, 1), (Contract::C2, 2), (Contract::C3, 1)] {
            for case in Case::of_size(Layout::L1, contract, image_sectors) {
                let places = Places::new(case);
                let program = library(&places);
                let mut search = Search::new(&places, &*program);
                let findings = search.run();
                let run = search.shortest_run(Failure::ForbiddenStep).unwrap();

                let mut without = Search::new(&places, &*program);
                without.failed_at = [(Failure::WrongOrder, 0), (Failure::ImageLost, 0)].into();
                let step = without.run().failures[&Failure::ForbiddenStep];
                assert_eq!(step, findings.failures[&Failure::ForbiddenStep]);
                assert_eq!(
                    without.shortest_run(Failure::ForbiddenStep),
                    Some(run.clone())
                );
                assert_eq!(replay(&run).map(|power_ons| power_ons.len()), Ok(3));
            }
        }
    }
}
