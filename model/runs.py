"""Written runs in the text format of section 7."""

from __future__ import annotations

from collections.abc import Sequence

from .calls import Copied
from .flash import GARBAGE, SHAKY
from .graph import CALLS, LOST, Cell, Event
from .search import Run

# The words of section 7 for the events that get a line.
LINES = {
    "returns": "returns {what}",
    "after": "is cut after {what}",
    "during": "is cut during {what}, leaves {left}",
    "starts": "starts {what}, not allowed",
    "goes on": "goes on after {what}, not allowed, leaves {left}",
}


def write_run(run: Run) -> list[str]:
    """The lines of a written run."""
    swap = run.cell.swap
    begins = [i for i, event in enumerate(run.events) if event.kind in (*CALLS, "new image")]
    power_ons = sum(run.events[i].kind == "boot" for i in begins)
    lines = [
        f"# {run.failure.text}",
        f"# Shortest run: {cuts_in_words(run.cuts)}, the power comes on {power_ons} times.",
        f"layout {swap.name}",
        f"contract {run.cell.contract.name}",
        f"n {swap.n}",
        f"U {swap.units}",
        f"failure {run.failure.kind}",
        "",
    ]
    for begin, end in zip(begins, [*begins[1:], len(run.events)], strict=True):
        if run.events[begin].kind == "new image":
            lines.append("  new image in B")
            continue
        if run.events[begin].kind == "boot":
            lines.append("power on")
        lines += write_call(run.cell, run.events[begin:end])
    if run.failure.kind == LOST:
        lines.append(f"  lost {run.failure.wrong_sector}")
    return lines


def write_call(cell: Cell, events: Sequence[Event]) -> list[str]:
    """The lines of one call, in the order in which they come true. Marks are read
    before the first step, and a copy step reads its source first."""
    call, reads = events[0].kind, events[0].value.reads
    told = [
        f"  read {number} of {call}, {unit}, shows {value}" for number, unit, value in reads.shaky
    ]
    number, steps = reads.number, 0
    for event in events[1:]:
        what = event.value
        if event.kind != "returns":
            steps += 1
            what = f"step {steps}, {operation(cell, event)}"
        source = event.step.value
        if isinstance(source, Copied):
            number += 1
            if event.from_shaky:
                place = f"{cell.names[source.place]}[{source.unit}]"
                told.append(f"  read {number} of {call}, {place}, shows {event.value}")
        if event.kind in LINES:
            line = LINES[event.kind].format(what=what, left=contents_left(cell, event))
            told.append(f"  {call} {line}")
    return told


def operation(cell: Cell, event: Event) -> str:
    name, unit = cell.names[event.step.place], event.step.unit
    if event.step.operation == "erase":
        return f"erase {name}"
    return f"program {name}[{unit}] {event.value}"


def contents_left(cell: Cell, event: Event) -> str:
    """The contents of the units concerned. A shaky unit has none of its own, so
    GARBAGE stands for it, and every read of it has a line."""
    if event.kind not in ("during", "goes on"):
        return ""
    units = cell.table.sector(event.left)
    if event.step.operation == "program":
        units = (units[event.step.unit],)
    return " ".join(GARBAGE if u.content == SHAKY else str(u.content) for u in units)


def cuts_in_words(cuts: int | None) -> str:
    if cuts is None:
        return "never"
    return "1 cut" if cuts == 1 else f"{cuts} cuts"
