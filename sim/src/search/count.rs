//! Counts the different power-on states at the end of a search.
use super::Search;
use crate::states::{Map, State, ANY_TORN};

impl Search<'_> {
    pub(super) fn count(&mut self) {
        // The same flash with something else due is the same state, and it can be cut in as many ways.
        let mut ways = Map::default();
        for node in self.nodes.iter().filter(|node| node.done && !node.split) {
            ways.insert(node.key.state, node.ways);
        }
        let (mut states, mut cuts) = (0, 0);
        for (&state, ways_to_cut) in &ways {
            let members = self.members(state, &ways);
            states += members;
            cuts += members * ways_to_cut;
        }
        self.findings.states = states;
        self.findings.cuts = cuts;
    }

    /// How many states this one stands for, among all these.
    ///
    /// A state with an open sector stands for one state for each content of it. Some of these can
    /// occur elsewhere as well, on their own or in another group. A state counts in the group with
    /// the first open sector, and on its own only if there is no such group.
    fn members(&self, state: State, all: &Map<State, u64>) -> u64 {
        let open = state.any_torn();
        let end = open.unwrap_or(self.places.sectors.len());
        let looks_torn = |&index: &usize| {
            self.sectors
                .torn_marks(index)
                .contains(&state.sector(index))
        };
        let others: Vec<usize> = (0..end).filter(looks_torn).collect();
        let is_elsewhere = |state: State| {
            let mut groups = others.iter().map(|&index| state.with(index, ANY_TORN));
            groups.any(|group| all.contains_key(&group))
        };
        match open {
            None => (!is_elsewhere(state)).into(),
            Some(open) => {
                let members = self.sectors.torn_marks(open).iter();
                members
                    .filter(|&&id| !is_elsewhere(state.with(open, id)))
                    .count() as u64
            }
        }
    }
}
