//! Writes down the shortest run to a failure.
//!
//! A node only remembers where it was reached from. The runs in between are made once more, until
//! one of them leads to the next node.
use super::{Key, Moment, Runs, Search, Way};
use crate::device::{Call, Reply};
use crate::due::{Due, Failure};
use crate::flash::{Cut, Event};
use crate::states::{State, ANY_TORN};
use crate::written::{Line, WrittenRun};

const NO_LOOK: &str = "no sector is open here";

/// A power-on on the way to a failure.
#[derive(Clone, Copy)]
struct Stage {
    key: Key,
    cuts: u32,
}

impl Search<'_> {
    /// The run with the fewest cuts to this failure. Among those it is the one with the fewest
    /// power-ons, and among those the first one that the search has found.
    pub fn shortest_run(&mut self, failure: Failure) -> Option<WrittenRun> {
        let stages = self.stages_to(*self.failed_at.get(&failure)?);
        let grouped = std::mem::replace(&mut self.grouped, false);
        let mut state = stages[0].key.state;
        let mut power_ons = Vec::new();
        for pair in stages.windows(2) {
            let is_cut = pair[1].cuts > pair[0].cuts;
            let due = pair[0].key.due;
            let (lines, next) = self.lines_between(state, due, pair[1].key, is_cut);
            power_ons.push(lines);
            state = next;
        }
        let due = stages.last().and_then(|stage| stage.key.due);
        power_ons.push(self.lines_to_failure(state, due, failure));
        self.grouped = grouped;
        Some(WrittenRun {
            comment: Vec::new(),
            case: self.places.case,
            failure,
            power_ons,
        })
    }

    /// The power-ons that lead to a node. No sector is open in any of them.
    fn stages_to(&self, node: u32) -> Vec<Stage> {
        let mut stages: Vec<Stage> = Vec::new();
        let mut next = Some(node);
        while let Some(at) = next {
            let node = &self.nodes[at as usize];
            let (mut key, cuts) = (node.key, node.distance.cuts);
            if let Some(open) = key.state.any_torn() {
                // The library did not look at it, so every content is right for this power-on. A
                // later one may need the content that it has found there.
                let torn = self.sectors.torn_marks(open);
                let later = stages.last().map(|stage| stage.key.state.sector(open));
                let content = later.filter(|id| torn.contains(id)).unwrap_or(torn[0]);
                key.state = key.state.with(open, content);
            }
            stages.push(Stage { key, cuts });
            next = node.from;
        }
        stages.reverse();
        stages
    }

    /// The lines of the first power-on in this state that leads to the next stage, and the state
    /// that it leads to.
    fn lines_between(
        &mut self,
        state: State,
        due: Option<Due>,
        to: Key,
        is_cut: bool,
    ) -> (Vec<Line>, State) {
        let mut boots = Runs::new(Call::Boot, state);
        while let Some(boot) = self.next_run(&mut boots).expect(NO_LOOK) {
            if let Some(found) = self.lines_to_cut(Call::Boot, due, to).filter(|_| is_cut) {
                return found;
            }
            let Some(reply) = boot.reply else {
                continue;
            };
            let mut lines = self.lines_to_reply(Call::Boot, reply);
            let due = due.and(self.order(boot.after)).map(Due::at_rest);
            if let Some((more, state)) = self.lines_after_boot(boot.after, due, to, is_cut) {
                lines.extend(more);
                return (lines, state);
            }
            if let Some(renamed) = self.with_new_image(boot.after, due) {
                if let Some((more, state)) = self.lines_after_boot(renamed, due, to, is_cut) {
                    lines.push(Line::NewImage);
                    lines.extend(more);
                    return (lines, state);
                }
            }
        }
        unreachable!("the search has found a way");
    }

    /// The same for what the application does after a boot: it asks for a swap, or it does not.
    fn lines_after_boot(
        &mut self,
        state: State,
        due: Option<Due>,
        to: Key,
        is_cut: bool,
    ) -> Option<(Vec<Line>, State)> {
        if !is_cut && self.is_same(to, state, due) {
            return Some((Vec::new(), state));
        }
        let mut asks = Runs::new(Call::Ask, state);
        while let Some(ask) = self.next_run(&mut asks).expect(NO_LOOK) {
            let cut = self.lines_to_cut(Call::Ask, due.map(Due::after_cut), to);
            if let Some(found) = cut.filter(|_| is_cut) {
                return Some(found);
            }
            let Some(reply) = ask.reply else {
                continue;
            };
            let due = due.map(|due| due.after(reply));
            if !is_cut && self.is_same(to, ask.after, due) {
                return Some((self.lines_to_reply(Call::Ask, reply), ask.after));
            }
        }
        None
    }

    /// The lines of the first power-on in this state that ends with the failure.
    fn lines_to_failure(&mut self, state: State, due: Option<Due>, failure: Failure) -> Vec<Line> {
        let mut boots = Runs::new(Call::Boot, state);
        while let Some(boot) = self.next_run(&mut boots).expect(NO_LOOK) {
            if let Some(lines) = self.lines_to_forbidden(Call::Boot, failure) {
                return lines;
            }
            let Some(reply) = boot.reply else {
                continue;
            };
            let mut lines = self.lines_to_reply(Call::Boot, reply);
            if failure == Failure::ForbiddenStep {
                let mut asks = Runs::new(Call::Ask, boot.after);
                while self.next_run(&mut asks).expect(NO_LOOK).is_some() {
                    if let Some(more) = self.lines_to_forbidden(Call::Ask, failure) {
                        lines.extend(more);
                        return lines;
                    }
                }
                continue;
            }
            let orders = due.expect("no image is lost before").right_orders(reply);
            match self.order(boot.after) {
                Some(order) if failure == Failure::WrongOrder && !orders.contains(&order) => {
                    return lines;
                }
                None if failure == Failure::ImageLost => {
                    let is_wrong = |index: &usize| {
                        let units = self.sectors.units(boot.after.sector(*index));
                        orders[0].is_wrong(self.places, *index, units)
                    };
                    let mut slots = 0..2 * self.places.case.image_sectors as usize;
                    let lost = slots.find(is_wrong).expect("an image is lost");
                    lines.push(Line::Lost(self.places.sectors[lost]));
                    return lines;
                }
                _ => {}
            }
        }
        unreachable!("the search has found the failure");
    }

    fn lines_to_reply(&self, call: Call, reply: Reply) -> Vec<Line> {
        let mut lines = lines_of(call, &self.device.events);
        lines.push(Line::Returns(call, reply));
        lines
    }

    /// The lines of the last run up to the first step that is not allowed.
    fn lines_to_forbidden(&self, call: Call, failure: Failure) -> Option<Vec<Line>> {
        if failure != Failure::ForbiddenStep {
            return None;
        }
        let events = &self.device.events;
        let is_forbidden = |event: &Event| matches!(event, Event::Step { allowed: false, .. });
        let at = events.iter().position(is_forbidden)?;
        let mut lines = lines_of(call, &events[..=at]);
        let Some(Line::GoesOn(_, step, op, _)) = lines.pop() else {
            unreachable!("the last event is a step that is not allowed");
        };
        lines.push(Line::Starts(call, step, op));
        Some(lines)
    }

    /// The lines of the last run up to a cut that leads to this stage, and the state after the cut. A cut
    /// between two steps comes first. If a step is cut and several can leave the same, it is the last
    /// one: a program step that was cut may well show what was being written, and an erase hardly.
    fn lines_to_cut(&self, call: Call, due: Option<Due>, to: Key) -> Option<(Vec<Line>, State)> {
        let leads_there = |way: &&Way| self.is_same(to, way.state, due);
        let ways = || self.ways.iter();
        let between_steps = ways()
            .filter(|way| way.moment != Moment::During)
            .find(leads_there);
        let way = between_steps.or_else(|| ways().rev().find(leads_there))?;
        let events = &self.device.events;
        let (step, op, cut) = self.cut(events, way);
        let before = way.event + usize::from(cut == Cut::After);
        let mut lines = lines_of(call, &events[..before]);
        lines.push(Line::IsCut(call, step, op, cut));
        Some((lines, way.state))
    }

    /// Whether this is the state of a stage. The images do not count any more once one is lost.
    fn is_same(&self, stage: Key, state: State, due: Option<Due>) -> bool {
        let mut sectors = self.places.sectors.iter().enumerate();
        let is_lost = stage.due.is_none();
        (is_lost || stage.due == due)
            && sectors.all(|(index, sector)| {
                assert_ne!(stage.state.sector(index), ANY_TORN, "{NO_LOOK}");
                stage.state.sector(index) == state.sector(index) || (is_lost && sector.is_data())
            })
    }
}

/// What a file says about the events of a run: reads of shaky units and steps not allowed.
fn lines_of(call: Call, events: &[Event]) -> Vec<Line> {
    let (mut reads, mut steps) = (0, 0);
    let mut lines = Vec::new();
    for event in events {
        match *event {
            Event::Read {
                sector,
                unit,
                shown,
                shaky,
            } => {
                reads += 1;
                if shaky {
                    lines.push(Line::Read {
                        number: reads,
                        call,
                        sector,
                        unit,
                        shows: shown,
                    });
                }
            }
            Event::Step { op, allowed, left } => {
                steps += 1;
                if !allowed {
                    lines.push(Line::GoesOn(call, steps, op, left));
                }
            }
        }
    }
    lines
}
