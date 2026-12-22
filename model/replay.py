"""Repeats a written run on a plain flash and checks that it comes true.

The replay shares the program of section 3 and the table of contracts with the
search, but not the graph and not the list of what a cut can leave.
"""

from __future__ import annotations

import re
from collections.abc import Sequence
from typing import NamedTuple

from .flash import CONTRACTS, GARBAGE, ONES, SHAKY, Content, Contract, Unit, image_sector
from .graph import EXCHANGED, FORBIDDEN, LOST, ORDER
from .layouts import ASKED, LAYOUTS, NOTHING_TO_DO, SWAPPED, Swap


class Mismatch(Exception):
    """The run goes another way than the file says, or the file cannot be read."""


def expect(is_right: bool, what: str) -> None:
    if not is_right:
        raise Mismatch(what)


# Reading a file


class Line(NamedTuple):
    """A line for a call. `number` counts the steps, or the reads for "read"."""

    kind: str
    call: str
    what: str
    number: int = 0
    contents: Sequence[Content] = ()


NAME = r"\w+(?:\[\d+\])?"
CONTENT = r"(?:ONES|ZEROS|GARBAGE|\d+|[XY]\[\d+\]\[\d+\])"
CALL = r"(?P<call>boot|ask)"
STEP = rf"step (?P<number>\d+), (?P<what>erase {NAME}|program {NAME}\[\d+\] {CONTENT})"
LEAVES = rf"leaves (?P<contents>{CONTENT}(?: {CONTENT})*)"
PATTERNS = {
    "returns": rf"{CALL} returns (?P<what>\w+)",
    "before": rf"{CALL} is cut before {STEP}",
    "during": rf"{CALL} is cut during {STEP}, {LEAVES}",
    "after": rf"{CALL} is cut after {STEP}",
    "starts": rf"{CALL} starts {STEP}, not allowed",
    "goes on": rf"{CALL} goes on after {STEP}, not allowed, {LEAVES}",
    "read": rf"read (?P<number>\d+) of {CALL}, (?P<what>\S+), shows (?P<contents>{CONTENT})",
}


def read_line(text: str) -> Line:
    for kind, pattern in PATTERNS.items():
        match = re.fullmatch(pattern, text)
        if match:
            found = match.groupdict(default="")
            words = found.get("contents", "").split()
            contents = [int(word) if word.isdigit() else word for word in words]
            number = int(found.get("number", 0))
            return Line(kind, found["call"], found["what"], number, contents)
    raise Mismatch(f"this line is not in the format: {text}")


def read_run(lines: Sequence[str]) -> tuple[dict[str, str], list[list[Line]]]:
    """The header, with the sector after "lost", and the lines of each power-on."""
    header: dict[str, str] = {}
    blocks: list[list[Line]] = []
    for text in (line.strip() for line in lines):
        if not text or text.startswith("#"):
            continue
        if text == "power on":
            blocks.append([])
        elif not blocks or text.startswith("lost "):
            key, _, value = text.partition(" ")
            header[key] = value
        else:
            blocks[-1].append(read_line(text))
    keys = {"layout", "contract", "n", "U", "failure"}
    keys |= {"lost"} if header.get("failure") == LOST else set()
    expect(set(header) == keys, f"the file needs {', '.join(sorted(keys))} and nothing else")
    expect(header["layout"] in LAYOUTS, f"there is no layout {header['layout']}")
    expect(header["contract"] in CONTRACTS, f"there is no contract {header['contract']}")
    expect(header["n"].isdigit() and header["U"].isdigit(), "n and U must be numbers")
    return header, blocks


# Repeating the run


class PowerCut(Exception):
    """The power fails, as the file says."""


class RunEnds(Exception):
    """The run ends at a step that the contract does not allow."""


class ScriptedFlash:
    """A plain flash on which happens what the lines of a call say."""

    def __init__(self, swap: Swap, contract: Contract) -> None:
        self.contract = contract
        slots = [f"{slot}[{i}]" for slot in "AB" for i in range(swap.n)]
        names = [*slots, "T", *swap.marks()]
        self.sectors = {name: [Unit(GARBAGE, True)] * swap.units for name in names}
        self.told: list[str] = []
        self.begin([])

    def begin(self, lines: Sequence[Line]) -> None:
        """A new call. Its steps and its reads are counted from 1."""
        self.shown = {line.number: line for line in lines if line.kind == "read"}
        self.script = [line for line in lines if line.kind != "read"]
        self.steps = self.reads = 0

    def read(self, sector: str, unit: int) -> Content:
        self.reads += 1
        content = self.sectors[sector][unit].content
        if content != SHAKY:
            return content
        place = f"{sector}[{unit}]"
        line = self.shown.pop(self.reads, Line("", "", ""))
        expect(line.what == place, f"the file does not say what read {self.reads}, {place}, shows")
        self.told.append(f"    read {self.reads}, {place} is shaky and shows {line.contents[0]}")
        return line.contents[0]

    def erase(self, sector: str) -> None:
        units = range(len(self.sectors[sector]))
        self.do(f"erase {sector}", sector, units, Unit(ONES, False), is_allowed=True)

    def program(self, sector: str, unit: int, value: Content) -> None:
        is_allowed = self.contract.allows(self.sectors[sector][unit], value)
        what = f"program {sector}[{unit}] {value}"
        self.do(what, sector, [unit], Unit(value, True), is_allowed)

    def do(
        self, what: str, sector: str, units: Sequence[int], after: Unit, is_allowed: bool
    ) -> None:
        """Do a step, or let happen to it what the file says."""
        self.steps += 1
        self.told.append(f"    step {self.steps}, {what}{'' if is_allowed else ', not allowed'}")
        line = Line("done", "", what)
        if self.script and self.script[0].number == self.steps:
            line = self.script.pop(0)
        expect(line.what == what, f"step {self.steps} is {what}")
        if is_allowed:
            expect(line.kind not in ("starts", "goes on"), f"step {self.steps}, {what}, is allowed")
        else:  # it cannot be completed, but it can be cut
            expect(line.kind not in ("done", "after"), f"step {self.steps}, {what}, is not allowed")
        if line.kind == "starts":
            raise RunEnds
        left = [after] * len(units)
        if line.kind in ("during", "goes on"):
            expect(len(line.contents) == len(units), "each unit needs one content")
            is_shaky = self.contract.cut_units_are_shaky
            left = [Unit(SHAKY if is_shaky else content, True) for content in line.contents]
            self.told.append("      leaves " + " ".join(str(unit.content) for unit in left))
        if line.kind != "before":
            for unit, content in zip(units, left, strict=True):
                self.sectors[sector][unit] = content
        if line.kind in ("before", "during", "after"):
            self.told.append(f"    POWER CUT {line.kind} step {self.steps}")
            raise PowerCut


class Images:
    """The two images in the slots, and the orders that are right by T1 and T2."""

    def __init__(self, flash: ScriptedFlash, swap: Swap) -> None:
        self.flash = flash
        self.complete = {
            order: {
                f"{slot}[{i}]": list(image_sector(image, i, swap.units))
                for slot, image in zip("AB", order, strict=True)
                for i in range(swap.n)
            }
            for order in EXCHANGED
        }
        for name, sector in self.complete["XY"].items():
            flash.sectors[name] = list(sector)
        self.right = {"XY"}

    def order(self) -> str | None:
        """XY or YX, or None when one of the images is not complete."""
        for order, slots in self.complete.items():
            if all(self.flash.sectors[name] == sector for name, sector in slots.items()):
                return order
        return None

    def after_boot(self) -> str:
        """The failure when boot() has returned, or an empty text."""
        order = self.order()
        if order is None:
            return LOST
        if order not in self.right:
            return ORDER
        self.right = {order}  # a request that was cut is settled now
        return ""

    def is_wrong(self, name: str) -> bool:
        """Whether a slot sector is wrong in an order that would be right."""
        held = self.flash.sectors.get(name)
        return any(held != self.complete[order].get(name, held) for order in self.right)


def replay(lines: Sequence[str], told: list[str], swap: Swap | None = None) -> str:
    """Repeat a run, and tell every step in `told`. Gives a line that sums it up.

    Every cut, every result and every read of a shaky unit must be the one in the
    file, every forbidden step must be named there, and the failure at the end
    must come true. Otherwise there is a Mismatch. Without `swap` the layout is
    the one of section 3.
    """
    header, blocks = read_run(lines)
    try:
        swap = swap or LAYOUTS[header["layout"]](int(header["n"]), int(header["U"]))
    except ValueError as reason:
        raise Mismatch(str(reason)) from reason
    flash = ScriptedFlash(swap, CONTRACTS[header["contract"]])
    flash.told = told
    images = Images(flash, swap)
    told.append("format()")
    swap.format(flash)
    cuts, end = 0, ""
    for number, block in enumerate(blocks, start=1):
        expect(end in ("", "cut"), "the file goes on after the failure")
        told.append(f"power on, time {number}")
        calls = list(dict.fromkeys(line.call for line in block))
        expect(calls in (["boot"], ["boot", "ask"]), "every power-on needs boot(), then ask()")
        end = ""
        for call in calls:
            expect(not end, "the file goes on after a cut or after the failure")
            end = repeat_call(flash, images, swap, call, [x for x in block if x.call == call])
        cuts += end == "cut"
    expect(end == header["failure"], f"the run ends with '{end}', not with '{header['failure']}'")
    if end == LOST:
        lost = header["lost"]
        expect(images.is_wrong(lost), f"{lost} is not lost")
        held = " ".join(str(unit.content) for unit in flash.sectors[lost])
        told.append(f"  {lost} holds {held}")
    power_cuts = "1 power cut" if cuts == 1 else f"{cuts} power cuts"
    return f"{end} after {power_cuts} and {len(blocks)} power-ons"


def repeat_call(
    flash: ScriptedFlash, images: Images, swap: Swap, call: str, lines: Sequence[Line]
) -> str:
    """Run one call. Gives an empty text, "cut", or the failure at its end."""
    flash.begin(lines)
    flash.told.append(f"  {call}()")
    before, end = images.order(), ""
    if call == "ask":
        images.right = set(EXCHANGED)  # as long as the request can still be cut
    try:
        result = swap.boot(flash) if call == "boot" else swap.ask(flash)
        flash.told.append(f"  {call}() returns {result}")
        line = flash.script.pop(0) if flash.script else Line("", call, "")
        expect(line.kind == "returns" and line.what == result, f"{call}() returns {result}")
        if result == ASKED and before:
            images.right = {EXCHANGED[before]}
        elif result in (NOTHING_TO_DO, SWAPPED):
            end = images.after_boot()
    except PowerCut:
        end = "cut"
    except RunEnds:
        end = FORBIDDEN
    expect(not flash.script, "the file goes on, but the call has ended")
    expect(not flash.shown, "the file lists a read that is not of a shaky unit")
    return end
