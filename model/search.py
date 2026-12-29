"""The searches over the graph: verdict, count, fewest cuts and shortest run."""

from __future__ import annotations

import heapq
from collections.abc import Iterable
from itertools import count
from typing import Any, NamedTuple

from .calls import Calls
from .flash import CONTRACTS, SHAKY, Contract, filled
from .graph import CALLS, EVERY_KIND, FORBIDDEN, LOST, ORDER, POWER_ON, Cell, Event, Failure, Node
from .layouts import Swap
from .sectors import Group, State, put
from .trial import cell_of


class Case(NamedTuple):
    """The result for one layout, contract and size.

    The last three fields are the smallest numbers of cuts until each kind of
    failure. They are None when it cannot happen or when the case holds.
    """

    layout: str
    contract: str
    n: int
    U: int
    verdict: str
    power_on_states: int | None = None
    forbidden_step: int | None = None
    wrong_order: int | None = None
    image_lost: int | None = None


def examine(swap: Swap, contract: Contract) -> Case:
    """Search the whole graph, and measure how a broken case fails."""
    cell = cell_of(swap)(swap, contract)
    failure, _, nodes = explore(cell, EVERY_KIND)
    size = swap.name, contract.name, swap.n, swap.units
    if failure is None:
        return Case(*size, "holds", count_states(cell, nodes))
    numbers = [fewest_cuts(swap, contract, kind) for kind in (FORBIDDEN, ORDER, LOST)]
    return Case(*size, "broken", None, *numbers)


def fewest_cuts(swap: Swap, contract: Contract, kind: str) -> int | None:
    """The smallest number of cuts until this kind of failure, or None."""
    if kind == FORBIDDEN and not writes_twice(swap):
        return None
    cell = cell_of(swap)(swap, contract, kind != FORBIDDEN)
    failure, cuts, _ = explore(cell, frozenset({kind}))
    return cuts if failure else None


def explore(cell: Cell, fatal: frozenset[str]) -> tuple[Failure | None, int, set[Node]]:
    """Visit every node, those with fewer cuts first, until a fatal failure. Gives
    the failure or None, the number of cuts up to there, and the nodes.

    A node that a cut leads to waits until its level begins. The same node can
    still turn up without that cut, and then it belongs to the present level.
    """
    level = [cell.start()]
    seen = set(level)
    cuts = 0
    while level:
        after_cut: dict[Node, None] = {}  # a set that keeps its order
        for node in level:  # the list grows while it is being read
            for is_cut, _, target in cell.successors(node):
                if isinstance(target, Failure):
                    if target.kind in fatal:
                        return target, cuts, seen
                elif target in seen:
                    pass
                elif is_cut:
                    after_cut[target] = None
                else:
                    seen.add(target)
                    level.append(target)
        level = [node for node in after_cut if node not in seen]
        seen.update(level)
        cuts += 1
    return None, cuts, seen


def count_states(cell: Cell, nodes: Iterable[Node]) -> int:
    """The number of different power-on states.

    A state with a group stands for one state for each content of the group. A
    state that was also reached without the group must not be counted twice.
    """
    first_mark = cell.book.first_mark
    states = {state for state, _, code in nodes if code == POWER_ON}
    # A state that was split is left out, because the states it stands for are there.
    states = {state for state in states if isinstance(cell.book.calls(state[first_mark:]), Calls)}
    groups = {
        place: cell.table.number(Group(place)) for place in range(first_mark, len(cell.names))
    }
    grouped = [
        (state, place) for state in states for place in groups if state[place] == groups[place]
    ]
    refuse_overlap(grouped, list(groups))
    members = {place: set(cell.members(Group(place))) for place in {place for _, place in grouped}}
    alone = states.difference(state for state, _ in grouped)
    return sum(len(members[place]) for _, place in grouped) + sum(
        not any(
            state[place] in contents and put(state, place, groups[place]) in states
            for place, contents in members.items()
        )
        for state in alone
    )


def refuse_overlap(grouped: list[tuple[State, int]], places: list[int]) -> None:
    """Make sure that no state belongs to two groups, because the count relies on
    it. This could only be when two states agree everywhere but in the two places."""
    seen: dict[State, int] = {}
    for state, place in grouped:
        for other in places:
            if other != place:
                rest = put(put(state, place, -1), other, -1)
                if seen.setdefault(rest, place) != place:
                    raise RuntimeError("two groups overlap and cannot be counted")


def writes_twice(swap: Swap) -> bool:
    """Whether some call can program a unit that it has not erased before.

    The calls are recorded on marks that can read as anything, so no call is left
    out. When the answer is no, every program step goes to a unit that takes
    anything, and no contract is ever broken, after any number of cuts.
    """
    cell = Cell(swap, CONTRACTS["C3"])
    unknown = cell.table.number(filled(SHAKY, swap.units))
    calls = cell.book.calls((unknown,) * len(cell.cuts.marks))
    assert isinstance(calls, Calls), "there are no groups under C3"
    for course in calls.boot + calls.ask + calls.confirm:
        fresh: set[tuple[int, int]] = set()
        code = course.first
        while code >= 0:
            step, code = cell.book.code[code]
            if step.operation == "erase":
                fresh |= {(step.place, unit) for unit in range(swap.units)}
            elif step.operation == "program":
                if (step.place, step.unit) not in fresh:
                    return True
                fresh.remove((step.place, step.unit))
    return False


class Run(NamedTuple):
    """A run from the first power-on to a failure."""

    cell: Cell
    cuts: int
    events: list[Event]
    failure: Failure


def shortest_run(swap: Swap, contract: Contract, kind: str) -> Run | None:
    """The run to this kind of failure with the fewest cuts, then the fewest
    power-ons, then the fewest steps, or None when there is no such run.

    This is Dijkstra's search with these three numbers as the cost. Runs with
    equal costs wait in the order in which they were found, so the result is
    always the same.
    """
    most_cuts = fewest_cuts(swap, contract, kind)
    if most_cuts is None:
        return None
    # A written run needs real contents, so torn marks are not grouped here.
    cell = cell_of(swap)(swap, contract, carry_on=kind != FORBIDDEN, grouped=False)
    numbers = count()
    waiting: list[tuple[Any, ...]] = [((0, 0, 0), 0, next(numbers), cell.start(), None, None)]
    origin: dict[Node, tuple[Node | None, Event | None]] = {}
    while waiting:
        cost, turn, _, node, parent, event = heapq.heappop(waiting)
        if isinstance(node, Failure):
            events = [event]
            while parent is not None:
                parent, event = origin[parent]
                events.append(event)
            return Run(cell, cost[0], [event for event in reversed(events) if event], node)
        if node in origin:
            continue
        origin[node] = parent, event
        for is_cut, event, target in cell.successors(node):
            cuts, power_ons, steps = cost
            cuts += is_cut
            if event:
                power_ons += event.kind == "boot"
                steps += event.kind not in (*CALLS, "new image", "returns")
            is_wanted = not isinstance(target, Failure) or target.kind == kind
            if cuts <= most_cuts and is_wanted and target not in origin:
                new_cost, number = (cuts, power_ons, steps), next(numbers)
                # An edge that costs nothing keeps the turn and is followed at once.
                new_turn = turn if new_cost == cost else number
                heapq.heappush(waiting, (new_cost, new_turn, number, target, node, event))
    raise RuntimeError("the two searches disagree on the smallest number of cuts")
