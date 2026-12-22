//! Counts the different power-on states at the end of a search.
use super::{Key, Search};
use crate::due::{Due, Order, Request};
use crate::states::{State, ANY_TORN};

impl Search<'_> {
    pub(super) fn count(&mut self) {
        let (mut states, mut cuts_tried) = (0, 0);
        for node in &self.nodes {
            // The same flash with something else due is the same state.
            if self.first_due(node.key.state) == Some(node.key.due) {
                let members = self.members(node.key.state);
                states += members;
                cuts_tried += members * node.ways;
            }
        }
        self.findings.states = states;
        self.findings.cuts_tried = cuts_tried;
    }

    /// Something that is due in this state, if the search has been there. Always the same one.
    fn first_due(&self, state: State) -> Option<Option<Due>> {
        let requests = [Request::None, Request::Completed, Request::Cut];
        let dues = [Order::XY, Order::YX].into_iter().flat_map(|order| {
            requests
                .into_iter()
                .map(move |request| Some(Due { order, request }))
        });
        dues.chain([None]).find(|&due| {
            let node = self.seen.get(&Key { state, due });
            node.is_some_and(|&node| {
                let node = &self.nodes[node as usize];
                node.done && !node.split
            })
        })
    }

    /// How many states this one stands for.
    ///
    /// A state with an open sector stands for one state for each content of it. Some of these can
    /// occur elsewhere as well, on their own or in another group. A state counts in the group with
    /// the first open sector, and on its own only if there is no such group.
    fn members(&self, state: State) -> u64 {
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
            groups.any(|group| self.first_due(group).is_some())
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
