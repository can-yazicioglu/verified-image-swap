"""The steps of boot() and ask(), recorded once for all states with the same marks.

The program reads marks only before the first erase or program step of a call.
After that its steps are fixed. So a call is recorded as a list of steps, and the
graph goes through that list instead of running the program again.
"""

from __future__ import annotations

from collections.abc import Callable, Iterator, Sequence
from typing import Any, NamedTuple, TypeVar

from .flash import SHAKY, Flash, PowerCuts
from .layouts import Swap
from .sectors import Group, ReadsGroup, SectorTable, State

T = TypeVar("T")
Chooser = Callable[[Sequence[Any]], Any]


class Copied(NamedTuple):
    """Stands for the content of a data unit while a call is being recorded."""

    place: int
    unit: int


class Step(NamedTuple):
    """One entry of a recorded call. The last one says what the call returns."""

    operation: str  # "erase", "program" or "return"
    place: int = 0
    unit: int = 0
    value: Any = None
    after_steps: bool = False  # for a return: whether the call has done anything


class Reads(NamedTuple):
    """The reads of marks in a call. `number` counts all of them, and `shaky`
    lists those of shaky units as (number of the read, unit, value)."""

    number: int = 0
    shaky: tuple[tuple[int, str, Any], ...] = ()


class Course(NamedTuple):
    """One way in which a call can go: its reads of marks and its first step."""

    reads: Reads
    first: int


class Calls(NamedTuple):
    """All courses of each call for one content of the marks."""

    boot: list[Course]
    ask: list[Course]
    confirm: list[Course]


def with_every_choice(run: Callable[[Chooser], T]) -> Iterator[T]:
    """Call run(choose) once for every series of answers that choose can give."""
    script: list[int] = []  # which option each question gets
    sizes: list[int] = []  # how many options each question had

    def choose(options: Sequence[Any]) -> Any:
        turn = len(sizes)
        if turn == len(script):
            script.append(0)
        sizes.append(len(options))
        return options[script[turn]]

    while True:
        sizes.clear()
        yield run(choose)
        while script and script[-1] + 1 == sizes[len(script) - 1]:
            script.pop()
        if not script:
            return
        script[-1] += 1


class Recorder:
    """A flash that answers reads of marks and only takes down the steps."""

    def __init__(self, book: CallBook, marks: State, choose: Chooser, reads: Reads) -> None:
        self.book = book
        self.marks = marks
        self.choose = choose
        self.reads = reads
        self.steps: list[Step] = []

    def read(self, sector: str, unit: int) -> Any:
        place = self.book.places[sector]
        mark = place - self.book.first_mark
        if mark < 0:
            return Copied(place, unit)
        if self.steps:
            raise RuntimeError("a call that reads a mark after a step cannot be recorded")
        number, shaky = self.reads
        content = self.book.table.sector(self.marks[mark])[unit].content
        if content == SHAKY:
            content = self.choose(self.book.cuts.listed(sector, unit))
            shaky += ((number + 1, f"{sector}[{unit}]", content),)
        self.reads = Reads(number + 1, shaky)
        return content

    def erase(self, sector: str) -> None:
        self.steps.append(Step("erase", self.book.places[sector]))

    def program(self, sector: str, unit: int, value: Any) -> None:
        self.steps.append(Step("program", self.book.places[sector], unit, value))


class CallBook:
    """All recorded calls of one layout. A sector that the specification does not
    list has no place here, so a call that touches one stops with an error."""

    def __init__(
        self, swap: Swap, places: dict[str, int], table: SectorTable, cuts: PowerCuts
    ) -> None:
        self.swap = swap
        self.places = places
        self.first_mark = len(places) - len(cuts.marks)
        self.table = table
        self.cuts = cuts
        # An entry is a step and the number of the entry after it. Calls that end
        # alike share their entries.
        self.code: list[tuple[Step, int]] = []
        self.numbers: dict[tuple[Step, int], int] = {}
        self.known: dict[State, Calls | Group] = {}

    def steps_of_format(self) -> list[Step]:
        recorder = Recorder(self, (), lambda options: options[0], Reads())
        self.swap.format(recorder)
        return recorder.steps

    def calls(self, marks: State) -> Calls | Group:
        """All courses for these marks, or the group that has to be split first."""
        if marks not in self.known:
            try:
                loads = self.loads(marks)
                self.known[marks] = Calls(
                    self.courses(marks, loads, self.swap.boot_after_load),
                    self.courses(marks, loads, self.swap.ask_after_load),
                    self.courses(marks, loads, self.swap.confirm_after_load),
                )
            except ReadsGroup as reason:
                self.known[marks] = reason.group
        return self.known[marks]

    def loads(self, marks: State) -> dict[int | None, Reads]:
        """Every result that load() can have, with one series of reads for it."""

        def load(choose: Chooser) -> tuple[int | None, Reads]:
            recorder = Recorder(self, marks, choose, Reads())
            return self.swap.load(recorder), recorder.reads

        results: dict[int | None, Reads] = {}
        for steps_done, reads in with_every_choice(load):
            results.setdefault(steps_done, reads)
        return results

    def courses(
        self,
        marks: State,
        loads: dict[int | None, Reads],
        rest_of_call: Callable[[Flash, int | None], str] | None,
    ) -> list[Course]:
        """Record the rest of a call for every result of load() and for every
        series of values that shaky units can give after it. No layout has to have
        all calls."""
        found: dict[int, Course] = {}
        if rest_of_call is None:
            return []
        for steps_done, reads in loads.items():

            def run(
                choose: Chooser, steps_done: int | None = steps_done, reads: Reads = reads
            ) -> Course:
                recorder = Recorder(self, marks, choose, reads)
                result = rest_of_call(recorder, steps_done)
                last = Step("return", value=result, after_steps=bool(recorder.steps))
                steps = [*recorder.steps, last]
                return Course(recorder.reads, self.first_entry(steps))

            # Readings that lead to the same steps make no difference. One is enough.
            for course in with_every_choice(run):
                found.setdefault(course.first, course)
        return list(found.values())

    def first_entry(self, steps: Sequence[Step]) -> int:
        """Store a call from its end, and give the number of its first entry."""
        following = -1
        for step in reversed(steps):
            entry = (step, following)
            if entry not in self.numbers:
                self.numbers[entry] = len(self.code)
                self.code.append(entry)
            following = self.numbers[entry]
        return following
