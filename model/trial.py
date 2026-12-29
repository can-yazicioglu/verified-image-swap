"""What must hold for a swap that has to be confirmed (section 4).

What is due is a set of situations here, because a cut leaves it open whether a
call has had its effect.
"""

from __future__ import annotations

from collections.abc import Iterator
from typing import NamedTuple

from .calls import Step
from .graph import (
    BOOTED,
    EXCHANGED,
    LOST,
    ORDER,
    POWER_ON,
    REFUSED,
    UNTRUE,
    Cell,
    Edge,
    Event,
    Failure,
    Node,
)
from .layouts import ALREADY_DUE, ASKED, CONFIRMED, NO_TRIAL, NOTHING_TO_DO, ON_TRIAL, WENT_BACK
from .sectors import State


class Situation(NamedTuple):
    """`old` is the order of the images before the trial. They have it unless the
    new image is on trial, and they have it again if it is not confirmed."""

    old: str
    phase: str  # "idle", "asked" or "on trial"

    def slots(self) -> str:
        """The order that the slots hold when a boot() has returned."""
        return EXCHANGED[self.old] if self.phase == "on trial" else self.old


Situations = frozenset[Situation]


def effect(call: str, now: Situation) -> tuple[str, Situation]:
    """The result of a call that is not cut, and the situation after it."""
    old, phase = now
    if call == "boot":
        if phase == "asked":
            return ON_TRIAL, Situation(old, "on trial")
        return WENT_BACK if phase == "on trial" else NOTHING_TO_DO, Situation(old, "idle")
    if call == "ask":
        return (ASKED, Situation(old, "asked")) if phase == "idle" else (ALREADY_DUE, now)
    if phase == "on trial":
        return CONFIRMED, Situation(EXCHANGED[old], "idle")
    return NO_TRIAL, now


def after_cut(call: str, before: Situations) -> Situations:
    """A call that was cut has had its effect or not."""
    return before | {effect(call, now)[1] for now in before}


def after_result(call: str, before: Situations, result: str) -> Situations:
    """The situations that fit the result of a call. There is none if it is wrong."""
    effects = [effect(call, now) for now in before]
    return frozenset(after for right, after in effects if right == result)


def right_orders(before: Situations, result: str) -> set[str]:
    """The orders that are right when boot() returns this. If the result is wrong,
    those that would be right with another one."""
    fitting = after_result("boot", before, result)
    return {now.slots() for now in fitting or (effect("boot", now)[1] for now in before)}


def seen(result: str, order: str) -> Situation:
    """The situation when boot() returns this and leaves the images in this order."""
    if result == ON_TRIAL:
        return Situation(EXCHANGED[order], "on trial")
    return Situation(order, "idle")


class Running(NamedTuple):
    """What a node holds while a call runs."""

    call: str
    before: Situations


class TrialCell(Cell):
    """The graph of a swap that has to be confirmed."""

    def start(self) -> Node:
        state, due, code = super().start()
        return state, frozenset({Situation(due.rest, "idle")}), code

    def begin(self, call: str, due: Situations) -> Running:
        return Running(call, due)

    def cut(self, due: Running) -> Situations:
        return after_cut(*due)

    def with_new_image(self, state: State, due: Situations) -> State:
        """On trial slot B holds the image to go back to, so no new one is written."""
        is_on_trial = any(now.phase == "on trial" for now in due)
        return state if is_on_trial else super().with_new_image(state, due)

    def returned(self, state: State, due: Running, last: Step) -> Iterator[Edge]:
        result, event = last.value, Event("returns", value=last.value)
        call, before = due
        fitting = after_result(call, before, result)
        if call != "boot":
            if not fitting:
                yield False, event, Failure(REFUSED, f"{call}() must not return {result} here.")
                fitting = after_cut(call, before)
            yield False, event, (state, fitting, POWER_ON)
            return
        order, right = self.order(state), right_orders(before, result)
        if order is None:
            text = f"boot() returns {result}, but the slots do not hold both complete images."
            yield False, event, Failure(LOST, text, self.wrong_sector(state, tuple(right)))
        elif order not in right:
            text = f"boot() returns {result} with the images in the order {order}, which is wrong."
            yield False, event, Failure(ORDER, text)
        elif not fitting:
            yield False, event, Failure(REFUSED, f"boot() must not return {result} here.")
        elif result == NOTHING_TO_DO and last.after_steps:
            text = "boot() returns NOTHING_TO_DO, but it has changed something."
            yield False, event, Failure(UNTRUE, text)
        yield False, event, (state, frozenset({seen(result, order or min(right))}), BOOTED)


def cell_of(swap: object) -> type[Cell]:
    """The graph for this program."""
    return TrialCell if getattr(swap, "confirm_after_load", None) else Cell
