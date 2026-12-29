"""The program of section 3 with the mark layouts L1, L2 and L3."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from typing import Any, TypeGuard

from .flash import GARBAGE, ONES, ZEROS, Content, Flash, Marks

NOTHING_TO_DO = "NOTHING_TO_DO"
SWAPPED = "SWAPPED"
ASKED = "ASKED"
ALREADY_DUE = "ALREADY_DUE"
ON_TRIAL = "ON_TRIAL"
WENT_BACK = "WENT_BACK"
CONFIRMED = "CONFIRMED"
NO_TRIAL = "NO_TRIAL"


class Swap:
    """boot() and ask(). A layout adds the operations on the marks.

    Both calls are divided after load(), because the rest depends on its result
    only. In an idle state boot() returns before any step, so it changes nothing.
    What resume() and advance() keep in RAM is returned and handed to the next
    advance(), so a run has no hidden memory.
    """

    name = ""

    def __init__(self, n: int, units: int) -> None:
        self.n = n
        self.units = units
        self.steps = 3 * n
        if n < 1 or units < self.least_units():
            raise ValueError(f"{self.name} does not work with n = {n} and U = {units}")

    def least_units(self) -> int:
        return 1

    def marks(self) -> Marks:
        """The mark sectors, with the contents that a torn unit can have."""
        raise NotImplementedError

    def format(self, flash: Flash) -> None:
        raise NotImplementedError

    def load(self, flash: Flash) -> int | None:
        """The number of steps done, or None when the state is idle."""
        raise NotImplementedError

    def request(self, flash: Flash) -> None:
        raise NotImplementedError

    def resume(self, flash: Flash, k: int) -> Any:
        return None

    def advance(self, flash: Flash, ram: Any, k: int) -> Any:
        raise NotImplementedError

    def boot(self, flash: Flash) -> str:
        return self.boot_after_load(flash, self.load(flash))

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        if k is None:
            return NOTHING_TO_DO
        ram = self.resume(flash, k)
        while k < self.steps:
            self.copy_step(flash, k)
            ram = self.advance(flash, ram, k)
            k += 1
        return SWAPPED

    def ask(self, flash: Flash) -> str:
        return self.ask_after_load(flash, self.load(flash))

    def ask_after_load(self, flash: Flash, k: int | None) -> str:
        if k is not None:
            return ALREADY_DUE
        self.request(flash)
        return ASKED

    # Only a swap on trial has a third call, see Trial.
    confirm_after_load: Callable[[Flash, int | None], str] | None = None

    def copy_step(self, flash: Flash, k: int) -> None:
        """Step k of the exchange, as section 2 lists it."""
        i, r = divmod(k, 3)
        source, target = [(f"A[{i}]", "T"), (f"B[{i}]", f"A[{i}]"), ("T", f"B[{i}]")][r]
        flash.erase(target)
        for unit in range(self.units):
            flash.program(target, unit, flash.read(source, unit))

    def is_number(self, content: Content) -> TypeGuard[int]:
        """Whether the content is a number from 0 to 3n."""
        return isinstance(content, int) and 0 <= content <= self.steps

    def one_unit_used(self, *contents: Content) -> list[Sequence[Content]]:
        """A sector of which only unit 0 is ever read."""
        return [contents, *[(GARBAGE,)] * (self.units - 1)]


class FlagAndMarks(Swap):
    """L1: one mark for each step in M, and a flag in F."""

    name = "L1"

    def least_units(self) -> int:
        return self.steps

    def marks(self) -> Marks:
        read, never_read = (ONES, GARBAGE), (GARBAGE,)
        return {
            "M": [read if unit < self.steps else never_read for unit in range(self.units)],
            "F": self.one_unit_used(ONES, ZEROS, GARBAGE),
        }

    def format(self, flash: Flash) -> None:
        flash.erase("F")

    def load(self, flash: Flash) -> int | None:
        if flash.read("F", 0) == ONES:
            return None
        return self.steps_marked(flash)

    def steps_marked(self, flash: Flash) -> int | None:
        """The index of the first mark that is not set, or None."""
        for k in range(self.steps):
            if flash.read("M", k) == ONES:
                return k
        return None

    def request(self, flash: Flash) -> None:
        # If F is set, all marks are. If it is not, they can be anything, and F may
        # hold what a cut erase has left, so F is erased too, but after them.
        is_set = flash.read("F", 0) != ONES
        for sector in ("F", "M") if is_set else ("M", "F"):
            flash.erase(sector)
        flash.program("F", 0, ZEROS)

    def advance(self, flash: Flash, ram: Any, k: int) -> Any:
        flash.program("M", k, ZEROS)


class RotatingRecords(Swap):
    """L2: a record of the progress that moves through three sectors.

    The RAM holds the sector and the number of the newest record.
    """

    name = "L2"
    sectors: Sequence[str] = ("R[0]", "R[1]", "R[2]")

    def marks(self) -> Marks:
        record = self.one_unit_used(ONES, GARBAGE, *range(self.steps + 1))
        return dict.fromkeys(self.sectors, record)

    def next(self, p: int) -> int:
        return 0 if p == self.steps else p + 1

    def follows(self, record: Content, other: Content) -> bool:
        """Whether both are records and the first is the next one after the other."""
        return self.is_number(other) and record == self.next(other)

    def newest(self, x: Sequence[Content]) -> int:
        """The sector of the newest record, tested in the order of the specification."""
        if self.follows(x[0], x[2]) and not self.follows(x[1], x[0]):
            return 0
        if self.follows(x[1], x[0]) and not self.follows(x[2], x[1]):
            return 1
        return 2

    def read_newest(self, flash: Flash) -> tuple[int, int]:
        """The sector and the number of the newest record."""
        x = [flash.read(sector, 0) for sector in self.sectors]
        j = self.newest(x)
        p = x[j]
        return j, p if self.is_number(p) else 0

    def format(self, flash: Flash) -> None:
        for sector in self.sectors:
            flash.erase(sector)
        flash.program(self.sectors[-1], 0, self.steps)
        flash.program(self.sectors[0], 0, 0)

    def load(self, flash: Flash) -> int | None:
        _, p = self.read_newest(flash)
        return None if p == 0 else p - 1

    def write_next(self, flash: Flash, ram: tuple[int, int]) -> tuple[int, int]:
        j, p = ram
        j = (j + 1) % len(self.sectors)
        flash.erase(self.sectors[j])
        flash.program(self.sectors[j], 0, self.next(p))
        return j, self.next(p)

    def request(self, flash: Flash) -> None:
        self.write_next(flash, self.read_newest(flash))

    def resume(self, flash: Flash, k: int) -> Any:
        return self.read_newest(flash)

    def advance(self, flash: Flash, ram: Any, k: int) -> Any:
        return self.write_next(flash, ram)


class TwoLogs(Swap):
    """L3: two logs G[0] and G[1], and a pointer H to the current one.

    The RAM holds the current log and its next free mark.
    """

    name = "L3"

    def least_units(self) -> int:
        return 2

    def marks(self) -> Marks:
        base: Sequence[Content] = (ONES, GARBAGE, *range(self.steps + 1))
        log = [base, *[(ONES, GARBAGE)] * (self.units - 1)]
        return {"G[0]": log, "G[1]": log, "H": self.one_unit_used(ONES, ZEROS, GARBAGE)}

    def format(self, flash: Flash) -> None:
        flash.erase("G[0]")
        flash.erase("H")

    def current_log(self, flash: Flash) -> int:
        return 1 if flash.read("H", 0) == ZEROS else 0

    def load(self, flash: Flash) -> int | None:
        log = f"G[{self.current_log(flash)}]"
        base = flash.read(log, 0)
        if not self.is_number(base) or base == self.steps:
            return None
        done = base
        for unit in range(1, self.units):
            if flash.read(log, unit) == ONES:
                break
            done += 1
            if done == self.steps:
                return None
        return done

    def open(self, flash: Flash, current: int, k: int) -> tuple[int, int]:
        """Start the other log with base k and make it the current one."""
        other = 1 - current
        flash.erase(f"G[{other}]")
        flash.program(f"G[{other}]", 0, k)
        flash.erase("H")
        if other == 1:
            flash.program("H", 0, ZEROS)
        return other, 1

    def request(self, flash: Flash) -> None:
        self.open(flash, self.current_log(flash), 0)

    def resume(self, flash: Flash, k: int) -> Any:
        return self.open(flash, self.current_log(flash), k)

    def advance(self, flash: Flash, ram: Any, k: int) -> Any:
        log, free = ram
        if free == self.units:
            return self.open(flash, log, k + 1)
        flash.program(f"G[{log}]", free, ZEROS)
        return log, free + 1


class Trial(TwoLogs):
    """L3 for a swap that has to be confirmed. The job has twice the steps: the
    second half exchanges the images again, unless confirm() ends the job before."""

    name = "Trial"

    def __init__(self, n: int, units: int) -> None:
        super().__init__(n, units)
        self.half = 3 * n
        self.steps = 6 * n

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        if k is None:
            return NOTHING_TO_DO
        end = self.half if k < self.half else self.steps
        ram = self.resume(flash, k)
        while k < end:
            self.copy_step(flash, k % self.half)
            ram = self.advance(flash, ram, k)
            k += 1
        return ON_TRIAL if end == self.half else WENT_BACK

    def confirm(self, flash: Flash) -> str:
        return self.confirm_after_load(flash, self.load(flash))

    def confirm_after_load(self, flash: Flash, k: int | None) -> str:
        if k != self.half:
            return NO_TRIAL
        self.open(flash, self.current_log(flash), self.steps)
        return CONFIRMED


LAYOUTS: dict[str, type[Swap]] = {
    "L1": FlagAndMarks,
    "L2": RotatingRecords,
    "L3": TwoLogs,
    "Trial": Trial,
}

# The sizes of section 5 as pairs (n, U).
SIZES = {
    "L1": [(n, 3 * n) for n in (1, 2, 3)],
    "L2": [(n, units) for n in (1, 2, 3) for units in (1, 2)],
    "L3": [(n, units) for n in (1, 2, 3) for units in (3 * n + 1, 2, 3)],
    "Trial": [(1, 7), (1, 2), (1, 3), (2, 2), (2, 3), (3, 2), (3, 3)],
}
