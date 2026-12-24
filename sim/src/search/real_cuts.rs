//! Cuts that really happen.
//!
//! The search works out from a run without a cut what every cut leaves in the flash. This is right
//! only if the library stops as soon as the flash returns an error. So the run is made again, once
//! for each cut before, during and after each of its steps, and now the power really fails there.
//!
//! The library knows only what it has read. So a run is not cut again if the library has read the
//! same and has done the same before, from whatever state. What a cut leaves in the middle of a
//! step makes no difference to a library that has stopped, so one content is enough here.
use super::{Moment, Runs, Search, Way};
use crate::device::{Call, End};
use crate::flash::{Cut, Event, Op};
use crate::states::{Set, ANY_TORN};

/// All reads and steps of the runs that were cut.
pub(super) type CutRuns = Set<(Call, Vec<Event>)>;

impl Search<'_> {
    /// Cuts the last run at every step. The library has to stop at once, and the flash has to hold
    /// what the search has worked out.
    pub(super) fn cut_for_real(&mut self, runs: &Runs) {
        let run = (runs.call, self.device.events.clone());
        if self.cut_runs.contains(&run) {
            return;
        }
        let ways = std::mem::take(&mut self.ways);
        let is_same_cut =
            |one: &Way, other: &Way| (one.event, one.moment) == (other.event, other.moment);
        for same in ways.chunk_by(is_same_cut) {
            let (step, _, cut) = self.cut(&run.1, &same[0]);
            let mut script = runs.script.same_picks();
            match self.call(runs.call, runs.state, &mut script, Some((step, cut))) {
                End::PowerCut => assert!(
                    self.describes_device(same[0].state),
                    "the flash holds what the search has worked out"
                ),
                End::Fault(fault) => self.note_fault(fault, 1),
                End::Returned(_) | End::Forbidden => unreachable!("the run was cut"),
            }
        }
        self.ways = ways;
        self.device.events.clone_from(&run.1);
        self.cut_runs.insert(run);
    }

    /// The step that is hit, counted from 1, and the cut.
    pub(super) fn cut(&self, events: &[Event], way: &Way) -> (u32, Op, Cut) {
        let Event::Step { op, .. } = events[way.event] else {
            unreachable!("only a step is cut");
        };
        let is_step = |event: &&Event| matches!(event, Event::Step { .. });
        let step = events[..=way.event].iter().filter(is_step).count() as u32;
        let cut = match way.moment {
            Moment::Before => Cut::Before,
            Moment::After => Cut::After,
            Moment::During => {
                let index = self.places.index_of(op.sector());
                let units = match way.state.sector(index) {
                    ANY_TORN => self.sectors.units(self.sectors.torn_marks(index)[0]),
                    id => self.sectors.units(id),
                };
                let units = match op {
                    Op::Erase(_) => units,
                    Op::Program(_, unit, _) => &units[unit as usize..][..1],
                };
                Cut::During(units.iter().map(|unit| unit.content).collect())
            }
        };
        (step, op, cut)
    }
}
