"""The lowest version that may run (section 3, Floor), and every cut in its life.

This search is small and needs no shortcuts. It looks at each content of the flash
that a power-on can find, and takes down what a cut would leave at every moment.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any, NamedTuple

from .calls import with_every_choice
from .flash import (
    CONTRACTS,
    ERASED,
    GARBAGE,
    ONES,
    SHAKY,
    ZEROS,
    Content,
    Contract,
    Flash,
    Marks,
    PowerCuts,
    Sector,
    Unit,
    filled,
    write_unit,
)
from .layouts import TwoLogs

HIGHEST = 3  # the highest version that is ever asked for
UNITS = (2, 3)


class Floor(TwoLogs):
    """The two logs of L3 as records of one number. No version is the last step."""

    name = "Floor"

    def __init__(self, units: int) -> None:
        super().__init__(1, units)
        self.steps = 2**32 - 1

    def marks(self) -> Marks:
        number: Sequence[Content] = (ONES, GARBAGE, *range(HIGHEST + 1))
        log = [number, *[(ONES, GARBAGE)] * (self.units - 1)]
        return {"G[0]": log, "G[1]": log, "H": self.one_unit_used(ONES, ZEROS, GARBAGE)}

    def get(self, flash: Flash) -> int:
        return self.load(flash) or 0

    def raise_to(self, flash: Flash, version: int) -> None:
        if self.get(flash) < version < self.steps:
            self.open(flash, self.current_log(flash), version)


class WatchedFlash:
    """A flash on which nothing is cut. It notes what every cut would have left."""

    def __init__(
        self,
        cuts: PowerCuts,
        sectors: Mapping[str, Sector],
        choose: Callable[[Sequence[Any]], Any],
    ) -> None:
        self.cuts = cuts
        self.sectors = dict(sectors)
        self.choose = choose
        self.after_cuts: list[Contents] = []

    def contents(self, name: str = "", sector: Sector = ()) -> Contents:
        """The whole flash, with another content in one sector if there is a name."""
        changed = {**self.sectors, name: sector} if name else self.sectors
        return tuple(changed.items())

    def read(self, name: str, unit: int) -> Content:
        content = self.sectors[name][unit].content
        return self.choose(self.cuts.listed(name, unit)) if content == SHAKY else content

    def erase(self, name: str) -> None:
        torn = self.cuts.during_erase(name, self.sectors[name])
        self.do(name, torn, (ERASED,) * len(self.sectors[name]))

    def program(self, name: str, unit: int, value: Content) -> None:
        old = self.sectors[name]
        if not old[unit].allows(value):
            raise RuntimeError(f"{name}[{unit}] is programmed again")
        torn = self.cuts.during_program(name, old, unit, value)
        self.do(name, torn, write_unit(old, unit, value))

    def do(self, name: str, torn: list[Sector], after: Sector) -> None:
        self.after_cuts.append(self.contents())
        self.after_cuts += [self.contents(name, sector) for sector in torn]
        self.sectors[name] = after
        self.after_cuts.append(self.contents())


Contents = tuple[tuple[str, tuple[Unit, ...]], ...]


class PowerOn(NamedTuple):
    """What the flash holds, and the versions that a read may give there."""

    flash: Contents
    right: frozenset[int]


class Result(NamedTuple):
    """What the search says about one contract and one size."""

    contract: str
    U: int
    verdict: str
    power_on_states: int | None = None
    cuts: int | None = None
    goes_down: int | None = None
    too_high: int | None = None


def examine(contract: Contract, units: int) -> Result:
    """Every life in which the device reads the version at each power-on, and then
    raises it to one of the versions or does not."""
    floor = Floor(units)
    cuts = PowerCuts(contract, floor.marks())
    garbage = {name: filled(GARBAGE, units) for name in floor.marks()}
    flash = WatchedFlash(cuts, garbage, lambda options: options[0])
    floor.format(flash)
    level = [PowerOn(flash.contents(), frozenset({0}))]
    seen = set(level)
    ways: dict[Contents, int] = {}
    failures: dict[str, int] = {}
    number_of_cuts = 0
    while level:
        after_cut: dict[PowerOn, None] = {}
        for power_on in level:  # the list grows while it is being read
            count = 0

            def read(
                choose: Callable[[Sequence[Any]], Any], now: PowerOn = power_on
            ) -> int:
                return floor.get(WatchedFlash(cuts, dict(now.flash), choose))

            for version in with_every_choice(read):
                if version < min(power_on.right):
                    failures.setdefault("goes_down", number_of_cuts)
                elif version not in power_on.right:
                    failures.setdefault("too_high", number_of_cuts)
                for wish in range(1, HIGHEST + 1):

                    def change(
                        choose: Callable[[Sequence[Any]], Any],
                        now: PowerOn = power_on,
                        wish: int = wish,
                    ) -> WatchedFlash:
                        flash = WatchedFlash(cuts, dict(now.flash), choose)
                        floor.raise_to(flash, wish)
                        return flash

                    higher = max(version, wish)
                    for flash in with_every_choice(change):
                        after = PowerOn(flash.contents(), frozenset({higher}))
                        if after not in seen:
                            seen.add(after)
                            level.append(after)
                        count += len(flash.after_cuts)
                        for left in flash.after_cuts:
                            after_cut[PowerOn(left, frozenset({version, higher}))] = None
            ways[power_on.flash] = count
        if failures:
            return Result(contract.name, units, "broken", **failures)
        level = [power_on for power_on in after_cut if power_on not in seen]
        seen.update(level)
        number_of_cuts += 1
    return Result(contract.name, units, "holds", len(ways), sum(ways.values()))


def examine_all() -> list[Result]:
    return [examine(contract, units) for contract in CONTRACTS.values() for units in UNITS]
