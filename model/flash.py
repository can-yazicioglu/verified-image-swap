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

# What a unit takes before the next erase. The third possibility is ZEROS.
ANYTHING = "ANYTHING"
NOTHING = "NOTHING"


class Flash(Protocol):
    """All that the program can do with the flash."""

    def read(self, sector: str, unit: int) -> Content: ...

    def erase(self, sector: str) -> None: ...

    def program(self, sector: str, unit: int, value: Content) -> None: ...


class Unit(NamedTuple):
    """One write unit. The program can read the content, but not what the unit still takes."""

    content: Content
    takes: str = NOTHING

    def allows(self, value: Content) -> bool:
        """Whether a program step with this value may be started on the unit."""
        return self.takes in (ANYTHING, value)


ERASED = Unit(ONES, ANYTHING)


Sector = tuple[Unit, ...]
# The mark sectors of a layout, with the contents that section 5 lists for each unit.
Marks = Mapping[str, Sequence[Sequence[Content]]]


def filled(content: Content, units: int) -> Sector:
    """A sector with the same content in every unit. None of them takes anything more."""
    return (Unit(content),) * units


def image_sector(image: str, i: int, units: int) -> Sector:
    """Sector i of a complete image. Every unit has its own content."""
    return tuple(Unit(f"{image}[{i}][{u}]") for u in range(units))


def is_part_of(content: Content, image: str) -> bool:
    """Whether the content is a unit of this image."""
    return str(content).startswith(f"{image}[")


def write_unit(sector: Sector, unit: int, content: Content, takes: str = NOTHING) -> Sector:
    """The sector after one unit got a content."""
    return sector[:unit] + (Unit(content, takes),) + sector[unit + 1 :]


class Contract(NamedTuple):
    """What the flash promises: one line of the table of contracts."""

    name: str
    zeros_again: bool  # after a cut program step ZEROS may go over a unit that reads ONES
    cut_units_are_shaky: bool

    def takes_after(self, allowed: bool, content: Content) -> str:
        """What a unit takes after a program step that was cut, if it holds this now.
        A step that was not allowed never leaves a unit that takes anything."""
        return ZEROS if self.zeros_again and allowed and content == ONES else NOTHING


CONTRACTS = {
    "C1": Contract("C1", zeros_again=True, cut_units_are_shaky=False),
    "C2": Contract("C2", zeros_again=False, cut_units_are_shaky=False),
    "C3": Contract("C3", zeros_again=False, cut_units_are_shaky=True),
}


class PowerCuts:
    """What a power cut can leave in a sector, and what a shaky unit can read as."""

    def __init__(self, contract: Contract, marks: Marks) -> None:
        self.contract = contract
        self.is_shaky = contract.cut_units_are_shaky
        self.marks = marks

    def during_erase(self, name: str, old: Sector) -> list[Sector]:
        """Every content that a cut during erase(name) can leave."""
        if self.is_shaky:
            return [filled(SHAKY, len(old))]
        if name in self.marks:
            return [tuple(map(Unit, torn)) for torn in product(*self.marks[name])]
        kept = tuple(Unit(unit.content) for unit in old)
        return without_repeats([filled(ONES, len(old)), filled(GARBAGE, len(old)), kept])

    def during_program(self, name: str, old: Sector, unit: int, value: Content) -> list[Sector]:
        """Every content that a cut during program(name, unit, value) can leave. A step
        that is not allowed leaves one of these also when it is not cut."""
        if self.is_shaky:
            return [write_unit(old, unit, SHAKY)]
        allowed = old[unit].allows(value)
        contents = [*self.listed(name, unit), value]
        takes = [self.contract.takes_after(allowed, content) for content in contents]
        torn = zip(contents, takes, strict=True)
        return without_repeats([write_unit(old, unit, *left) for left in torn])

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
