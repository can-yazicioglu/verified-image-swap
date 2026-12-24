"""Numbers for sector contents, so that a state of the flash is a short tuple."""

from __future__ import annotations

from typing import NamedTuple

from .flash import Sector

# One number for each sector. Equal numbers mean that all units hold and take the same.
State = tuple[int, ...]


def put(state: State, place: int, number: int) -> State:
    """The state with another content in one sector."""
    return state[:place] + (number,) + state[place + 1 :]


class Group(NamedTuple):
    """All contents that a cut erase leaves in the mark sector at `place`.

    There can be very many. They all behave the same until the program reads the
    sector, so they are kept together and split only then.
    """

    place: int


class ReadsGroup(Exception):
    """The program reads a sector that is still kept as a group."""

    def __init__(self, group: Group) -> None:
        super().__init__(group)
        self.group = group


class SectorTable:
    """Gives every sector content, or group of contents, a number."""

    def __init__(self) -> None:
        self.contents: list[Sector | Group] = []
        self.numbers: dict[Sector | Group, int] = {}

    def number(self, content: Sector | Group) -> int:
        known = self.numbers.get(content)
        if known is None:
            known = self.numbers[content] = len(self.contents)
            self.contents.append(content)
        return known

    def sector(self, number: int) -> Sector:
        """The content with this number. A group has to be split first."""
        content = self.contents[number]
        if isinstance(content, Group):
            raise ReadsGroup(content)
        return content
