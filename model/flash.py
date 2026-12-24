"""The flash of section 1, and what a power cut leaves in it (section 5)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from itertools import product
from typing import NamedTuple, Protocol

# A content is one of the words below, a number, or a piece of an image.
# "X[0][1]" is unit 1 of sector 0 of image X.
Content = str | int

ONES = "ONES"
ZEROS = "ZEROS"
GARBAGE = "GARBAGE"
SHAKY = "SHAKY"  # only under C3: the unit was cut and has no fixed content


class Flash(Protocol):
    """All that the program can do with the flash."""

    def read(self, sector: str, unit: int) -> Content: ...

    def erase(self, sector: str) -> None: ...

    def program(self, sector: str, unit: int, value: Content) -> None: ...


class Unit(NamedTuple):
    """One write unit. The program can read the content but not the flag."""

    content: Content
    started: bool


Sector = tuple[Unit, ...]
# The mark sectors of a layout, with the contents that section 5 lists for each unit.
Marks = Mapping[str, Sequence[Sequence[Content]]]


def filled(content: Content, units: int, started: bool = True) -> Sector:
    """A sector with the same content in every unit."""
    return (Unit(content, started),) * units


def image_sector(image: str, i: int, units: int) -> Sector:
    """Sector i of a complete image. Every unit has its own content."""
    return tuple(Unit(f"{image}[{i}][{u}]", True) for u in range(units))


def is_part_of(content: Content, image: str) -> bool:
    """Whether the content is a unit of this image."""
    return str(content).startswith(f"{image}[")


def write_unit(sector: Sector, unit: int, content: Content) -> Sector:
    """The sector after one unit got a content. The unit counts as started."""
    return sector[:unit] + (Unit(content, True),) + sector[unit + 1 :]


class Contract(NamedTuple):
    """What the flash promises: one line of the table of contracts."""

    name: str
    zeros_over_ones: bool  # ZEROS may go over a unit that was cut and still reads ONES
    cut_units_are_shaky: bool

    def allows(self, unit: Unit, value: Content) -> bool:
        """Whether a program step with this value may be started on the unit.

        No layout programs ONES into a mark, see `Recorder.program`. So a mark that was
        started and reads ONES is one that a cut has hit.
        """
        if not unit.started:
            return True
        return self.zeros_over_ones and unit.content == ONES and value == ZEROS


CONTRACTS = {
    "C1": Contract("C1", zeros_over_ones=True, cut_units_are_shaky=False),
    "C2": Contract("C2", zeros_over_ones=False, cut_units_are_shaky=False),
    "C3": Contract("C3", zeros_over_ones=False, cut_units_are_shaky=True),
}


class PowerCuts:
    """What a power cut can leave in a sector, and what a shaky unit can read as."""

    def __init__(self, contract: Contract, marks: Marks) -> None:
        self.is_shaky = contract.cut_units_are_shaky
        self.marks = marks

    def during_erase(self, name: str, old: Sector) -> list[Sector]:
        """Every content that a cut during erase(name) can leave."""
        if self.is_shaky:
            return [filled(SHAKY, len(old))]
        if name in self.marks:
            return [tuple(Unit(c, True) for c in torn) for torn in product(*self.marks[name])]
        kept = tuple(Unit(unit.content, True) for unit in old)
        return without_repeats([filled(ONES, len(old)), filled(GARBAGE, len(old)), kept])

    def during_program(self, name: str, old: Sector, unit: int, value: Content) -> list[Sector]:
        """Every content that a cut during program(name, unit, value) can leave."""
        if self.is_shaky:
            return [write_unit(old, unit, SHAKY)]
        contents = [*self.listed(name, unit), value]
        return without_repeats([write_unit(old, unit, content) for content in contents])

    def listed(self, name: str, unit: int) -> Sequence[Content]:
        """The contents of a torn unit, without the one that was being written.

        A shaky unit can read as each of them, and as another one at every read.
        Data never decides what the program does next. So for a data unit ONES
        and GARBAGE stand for all wrong contents, and a right one does no harm.
        """
        return self.marks[name][unit] if name in self.marks else (ONES, GARBAGE)


def without_repeats(sectors: list[Sector]) -> list[Sector]:
    """The sectors in their order, each one once."""
    return list(dict.fromkeys(sectors))
