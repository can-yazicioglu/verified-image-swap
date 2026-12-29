"""Repeats a written run on a plain flash and checks that it comes true.

The replay shares the program of section 3 and the table of contracts with the
search, but not the graph and not the list of what a cut can leave.
"""

from __future__ import annotations

import re
from collections.abc import Sequence
from typing import NamedTuple

from .flash import (
    CONTRACTS,
    ERASED,
    GARBAGE,
    SHAKY,
    ZEROS,
    Content,
    Contract,
    Unit,
    image_sector,
    is_part_of,
)
from .graph import EXCHANGED, FORBIDDEN, LOST, ORDER
from .layouts import ASKED, LAYOUTS, NOTHING_TO_DO, SWAPPED, Swap, Trial
from .trial import Situation, after_cut, after_result, right_orders, seen


class Mismatch(Exception):
    """The run goes another way than the file says, or the file cannot be read."""


def expect(is_right: bool, what: str) -> None:
    if not is_right:
        raise Mismatch(what)


# Reading a file


class Line(NamedTuple):
    """A line for a call. `number` counts the steps, or the reads for "read". A new
    image stands between the two calls, and its line is read as if it was one."""

    kind: str
    call: str
    what: str
    number: int = 0
    contents: Sequence[Content] = ()


NUMBER = r"(?:0|[1-9][0-9]*)"
NAME = rf"\w+(?:\[{NUMBER}\])?"
CONTENT = rf"(?:ONES|ZEROS|GARBAGE|{NUMBER}|[XY]\[{NUMBER}\]\[{NUMBER}\])"
CALL = r"(?P<call>boot|ask|confirm)"
STEP = rf"step (?P<number>{NUMBER}), (?P<what>erase {NAME}|program {NAME}\[{NUMBER}\] {CONTENT})"
LEAVES = rf"leaves (?P<contents>{CONTENT}(?: {CONTENT})*)"
PATTERNS = {
    "returns": rf"{CALL} returns (?P<what>\w+)",
    "before": rf"{CALL} is cut before {STEP}",
    "during": rf"{CALL} is cut during {STEP}, {LEAVES}",
    "after": rf"{CALL} is cut after {STEP}",
    "starts": rf"{CALL} starts {STEP}, not allowed",
    "goes on": rf"{CALL} goes on after {STEP}, not allowed, {LEAVES}",
    "read": rf"read (?P<number>{NUMBER}) of {CALL}, (?P<what>\S+), shows (?P<contents>{CONTENT})",
    "new image": r"(?P<call>new image) in (?P<what>B)",
}
# What can happen after a power-on, in this order.
WAYS = [["boot", *new, *call] for new in ([], ["new image"]) for call in ([], ["ask"], ["confirm"])]


def read_line(text: str) -> Line:
    for kind, pattern in PATTERNS.items():
        match = re.fullmatch(pattern, text)
        if match:
            found = match.groupdict(default="")
            words = found.get("contents", "").split()
            contents = [int(word) if re.fullmatch(NUMBER, word) else word for word in words]
            number = int(found.get("number", 0))
            return Line(kind, found["call"], found["what"], number, contents)
    raise Mismatch(f"this line is not in the format: {text}")


def read_run(lines: Sequence[str]) -> tuple[dict[str, str], list[list[Line]]]:
    """The header, with the sector after "lost", and the lines of each power-on."""
    header: dict[str, str] = {}
    blocks: list[list[Line]] = []
    for text in (line.strip(" \t\r") for line in lines):
        if not text or text.startswith("#"):
            continue
        expect("lost" not in header, "nothing can follow the line that begins with lost")
        if text == "power on":
            blocks.append([])
        elif not blocks or text.startswith("lost "):
            key, _, value = text.partition(" ")
            expect(key not in header, f"there are two lines that begin with {key}")
            header[key] = value
        else:
            blocks[-1].append(read_line(text))
    keys = {"layout", "contract", "n", "U", "failure"}
    keys |= {"lost"} if header.get("failure") == LOST else set()
    expect(set(header) == keys, f"the file needs {', '.join(sorted(keys))} and nothing else")
    expect(header["layout"] in LAYOUTS, f"there is no layout {header['layout']}")
    expect(header["contract"] in CONTRACTS, f"there is no contract {header['contract']}")
    expect(header["failure"] in (FORBIDDEN, ORDER, LOST), f"there is no failure {header['failure']}")
    are_numbers = all(re.fullmatch(NUMBER, header[key]) for key in ("n", "U"))
    expect(are_numbers, "n and U must be numbers")
    expect(int(header["n"]) <= 60 and int(header["U"]) <= 65536, "n or U is too large")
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
        self.largest_number, self.n, self.units = swap.steps, swap.n, swap.units
        slots = [f"{slot}[{i}]" for slot in "AB" for i in range(swap.n)]
        names = [*slots, "T", *swap.marks()]
        self.sectors = {name: [Unit(GARBAGE)] * swap.units for name in names}
        self.numbers = {
            (name, unit)
            for name, contents in swap.marks().items()
            for unit, listed in enumerate(contents)
            if any(isinstance(content, int) for content in listed)
        }
        self.told: list[str] = []
        self.begin([])

    def begin(self, lines: Sequence[Line]) -> None:
        """A new call. Its steps and its reads are counted from 1. The lines have to
        stand in the order in which they come true."""
        self.script = list(lines)
        self.steps = self.reads = 0

    def next_line(self, kinds: Sequence[str], number: int) -> Line | None:
        """Take out the next line if it is about this step or this read."""
        if self.script and self.script[0].kind in kinds and self.script[0].number == number:
            return self.script.pop(0)
        return None

    def check_names(self, sector: str, units: Sequence[int], contents: Sequence[Content]) -> None:
        """Zeros are written as 0 in a unit that holds a number, and as ZEROS elsewhere. A number
        is never larger than the number of steps. A unit of an image has its place in the image."""
        for unit, content in zip(units, contents, strict=True):
            other = ZEROS if (sector, unit) in self.numbers else 0
            if isinstance(content, int):
                exists = content <= self.largest_number
            else:
                place = [int(number) for number in re.findall(NUMBER, content)]
                exists = not place or (place[0] < self.n and place[1] < self.units)
            expect(content != other and exists, f"{sector}[{unit}] cannot hold {content}")

    def read(self, sector: str, unit: int) -> Content:
        self.reads += 1
        content = self.sectors[sector][unit].content
        if content != SHAKY:
            return content
        place = f"{sector}[{unit}]"
        line = self.next_line(["read"], self.reads) or Line("", "", "")
        expect(line.what == place, f"the file does not say what read {self.reads}, {place}, shows")
        self.check_names(sector, [unit], line.contents)
        self.told.append(f"    read {self.reads}, {place} is shaky and shows {line.contents[0]}")
        return line.contents[0]

    def erase(self, sector: str) -> None:
        units = range(len(self.sectors[sector]))
        self.do(f"erase {sector}", sector, units, ERASED, is_allowed=True)

    def program(self, sector: str, unit: int, value: Content) -> None:
        is_allowed = self.sectors[sector][unit].allows(value)
        what = f"program {sector}[{unit}] {value}"
        self.do(what, sector, [unit], Unit(value), is_allowed)

    def do(
        self, what: str, sector: str, units: Sequence[int], after: Unit, is_allowed: bool
    ) -> None:
        """Do a step, or let happen to it what the file says."""
        self.steps += 1
        self.told.append(f"    step {self.steps}, {what}{'' if is_allowed else ', not allowed'}")
        kinds = "before", "during", "after", "starts", "goes on"
        line = self.next_line(kinds, self.steps) or Line("done", "", what)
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
            self.check_names(sector, units, line.contents)
            by_program = is_allowed and after != ERASED
            left = [self.torn(content, by_program) for content in line.contents]
            self.told.append("      leaves " + " ".join(str(unit.content) for unit in left))
        if line.kind != "before":
            for unit, content in zip(units, left, strict=True):
                self.sectors[sector][unit] = content
        if line.kind in ("before", "during", "after"):
            self.told.append(f"    POWER CUT {line.kind} step {self.steps}")
            raise PowerCut

    def torn(self, content: Content, by_allowed_program: bool) -> Unit:
        """A unit that holds this instead of what the step was to leave. After a cut
        erase and after a step that was not allowed it takes nothing."""
        if self.contract.cut_units_are_shaky:
            return Unit(SHAKY)
        return Unit(content, self.contract.takes_after(by_allowed_program, content))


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
        self.rest = "XY"  # the order in which they were when boot() returned the last time
        self.right = {"XY"}

    def begin(self, call: str) -> None:
        if call == "ask":
            self.right = set(EXCHANGED)  # as long as the request can still be cut

    def after(self, call: str, result: str) -> str:
        """The failure when a call has returned, or an empty text."""
        if result == ASKED:
            self.right = {EXCHANGED[self.rest]}
        elif result in (NOTHING_TO_DO, SWAPPED):
            return self.after_boot(result)
        return ""

    def order(self) -> str | None:
        """XY or YX, or None when one of the images is not complete."""
        for order, slots in self.complete.items():
            if all(self.flash.sectors[name] == sector for name, sector in slots.items()):
                return order
        return None

    def after_boot(self, result: str) -> str:
        """The failure when boot() has returned this, or an empty text."""
        if result == SWAPPED and len(self.right) == 2:
            self.right = {EXCHANGED[self.rest]}  # so the request that was cut counts
        order = self.order()
        if order is None:
            return LOST
        if order not in self.right:
            return ORDER
        self.rest, self.right = order, {order}  # a request that was cut is settled now
        return ""

    def replace_b(self) -> None:
        """A new image is written to slot B and takes over the name of the old one. By
        name the slot holds the same as before. What T holds of the old one is garbage."""
        order, scratch = self.order(), self.flash.sectors["T"]
        if order is None:
            raise Mismatch("a new image is written only when both images are complete")
        for unit, held in enumerate(scratch):
            if is_part_of(held.content, order[1]):
                scratch[unit] = Unit(GARBAGE)

    def is_wrong(self, name: str) -> bool:
        """Whether a slot sector is wrong in an order that would be right."""
        held = self.flash.sectors.get(name)
        return any(held != self.complete[order].get(name, held) for order in self.right)


class TrialImages(Images):
    """The same for a swap that has to be confirmed."""

    def __init__(self, flash: ScriptedFlash, swap: Swap) -> None:
        super().__init__(flash, swap)
        self.situations = self.started = frozenset({Situation("XY", "idle")})

    def begin(self, call: str) -> None:
        self.started = self.situations
        self.situations = after_cut(call, self.started)  # as long as it can still be cut

    def after(self, call: str, result: str) -> str:
        fitting = after_result(call, self.started, result)
        if call != "boot":
            self.situations = fitting or self.situations
            return ""
        self.right = right_orders(self.started, result)
        failure = self.after_boot(result)
        order = self.order()
        if order:
            self.situations = frozenset({seen(result, order)})
        return failure

    def replace_b(self) -> None:
        """On trial slot B holds the image to go back to, so no new one is written."""
        is_on_trial = any(now.phase == "on trial" for now in self.situations)
        expect(not is_on_trial, "a new image would replace the one to go back to")
        super().replace_b()


def replay(lines: Sequence[str], told: list[str], swap: Swap | None = None) -> str:
    """Repeat a run, and tell every step in `told`. Gives a line that sums it up.

    Every cut, every result and every read of a shaky unit must be the one in the
    file, every forbidden step must be named there, a new image must be possible
    where it stands, and the failure at the end must come true. Otherwise there is
    a Mismatch. Without `swap` the layout is the one of section 3.
    """
    header, blocks = read_run(lines)
    carries_on = any(line.kind == "goes on" for block in blocks for line in block)
    ends_there = header["failure"] == FORBIDDEN and carries_on
    expect(not ends_there, "a file ends with its failure, here a step that is not allowed")
    try:
        swap = swap or LAYOUTS[header["layout"]](int(header["n"]), int(header["U"]))
    except ValueError as reason:
        raise Mismatch(str(reason)) from reason
    flash = ScriptedFlash(swap, CONTRACTS[header["contract"]])
    flash.told = told
    images = (TrialImages if isinstance(swap, Trial) else Images)(flash, swap)
    told.append("format()")
    swap.format(flash)
    cuts, end = 0, ""
    for number, block in enumerate(blocks, start=1):
        expect(end in ("", "cut"), "the file goes on after the failure")
        told.append(f"power on, time {number}")
        calls = list(dict.fromkeys(line.call for line in block))
        expect(calls in WAYS, "a power-on has boot(), maybe a new image and at most one other call")
        expect("confirm" not in calls or isinstance(swap, Trial), "there is nothing to confirm")
        in_turn = sorted(block, key=lambda line: calls.index(line.call))
        expect(block == in_turn, "the lines of a call have to stand together")
        end = ""
        for call in calls:
            expect(not end, "the file goes on after a cut or after the failure")
            its_lines = [line for line in block if line.call == call]
            if call == "new image":
                expect(len(its_lines) == 1, "there can be only one new image after each boot()")
                told.append("  new image in B")
                images.replace_b()
            else:
                end = repeat_call(flash, images, swap, call, its_lines)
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
    images.begin(call)
    end = ""
    try:
        result = getattr(swap, call)(flash)
        flash.told.append(f"  {call}() returns {result}")
        line = flash.script.pop(0) if flash.script else Line("", call, "")
        expect(line.kind == "returns" and line.what == result, f"{call}() returns {result}")
        end = images.after(call, result)
    except PowerCut:
        end = "cut"
    except RunEnds:
        end = FORBIDDEN
    expect(not flash.script, "the file has a line more, and it does not come true")
    return end
