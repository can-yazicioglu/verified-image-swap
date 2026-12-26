"""The layouts of section 6, which are known to be wrong, and three programs that say
something untrue. They test the search."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

from .flash import GARBAGE, ONES, ZEROS, Content, Flash, Marks
from .layouts import NOTHING_TO_DO, SWAPPED, FlagAndMarks, RotatingRecords, TwoLogs


class NoFlag(FlagAndMarks):
    """L1 without the flag. A swap is due unless all marks are set."""

    def marks(self) -> Marks:
        return {"M": super().marks()["M"]}

    def format(self, flash: Flash) -> None:
        pass  # garbage in M means that all marks are set, which is idle

    def load(self, flash: Flash) -> int | None:
        return self.steps_marked(flash)

    def request(self, flash: Flash) -> None:
        flash.erase("M")


class FlagAlwaysErased(FlagAndMarks):
    """L1 with a request that always erases F first, also when the flag is not set."""

    def request(self, flash: Flash) -> None:
        flash.erase("F")
        flash.erase("M")
        flash.program("F", 0, ZEROS)


class FlagErasedOnlyWhenSet(FlagAndMarks):
    """L1 with a request that leaves F alone when it is not set. A cut erase can have hit it."""

    def request(self, flash: Flash) -> None:
        if flash.read("F", 0) != ONES:
            flash.erase("F")
        flash.erase("M")
        flash.program("F", 0, ZEROS)


class LastMarkCounts(FlagAndMarks):
    """L1 with a load() that takes the last mark that is set, whatever stands before it."""

    def steps_marked(self, flash: Flash) -> int | None:
        done = 0
        for k in range(self.steps):
            if flash.read("M", k) != ONES:
                done = k + 1
        return done if done < self.steps else None


class MarkForTheWholeSwap(FlagAndMarks):
    """L1 with one more mark behind the others, which says that the swap is complete."""

    def least_units(self) -> int:
        return self.steps + 1

    def marks(self) -> Marks:
        read, never_read = (ONES, GARBAGE), (GARBAGE,)
        marks = [read if unit <= self.steps else never_read for unit in range(self.units)]
        return {**super().marks(), "M": marks}

    def load(self, flash: Flash) -> int | None:
        if flash.read("F", 0) == ONES or flash.read("M", self.steps) != ONES:
            return None
        k = self.steps_marked(flash)
        return self.steps if k is None else k

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        reply = super().boot_after_load(flash, k)
        if k is not None:
            flash.program("M", self.steps, ZEROS)
        return reply


class LogsWrittenAtEachBoot(TwoLogs):
    """L3 with a boot that opens the other log also when nothing is due, and says so there."""

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        if k is None:
            self.open(flash, self.current_log(flash), self.steps)
            return NOTHING_TO_DO
        return super().boot_after_load(flash, k)


class TwoRecordsWithPrevious(RotatingRecords):
    """L2 with two sectors. R[0] is the newest if it follows R[1], otherwise R[1]."""

    sectors = ("R[0]", "R[1]")

    def newest(self, x: Sequence[Content]) -> int:
        return 0 if self.follows(x[0], x[1]) else 1


class TwoRecordsWithoutNext(RotatingRecords):
    """L2 with two sectors. R[0] is the newest if it is a number and R[1] does not
    follow it, otherwise R[1]."""

    sectors = ("R[0]", "R[1]")

    def newest(self, x: Sequence[Content]) -> int:
        return 0 if self.is_number(x[0]) and not self.follows(x[1], x[0]) else 1


class SameLogAgain(TwoLogs):
    """L3 with a resume() that goes on in the current log and opens no new one."""

    def resume(self, flash: Flash, k: int) -> Any:
        log = self.current_log(flash)
        free = 1
        while free < self.units and flash.read(f"G[{log}]", free) != ONES:
            free += 1
        return log, free


class SaysSwapped(FlagAndMarks):
    """A boot() with nothing to do says that it has exchanged the images."""

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        super().boot_after_load(flash, k)
        return SWAPPED


class SaysNothing(FlagAndMarks):
    """A boot() that has exchanged the images says that there was nothing to do."""

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        super().boot_after_load(flash, k)
        return NOTHING_TO_DO


class WorksWhileIdle(FlagAndMarks):
    """A boot() with nothing to do erases the scratch sector."""

    def boot_after_load(self, flash: Flash, k: int | None) -> str:
        if k is None:
            flash.erase("T")
        return super().boot_after_load(flash, k)
