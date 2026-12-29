"""The graph of all runs of one layout, under one contract, at one size.

A node is the flash, the order of the images that is due, and a place in the
program. An edge is one step, one power cut, one return or one new image. The
rules of section 4 are checked on the way.
"""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any, NamedTuple

from .calls import CallBook, Copied, Step
from .flash import (
    ERASED,
    GARBAGE,
    SHAKY,
    Content,
    Contract,
    PowerCuts,
    Unit,
    filled,
    image_sector,
    is_part_of,
    write_unit,
)
from .layouts import ALREADY_DUE, ASKED, NOTHING_TO_DO, SWAPPED, Swap
from .sectors import Group, SectorTable, State, put

# The kinds of failure. A refused request breaks T4, because boot() has returned. An
# untrue answer breaks T1 or T4: boot() says something else than what it has done.
FORBIDDEN = "forbidden-step"
ORDER = "wrong-order"
LOST = "image-lost"
REFUSED = "request-refused"
UNTRUE = "untrue-answer"
EVERY_KIND = frozenset({FORBIDDEN, ORDER, LOST, REFUSED, UNTRUE})

EXCHANGED = {"XY": "YX", "YX": "XY"}


class Due(NamedTuple):
    """The order in which the images were when boot() returned the last time, and
    what has become of the request since then: None, "complete" or "cut"."""

    rest: str
    request: str | None = None

    def right_orders(self, result: str) -> tuple[str, ...]:
        """The orders that are right when boot() returns. After a request that was
        cut these are both, unless boot() says that it has exchanged the images."""
        exchanged = EXCHANGED[self.rest]
        if self.request is None:
            return (self.rest,)
        if self.request == "complete" or result == SWAPPED:
            return (exchanged,)
        return self.rest, exchanged


CALLS = ("boot", "ask", "confirm")

# Places in the program. All other places are entries of the call book.
POWER_ON = -1
BOOTED = -2  # boot() has returned. A new image can follow, and then ask() or confirm()

# The flash, what is due (for a trial this is what trial.py says), and the place.
Node = tuple[State, Any, int]
# Whether a program step is allowed, and the numbers of the contents that it can
# leave when it is completed and when it is cut.
Outcome = tuple[bool, list[int], list[int]]


class Failure(NamedTuple):
    """The end of a run in which something went wrong."""

    kind: str
    text: str
    wrong_sector: str = ""  # when an image was lost


class Event(NamedTuple):
    """What happens on an edge. Written runs are made from it.

    `kind` is one of CALLS when a call begins, "new image" when one is written to
    slot B, "done" for an allowed step that was completed, or one of the words for a
    line in section 7: "returns", "during", "after", "starts" and "goes on".
    """

    kind: str
    step: Step = Step("")
    value: Any = None  # programmed or returned, or the course of the call
    left: int = 0  # the content of the sector after a cut or a forbidden step
    from_shaky: bool = False  # a copy step read this value from a shaky unit


# Whether the power is cut, what happens, and where it leads.
Edge = tuple[bool, "Event | None", "Node | Failure"]


class Cell:
    """The graph. With `carry_on` a step that the contract forbids is carried out
    and leaves any content. Without it the run ends there. With `grouped` torn
    mark sectors are kept as groups."""

    def __init__(
        self, swap: Swap, contract: Contract, carry_on: bool = False, grouped: bool = True
    ) -> None:
        self.swap = swap
        self.contract = contract
        self.carry_on = carry_on
        self.grouped = grouped and not contract.cut_units_are_shaky
        self.cuts = PowerCuts(contract, swap.marks())
        self.slots = [f"{slot}[{i}]" for slot in "AB" for i in range(swap.n)]
        self.names = [*self.slots, "T", *swap.marks()]
        places = {name: place for place, name in enumerate(self.names)}
        self.scratch = places["T"]
        self.table = SectorTable()
        self.book = CallBook(swap, places, self.table, self.cuts)
        self.clean = self.table.number((ERASED,) * swap.units)
        self.complete = {
            order: tuple(
                self.table.number(image_sector(image, i, swap.units))
                for image in order
                for i in range(swap.n)
            )
            for order in EXCHANGED
        }
        self.orders = {slots: order for order, slots in self.complete.items()}
        # Every result of a step or of a new image is worked out once and then looked up.
        self.erased: dict[tuple[int, int], list[int]] = {}
        self.programmed: dict[tuple[int, int, int, Content], Outcome] = {}
        self.outdated: dict[tuple[int, str], int] = {}

    def start(self) -> Node:
        """The first power-on: garbage everywhere but in the slots, then format()."""
        garbage = self.table.number(filled(GARBAGE, self.swap.units))
        state = (*self.complete["XY"], *[garbage] * (len(self.names) - len(self.slots)))
        for step in self.book.steps_of_format():
            if step.operation == "erase":
                state = put(state, step.place, self.clean)
            else:
                allowed, (after,), _ = self.program(step, state[step.place], step.value)
                assert allowed, "format() must not start a forbidden step"
                state = put(state, step.place, after)
        return state, Due("XY"), POWER_ON

    def successors(self, node: Node) -> Iterator[Edge]:
        """Everything that can happen next. Every cut leads to a new power-on."""
        state, due, code = node
        if code >= 0:
            yield from self.next_step(state, due, code)
            return
        calls = self.book.calls(state[self.book.first_mark :])
        if isinstance(calls, Group):
            for member in self.members(calls):
                yield False, None, (put(state, calls.place, member), due, code)
            return
        if code == BOOTED:
            yield False, None, (state, due, POWER_ON)
        for call in CALLS[:1] if code == POWER_ON else CALLS[1:]:
            for course in getattr(calls, call):
                yield False, Event(call, value=course), (state, self.begin(call, due), course.first)
        if code == BOOTED:
            # When T holds nothing of the old image, a new one makes no difference and is left out.
            # This also rules out a second one. The edge comes last, so that a shortest run has
            # no new image without need.
            renewed = self.with_new_image(state, due)
            if renewed != state:
                yield False, Event("new image"), (renewed, due, BOOTED)

    def begin(self, call: str, due: Any) -> Any:
        """What a node holds while this call runs. A request counts as cut until it
        is complete."""
        return due._replace(request="cut") if call == "ask" else due

    def cut(self, due: Any) -> Any:
        """What is due after a cut in the call that is running."""
        return due

    def with_new_image(self, state: State, due: Any) -> State:
        """The state after a new image was written to slot B. It takes over the name of
        the old one, so only what T still holds of the old one changes. Unless both
        images are complete, no new one is written, and the state stays as it is."""
        order = self.order(state)
        if order is None:
            return state
        key = state[self.scratch], order[1]
        if key not in self.outdated:
            number, replaced = key
            sector = tuple(
                Unit(GARBAGE) if is_part_of(unit.content, replaced) else unit
                for unit in self.table.sector(number)
            )
            self.outdated[key] = self.table.number(sector)
        return put(state, self.scratch, self.outdated[key])

    def members(self, group: Group) -> list[int]:
        """The numbers of all sector contents in a group."""
        torn = self.cuts.during_erase(self.names[group.place], ())
        return [self.table.number(sector) for sector in torn]

    def next_step(self, state: State, due: Due, code: int) -> Iterator[Edge]:
        """Do the next recorded step, or cut it.

        A cut before a step leaves the flash as a cut after the step before it, or
        as it was when the call began. So only cuts during and after a step are
        followed.
        """
        step, following = self.book.code[code]
        place, old = step.place, state[step.place]
        if step.operation == "return":
            yield from self.returned(state, due, step)
            return
        later = self.cut(due)
        if step.operation == "erase":
            after = put(state, place, self.clean)
            yield True, Event("after", step), (after, later, POWER_ON)
            for torn in self.erase(place, old):
                cut = Event("during", step, left=torn)
                yield True, cut, (put(state, place, torn), later, POWER_ON)
            yield False, Event("done", step), (after, due, following)
        else:
            for value, from_shaky in self.values(step, state):
                allowed, done, cut_short = self.program(step, old, value)
                if not allowed and not self.carry_on:
                    where = f"{self.names[place]}[{step.unit}]"
                    text = f"{where} is programmed again, although it takes nothing"
                    text += " before the next erase."
                    event = Event("starts", step, value, from_shaky=from_shaky)
                    yield False, event, Failure(FORBIDDEN, text)
                    continue
                for left in done:
                    after = put(state, place, left)
                    if allowed:  # otherwise this is the same as a cut during the step
                        event = Event("after", step, value, left, from_shaky)
                        yield True, event, (after, later, POWER_ON)
                    event = Event("done" if allowed else "goes on", step, value, left, from_shaky)
                    yield False, event, (after, due, following)
                for left in cut_short:
                    event = Event("during", step, value, left, from_shaky)
                    yield True, event, (put(state, place, left), later, POWER_ON)

    def erase(self, place: int, old: int) -> list[int]:
        """The contents that a cut erase can leave. Torn marks stay one group."""
        key = place, old
        if key not in self.erased:
            if self.grouped and place >= self.book.first_mark:
                self.erased[key] = [self.table.number(Group(place))]
            else:
                torn = self.cuts.during_erase(self.names[place], self.table.sector(old))
                self.erased[key] = [self.table.number(sector) for sector in torn]
        return self.erased[key]

    def program(self, step: Step, old: int, value: Content) -> Outcome:
        """The outcome of a program step. A forbidden step that is carried out
        leaves the same as when it is cut."""
        key = step.place, old, step.unit, value
        if key not in self.programmed:
            sector, name = self.table.sector(old), self.names[step.place]
            allowed = sector[step.unit].allows(value)
            torn = self.cuts.during_program(name, sector, step.unit, value)
            cut_short = [self.table.number(left) for left in torn]
            done = [self.table.number(write_unit(sector, step.unit, value))]
            self.programmed[key] = allowed, done if allowed else cut_short, cut_short
        return self.programmed[key]

    def values(self, step: Step, state: State) -> list[tuple[Content, bool]]:
        """The value to be programmed, and whether it comes from a shaky unit. A
        copy step reads it from its source, and a shaky source can give any value."""
        if not isinstance(step.value, Copied):
            return [(step.value, False)]
        place, unit = step.value
        content = self.table.sector(state[place])[unit].content
        if content != SHAKY:
            return [(content, False)]
        return [(value, True) for value in self.cuts.listed(self.names[place], unit)]

    def order(self, state: State) -> str | None:
        """XY or YX, or None when the slots do not hold both complete images."""
        return self.orders.get(state[: len(self.slots)])

    def returned(self, state: State, due: Any, last: Step) -> Iterator[Edge]:
        """boot() or ask() has returned. Check the result and go on."""
        result, event = last.value, Event("returns", value=last.value)
        if result == ALREADY_DUE:
            text = "boot() has returned, but the next request is refused."
            yield False, event, Failure(REFUSED, text)
            # The application cannot know now what to expect, as after a cut.
            yield False, event, (state, due, POWER_ON)
            return
        if result == ASKED:
            yield False, event, (state, due._replace(request="complete"), POWER_ON)
            return
        order = self.order(state)
        if order is None:
            text = f"boot() returns {result}, but the slots do not hold both complete images."
            wrong = self.wrong_sector(state, due.right_orders(result))
            yield False, event, Failure(LOST, text, wrong)
            order = due.rest
        elif order not in due.right_orders(result):
            text = f"boot() returns {result} with the images in the order {order}, but "
            text += f"{EXCHANGED[order]} is due."
            yield False, event, Failure(ORDER, text)
        elif result == NOTHING_TO_DO and last.after_steps:
            text = "boot() returns NOTHING_TO_DO, but it has changed something."
            yield False, event, Failure(UNTRUE, text)
        elif result == SWAPPED and due.request is None:
            text = "boot() returns SWAPPED, but nobody has asked for it."
            yield False, event, Failure(UNTRUE, text)
        yield False, event, (state, Due(order), BOOTED)

    def wrong_sector(self, state: State, right: tuple[str, ...]) -> str:
        """A slot sector that is wrong, if possible one that is wrong in all right orders."""

        def times_right(place: int) -> int:
            return sum(state[place] == self.complete[order][place] for order in right)

        return self.slots[min(range(len(self.slots)), key=times_right)]
