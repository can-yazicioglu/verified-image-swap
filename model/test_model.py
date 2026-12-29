"""Tests of the flash, the contracts, the counting, the runs and the replay."""

from __future__ import annotations

import io
import json
import random
import re
import tempfile
import unittest
from contextlib import redirect_stdout
from itertools import product
from pathlib import Path
from unittest import mock

from . import __main__ as command_line
from . import updates
from . import wrong_layouts as wrong
from .calls import with_every_choice
from .flash import (
    CONTRACTS,
    ERASED,
    GARBAGE,
    NOTHING,
    ONES,
    SHAKY,
    ZEROS,
    Content,
    Flash,
    PowerCuts,
    Sector,
    Unit,
    filled,
    image_sector,
    write_unit,
)
from .graph import (
    BOOTED,
    EVERY_KIND,
    EXCHANGED,
    FORBIDDEN,
    LOST,
    ORDER,
    POWER_ON,
    REFUSED,
    UNTRUE,
    Cell,
    Due,
    Event,
    Failure,
)
from .layouts import LAYOUTS, SIZES, FlagAndMarks, RotatingRecords, Swap, Trial, TwoLogs
from .replay import Images, Mismatch, ScriptedFlash, replay
from .runs import write_run
from .search import (
    Case,
    Run,
    count_states,
    examine,
    explore,
    fewest_cuts,
    refuse_overlap,
    shortest_run,
)
from .sectors import put
from .trial import Situation, TrialCell, cell_of

C1, C2, C3 = CONTRACTS.values()

# The cuts and the power-ons until forbidden-step, wrong-order and image-lost.
Fails = tuple["tuple[int, int] | None", ...]
L1_C2_FAILS: Fails = ((1, 3), (1, 4), (1, 4))
L1_C3_FAILS: Fails = ((1, 3), (1, 3), (1, 4))
L2_FAILS: Fails = (None, (1, 3), (1, 3))
L3_FAILS: Fails = (None, (1, 3), (1, 4))
TRIAL_FAILS: Fails = (None, (1, 3), (1, 5))
# For each layout and U with n = 1: the number of states under C1, C2 and C3, or
# how the case fails.
RESULTS: dict[tuple[str, int], tuple[int | Fails, ...]] = {
    ("L1", 3): (2_140, L1_C2_FAILS, L1_C3_FAILS),
    ("L2", 1): (732, 522, L2_FAILS),
    ("L2", 2): (9_384, 8_592, L2_FAILS),
    ("L3", 4): (106_175, 103_853, L3_FAILS),
    ("L3", 2): (18_549, 17_501, L3_FAILS),
    ("L3", 3): (48_569, 47_255, L3_FAILS),
    ("Trial", 2): (52_424, 49_580, TRIAL_FAILS),
    ("Trial", 3): (139_136, 135_248, TRIAL_FAILS),
}

EXAMPLE = """
layout L1
contract C2
n 1
U 3
failure forbidden-step

power on
  boot returns NOTHING_TO_DO
  ask returns ASKED
power on
  boot is cut during step 5, program M[0] ZEROS, leaves ONES
power on
  boot starts step 5, program M[0] ZEROS, not allowed
"""

# The last mark of a swap was cut. It reads as set, and one boot later it does not. So this boot
# makes the last copy again. T still holds the image that was in slot B before the new one.
OLD_COPY = """
layout L3
contract C3
n 1
U 2
failure image-lost

power on
  boot returns NOTHING_TO_DO
  ask returns ASKED
power on
  boot is cut during step 18, program G[1][1] ZEROS, leaves GARBAGE
power on
  read 3 of boot, G[1][1], shows GARBAGE
  boot returns NOTHING_TO_DO
  new image in B
power on
  read 3 of boot, G[1][1], shows ONES
  boot returns SWAPPED
  lost B[0]
"""

# The same after a trial that nobody confirmed. Here the last mark of the way back was cut.
OLD_COPY_AFTER_A_TRIAL = """
layout Trial
contract C3
n 1
U 2
failure image-lost

power on
  boot returns NOTHING_TO_DO
  ask returns ASKED
power on
  boot returns ON_TRIAL
power on
  boot is cut during step 18, program G[1][1] ZEROS, leaves GARBAGE
power on
  read 3 of boot, G[1][1], shows GARBAGE
  boot returns NOTHING_TO_DO
  new image in B
power on
  read 3 of boot, G[1][1], shows ONES
  boot returns WENT_BACK
  lost B[0]
"""

# The last copy was cut in its last unit. The right content stands there, but it is not there to stay.
# The flag was cut as well, so a boot can find nothing to do.
SHAKY_COPY = """
layout L1
contract C3
n 1
U 3
failure image-lost

power on
  boot returns NOTHING_TO_DO
  ask is cut during step 3, program F[0] ZEROS, leaves ZEROS
power on
  read 1 of boot, F[0], shows ZEROS
  boot is cut during step 14, program B[0][2] X[0][2], leaves X[0][2]
power on
  read 1 of boot, F[0], shows ONES
  boot returns NOTHING_TO_DO
  lost B[0]
"""


class FlashTest(unittest.TestCase):
    half_written = (Unit("X[0][0]"), ERASED, ERASED)

    def test_a_cut_step_on_data(self) -> None:
        cuts = PowerCuts(C2, FlagAndMarks(1, 3).marks())
        kept = Unit("X[0][0]"), Unit(ONES), Unit(ONES)
        torn = cuts.during_erase("T", self.half_written)
        self.assertEqual(torn, [filled(ONES, 3), filled(GARBAGE, 3), kept])
        torn = cuts.during_program("T", self.half_written, 1, "X[0][1]")
        self.assertEqual([units[1] for units in torn], [*map(Unit, (ONES, GARBAGE, "X[0][1]"))])
        for units in torn:
            self.assertEqual(units[::2], self.half_written[::2])

    def test_a_cut_step_on_marks(self) -> None:
        l1, l2, l3 = FlagAndMarks(1, 4), RotatingRecords(1, 2), TwoLogs(1, 4)
        mark, number = {ONES, GARBAGE, ZEROS}, {ONES, GARBAGE, 0, 1, 2, 3}
        # The number of contents after an erase, and the contents after a program step.
        cases: list[tuple[Swap, str, int, int, Content, set[object]]] = [
            (l1, "M", 2**3, 2, ZEROS, {*mark}),
            (l1, "F", 3, 0, ZEROS, {*mark}),
            (l2, "R[1]", 6, 0, 2, {*number}),
            (l3, "G[0]", 6 * 2**3, 0, 0, {*number}),
            (l3, "G[1]", 6 * 2**3, 3, ZEROS, {*mark}),
            (l3, "H", 3, 0, ZEROS, {*mark}),
        ]
        for swap, name, contents, unit, value, left in cases:
            with self.subTest(layout=swap.name, sector=name, unit=unit):
                cuts = PowerCuts(C1, swap.marks())
                torn = cuts.during_erase(name, ())
                self.assertEqual(len(set(torn)), contents)
                self.assertEqual({unit.takes for units in torn for unit in units}, {NOTHING})
                torn = cuts.during_program(name, (ERASED,) * swap.units, unit, value)
                self.assertEqual({units[unit].content for units in torn}, left)
                takes_zeros = [units[unit] for units in torn if units[unit].takes != NOTHING]
                self.assertEqual(takes_zeros, [Unit(ONES, ZEROS)])

    def test_only_c3_makes_units_shaky(self) -> None:
        for contract in (C1, C2, C3):
            cuts = PowerCuts(contract, FlagAndMarks(1, 3).marks())
            torn = cuts.during_erase("M", self.half_written)
            torn += cuts.during_program("T", self.half_written, 1, ZEROS)
            shaky = [any(unit.content == SHAKY for unit in units) for units in torn]
            self.assertEqual(set(shaky), {contract is C3})

    def test_when_a_program_step_may_start(self) -> None:
        for value in (ZEROS, 5):
            self.assertTrue(ERASED.allows(value))
            self.assertFalse(Unit(ONES).allows(value))
            self.assertEqual(Unit(ONES, ZEROS).allows(value), value == ZEROS)
        for contract in (C1, C2, C3):
            for content in (ONES, GARBAGE, ZEROS, 5):
                for allowed in (True, False):
                    again = contract is C1 and allowed and content == ONES
                    takes = contract.takes_after(allowed, content)
                    self.assertEqual(takes, ZEROS if again else NOTHING)
            with self.assertRaises(Mismatch):  # a replay must not do such a step silently
                ScriptedFlash(FlagAndMarks(1, 3), contract).program("M", 0, ZEROS)


class UnsteadyImages(PowerCuts):
    """Marks as the contract has it, but image data that was cut reads differently every time."""

    def during_erase(self, name: str, old: Sector) -> list[Sector]:
        self.is_shaky = name not in self.marks
        return super().during_erase(name, old)

    def during_program(self, name: str, old: Sector, unit: int, value: Content) -> list[Sector]:
        self.is_shaky = name not in self.marks
        return super().during_program(name, old, unit, value)


class SearchTest(unittest.TestCase):
    def test_two_swaps_without_cuts_at_every_size(self) -> None:
        for swap in (LAYOUTS[layout](*size) for layout in SIZES for size in SIZES[layout]):
            if isinstance(swap, Trial):
                continue
            flash = ScriptedFlash(swap, C2)
            images = Images(flash, swap)
            swap.format(flash)
            for order in ("YX", "XY"):
                with self.subTest(layout=swap.name, n=swap.n, U=swap.units, order=order):
                    flash.begin([])
                    self.assertEqual((swap.boot(flash), flash.steps), ("NOTHING_TO_DO", 0))
                    self.assertEqual((swap.ask(flash), swap.ask(flash)), ("ASKED", "ALREADY_DUE"))
                    self.assertEqual((swap.boot(flash), images.order()), ("SWAPPED", order))
                    images.replace_b()
                    self.assertEqual(images.order(), order)
                    self.assertEqual(flash.sectors["T"], [Unit(GARBAGE)] * swap.units)

    def test_trials_without_cuts_at_every_size(self) -> None:
        for size in SIZES["Trial"]:
            swap = Trial(*size)
            flash = ScriptedFlash(swap, C2)
            images = Images(flash, swap)
            swap.format(flash)
            for calls, results, order in [
                (["boot", "confirm"], ["NOTHING_TO_DO", "NO_TRIAL"], "XY"),
                (["ask", "confirm", "boot", "ask"], ["ASKED", "NO_TRIAL", "ON_TRIAL"], "YX"),
                (["boot", "boot", "confirm"], ["WENT_BACK", "NOTHING_TO_DO", "NO_TRIAL"], "XY"),
                (["ask", "boot", "confirm"], ["ASKED", "ON_TRIAL", "CONFIRMED"], "YX"),
                (["boot", "ask", "boot"], ["NOTHING_TO_DO", "ASKED", "ON_TRIAL"], "XY"),
                (["ask", "boot"], ["ALREADY_DUE", "WENT_BACK"], "YX"),
            ]:
                with self.subTest(size=size, calls=calls):
                    flash.begin([])
                    found = []
                    for call in calls:
                        found.append(getattr(swap, call)(flash))
                        if call == "boot" and found[-1] != "ON_TRIAL":
                            images.replace_b()
                    self.assertEqual(found[: len(results)], results)
                    self.assertEqual(images.order(), order)

    def test_every_series_of_choices(self) -> None:
        series = with_every_choice(lambda choose: [choose("ab"), *map(choose, ["cd", "efg"])])
        self.assertEqual(list(series), [[a, b, c] for a in "ab" for b in "cd" for c in "efg"])

    def test_all_cases_with_n_1(self) -> None:
        for (layout, units), results in RESULTS.items():
            for contract, result in zip((C1, C2, C3), results, strict=True):
                with self.subTest(layout=layout, U=units, contract=contract.name):
                    swap = LAYOUTS[layout](1, units)
                    case = examine(swap, contract)
                    if isinstance(result, int):
                        self.assertEqual(case[4:], ("holds", result, None, None, None))
                        continue
                    self.assertEqual(case[4:], ("broken", None, *(r and r[0] for r in result)))
                    for kind, numbers in zip((FORBIDDEN, ORDER, LOST), result, strict=True):
                        run = shortest_run(swap, contract, kind)
                        self.assertEqual(run is None, numbers is None)
                        if run and numbers:
                            cuts, power_ons = numbers
                            told = f"{kind} after {cuts} power cuts and {power_ons} power-ons"
                            true = replay(write_run(run), []).replace(" cut ", " cuts ")
                            self.assertEqual(true, told)

    def test_what_a_new_image_changes(self) -> None:
        """Only the units of T that hold the image of slot B become garbage. When one of
        the images is not complete, there is no new one."""
        cell = Cell(FlagAndMarks(1, 5), C3)
        scratch = Unit("X[0][0]"), Unit("Y[0][1]"), ERASED, Unit(SHAKY), Unit(ZEROS)
        marks = cell.start()[0][3:]
        for order, unit in (("XY", 1), ("YX", 0)):
            state = (*cell.complete[order], cell.table.number(scratch), *marks)
            after = put(state, 2, cell.table.number(write_unit(scratch, unit, GARBAGE)))
            edge = False, Event("new image"), (after, Due(order), BOOTED)
            self.assertIn(edge, list(cell.successors((state, Due(order), BOOTED))))
            for unchanged in (after, put(state, 0, state[1]), put(state, 1, state[2])):
                edges = cell.successors((unchanged, Due(order), BOOTED))
                self.assertNotIn(Event("new image"), [event for _, event, _ in edges])

    def test_no_new_image_on_trial(self) -> None:
        """The flash is the same in both cases. T holds a copy of slot B, as after any
        swap. On trial this is the image to go back to."""
        cell = TrialCell(Trial(1, 2), C3)
        slots, marks = cell.complete["YX"], cell.start()[0][3:]
        state = (*slots, slots[1], *marks)
        cases = (Situation("YX", "idle"), 1), (Situation("XY", "on trial"), 0)
        for situation, new_images in cases:
            edges = cell.successors((state, frozenset({situation}), BOOTED))
            events = [event for _, event, _ in edges]
            self.assertEqual(events.count(Event("new image")), new_images, situation)

    def test_the_states_that_new_images_add(self) -> None:
        """Worked out on paper for L2 with one unit. After a swap T holds a copy of slot B,
        and a new image turns it into garbage. When a swap is due, a cut erase of T does the
        same, so only idle states are added. In these the newest record is a 0 in one of the
        three sectors, and before it stands a 3. After it stands the 2 of the last swap, or
        what a cut request has left: an erased unit, or any content but the 1 that makes the
        swap due. Together with the order of the images these are 3 * 2 * 6 states. The six
        with XY and the 0 in R[0] are known without a new image, because T holds garbage at
        the start."""

        def power_on_states() -> set[tuple[tuple[Unit, ...], ...]]:
            cell = Cell(RotatingRecords(1, 1), C2, grouped=False)
            states = {state for state, _, code in explore(cell, EVERY_KIND)[2] if code == POWER_ON}
            return {tuple(map(cell.table.sector, state)) for state in states}

        with mock.patch.object(Cell, "with_new_image", lambda _, state, due: state):
            without = power_on_states()
        added = set()
        contents: list[Content] = [ONES, GARBAGE, 0, 2, 3]
        following = [(ERASED,), *((Unit(content),) for content in contents)]
        for newest, order, record in product(range(3), EXCHANGED, following):
            if (newest, order) != (0, "XY"):
                slots = [image_sector(image, 0, 1) for image in order]
                records = [(Unit(0),), record, (Unit(3),)]
                records = records[-newest:] + records[:-newest]
                added.add((*slots, (Unit(GARBAGE),), *records))
        self.assertEqual((len(without), len(added)), (492, 5 * 6))
        self.assertEqual(power_on_states() - without, added)

    def test_a_refused_request_is_a_failure(self) -> None:
        failure, cuts, _ = explore(Cell(TwoLogs(1, 2), C3), frozenset({REFUSED}))
        self.assertEqual((failure and failure.kind, cuts), (REFUSED, 1))

    def test_an_untrue_answer_is_a_failure(self) -> None:
        for layout in (wrong.SaysSwapped, wrong.SaysNothing, wrong.WorksWhileIdle):
            with self.subTest(layout=layout.__name__):
                failure, cuts, _ = explore(Cell(layout(1, 3), C1), EVERY_KIND)
                self.assertEqual((failure and failure.kind, cuts), (UNTRUE, 0))

    def test_groups_do_not_change_the_count(self) -> None:
        for swap in (FlagAndMarks(1, 3), RotatingRecords(1, 2), TwoLogs(1, 2)):
            nodes = explore(Cell(swap, C1, grouped=False), EVERY_KIND)[2]
            states = {state for state, _, code in nodes if code == POWER_ON}
            cell = Cell(swap, C1)
            grouped = count_states(cell, explore(cell, EVERY_KIND)[2])
            self.assertEqual(grouped, len(states), swap.name)
        with self.assertRaises(RuntimeError):
            refuse_overlap([((1, 7, 3), 1), ((1, 2, 8), 2)], [1, 2])

    def test_only_the_marks_need_steady_reads(self) -> None:
        for swap, contract in (
            (FlagAndMarks(1, 3), C1),
            (RotatingRecords(1, 2), C2),
            (RotatingRecords(2, 1), C2),
            (TwoLogs(1, 2), C2),
            (TwoLogs(1, 4), C2),
        ):
            cell = Cell(swap, contract)
            cell.cuts = UnsteadyImages(contract, swap.marks())
            seen, waiting = {cell.start()}, [cell.start()]
            while waiting:
                for _, event, after in cell.successors(waiting.pop()):
                    assert not isinstance(after, Failure), after.text
                    self.assertFalse(event and event.from_shaky, "a copy reads a unit that was cut")
                    if after not in seen:
                        seen.add(after)
                        waiting.append(after)

    def test_layouts_that_are_known_to_be_wrong(self) -> None:
        cases: list[tuple[Swap, str, int]] = [
            (wrong.NoFlag(1, 3), LOST, 1),
            (wrong.FlagAlwaysErased(1, 3), LOST, 2),
            (wrong.FlagErasedOnlyWhenSet(1, 3), FORBIDDEN, 1),
            (wrong.TwoRecordsWithPrevious(1, 1), LOST, 1),
            (wrong.TwoRecordsWithoutNext(1, 1), LOST, 1),
            (wrong.SameLogAgain(1, 2), FORBIDDEN, 1),
        ]
        for swap, kind, fewest in cases:
            with self.subTest(layout=type(swap).__name__):
                contract = C1 if swap.name == "L1" else C2
                self.assertEqual(fewest_cuts(swap, contract, kind), fewest)
                run = shortest_run(swap, contract, kind)
                assert run
                self.assertTrue(replay(write_run(run), [], swap).startswith(kind))
        # Under C1 a mark that still reads ONES may be set again after a cut in its program step.
        self.assertIsNone(explore(Cell(wrong.SameLogAgain(1, 2), C1), EVERY_KIND)[0])

    def test_the_last_mark_does_not_save_l1(self) -> None:
        for n in (1, 2):
            swap = wrong.LastMarkCounts(n, 3 * n)
            self.assertEqual(examine(swap, C1).verdict, "holds")
            self.assertEqual(examine(swap, C2)[4:], ("broken", None, 1, 1, 1))

    def test_a_mark_for_the_whole_swap_does_not_save_l1(self) -> None:
        for n in (1, 2):
            swap = wrong.MarkForTheWholeSwap(n, 3 * n + 1)
            self.assertEqual(examine(swap, C1).verdict, "holds")
            self.assertEqual(examine(swap, C2)[4:], ("broken", None, 1, 1, 2))

    def test_a_boot_that_writes_helps_against_one_cut_only(self) -> None:
        for swap, fewest in ((TwoLogs(1, 4), 1), (wrong.LogsWrittenAtEachBoot(1, 4), 2)):
            for kind in (FORBIDDEN, ORDER, LOST):
                self.assertIsNone(fewest_cuts(swap, C2, kind))
            self.assertEqual(fewest_cuts(swap, C3, LOST), fewest)


def random_run(cell: Cell, choice: random.Random) -> Run:
    """Any way through the graph to a failure, with a cut at about every tenth step."""
    node, events = cell.start(), list[Event]()
    while True:
        edges = list(cell.successors(node))
        failures = [edge for edge in edges if isinstance(edge[2], Failure)]
        without_cut = [edge for edge in edges if not edge[0]]
        likely = without_cut if choice.random() < 0.9 else edges
        _, event, target = choice.choice(failures or likely)
        events += [event] if event else []
        if isinstance(target, Failure):
            return Run(cell, 0, events, target)
        node = target


class RunTest(unittest.TestCase):
    def test_random_runs_come_true(self) -> None:
        """The graph and the replay must agree, also far from the shortest runs."""
        choice, written = random.Random(1), {name: list[str]() for name in LAYOUTS}
        l1, l2, l3 = FlagAndMarks(1, 3), RotatingRecords(1, 1), TwoLogs(1, 2)
        trial = Trial(1, 2)
        # Only about one run in a hundred reads a shaky unit of T, so there have to be many.
        for swap, contract in 75 * [(l1, C2), (l1, C3), (l2, C3), (l3, C3), (trial, C3)]:
            run = random_run(cell_of(swap)(swap, contract, carry_on=True, grouped=False), choice)
            if run.failure.kind not in (REFUSED, UNTRUE):  # section 7 has no file for them
                lines = write_run(run)
                self.assertTrue(replay(lines, []).startswith(run.failure.kind), lines)
                written[swap.name] += lines
        every_line = [line for lines in written.values() for line in lines]
        for pattern in (r"read \d+ of boot, T\[\d\], shows", "goes on after", "is cut after"):
            self.assertTrue(any(re.search(pattern, line) for line in every_line), pattern)
        for name, lines in written.items():
            self.assertIn("  new image in B", lines, name)

    def test_the_example_of_the_specification(self) -> None:
        told: list[str] = []
        result = replay(EXAMPLE.splitlines(), told)
        self.assertEqual(result, "forbidden-step after 1 power cut and 3 power-ons")
        self.assertEqual(told[-1], "    step 5, program M[0] ZEROS, not allowed")

    def test_a_new_image_is_lost_under_an_old_copy(self) -> None:
        told: list[str] = []
        result = replay(OLD_COPY.splitlines(), told)
        self.assertEqual(result, "image-lost after 1 power cut and 4 power-ons")
        self.assertIn("  new image in B", told)
        self.assertEqual(told[-1], "  B[0] holds GARBAGE GARBAGE")
        # Without the new image the copy in T is the same as slot B, and it does no harm.
        with self.assertRaises(Mismatch):
            replay(OLD_COPY.replace("  new image in B\n", "").splitlines(), [])

    def test_what_can_follow_a_boot_with_trials(self) -> None:
        """A new image can stand before ask() and before confirm(). On trial it is refused,
        although the rest of the run would come true. That holds for ask() and confirm()
        after the same boot() as well."""
        line = "  new image in B\n"
        told = "image-lost after 1 power cut and 5 power-ons"
        self.assertEqual(replay(OLD_COPY_AFTER_A_TRIAL.splitlines(), []), told)
        idle, tried = "  boot returns NOTHING_TO_DO\n", "  boot returns ON_TRIAL\n"
        ask, answer = "  ask returns ASKED\n", "  confirm returns NO_TRIAL\n"
        confirm = "  read 3 of confirm, G[1][1], shows GARBAGE\n" + answer
        for old, new in ((ask, line + ask), (line, line + confirm)):
            with self.subTest(old=old, new=new):
                altered = OLD_COPY_AFTER_A_TRIAL.replace(old, new)
                self.assertEqual(replay(altered.splitlines(), []), told)
        for old, new in (
            (line, ""),
            (idle + line, line + idle),
            (line, confirm + line),
            (tried, tried + line),
            (ask, ask + answer),
        ):
            with self.subTest(old=old, new=new), self.assertRaises(Mismatch):
                replay(OLD_COPY_AFTER_A_TRIAL.replace(old, new).splitlines(), [])

    def test_an_image_with_a_shaky_unit_is_not_complete(self) -> None:
        result = replay(SHAKY_COPY.splitlines(), [])
        self.assertEqual(result, "image-lost after 2 power cuts and 3 power-ons")

    def test_where_a_new_image_can_stand(self) -> None:
        line, ask = "  new image in B\n", "  ask returns ASKED\n"
        replay(EXAMPLE.replace(ask, line + ask).splitlines(), [])
        for old, new in (
            ("  boot returns", line + "  boot returns"),
            ("leaves ONES\n", "leaves ONES\n" + line),
            (ask, line + line + ask),
            (ask, ask + line),
            (ask, "  new image in A\n" + ask),
        ):
            with self.subTest(old=old, new=new), self.assertRaises(Mismatch):
                replay(EXAMPLE.replace(old, new).splitlines(), [])
        with self.assertRaises(Mismatch):  # one of the images has just been lost
            replay(OLD_COPY.replace("  lost", line + "  lost").splitlines(), [])
        swap = TwoLogs(1, 2)
        flash = ScriptedFlash(swap, C3)
        images = Images(flash, swap)
        flash.erase("A[0]")
        with self.assertRaises(Mismatch):
            images.replace_b()

    def test_cuts_before_and_after_a_step(self) -> None:
        """An erase that was completed before the cut leaves units that can be used."""
        cut = "  boot is cut during step 5"
        more = "  boot is cut before step 5, program M[0] ZEROS\npower on\n"
        more += "  boot is cut after step 1, erase T\npower on\n"
        replay(EXAMPLE.replace(cut, more + cut).splitlines(), [])
        ask = "  ask returns ASKED\n"
        more = "  ask is cut after step 1, erase M\npower on\n  boot returns NOTHING_TO_DO\n"
        replay(EXAMPLE.replace(ask, more + ask).splitlines(), [])

    def test_a_unit_of_an_image_has_its_place_in_the_image(self) -> None:
        """Nothing else is wrong with these files, since the next boot erases T again."""
        cut = "  boot is cut during step 5"
        more = "  boot is cut during step 1, erase T, leaves ONES {} ONES\npower on\n"
        for content in "X[0][0]", "Y[0][2]":
            replay(EXAMPLE.replace(cut, more.format(content) + cut).splitlines(), [])
        for content in "X[1][0]", "Y[0][3]", "X[256][0]":
            with self.subTest(content=content), self.assertRaises(Mismatch):
                replay(EXAMPLE.replace(cut, more.format(content) + cut).splitlines(), [])

    def test_an_altered_run_is_refused(self) -> None:
        last = "  boot starts step 5, program M[0] ZEROS, not allowed\n"
        changes = [
            ("leaves ONES", "leaves GARBAGE"),
            ("leaves ONES", "leaves ONES ONES"),
            ("leaves ONES", "leaves 4"),
            ("leaves ONES", "leaves 4294967295"),
            ("leaves ONES", "leaves X[1][0]"),
            ("leaves ONES", "leaves Y[0][3]"),
            ("leaves ONES", "leaves"),
            ("leaves ONES\n", "leaves ONES\n  ask returns ALREADY_DUE\n"),
            ("is cut during step 5", "is cut during step 4"),
            ("M[0] ZEROS, leaves", "M[1] ZEROS, leaves"),
            ("ask returns ASKED", "ask returns ALREADY_DUE"),
            ("  ask returns ASKED\n", ""),
            ("  ask returns ASKED\n", "  ask returns ASKED\n  ask returns ASKED\n"),
            ("  boot returns NOTHING_TO_DO\n", ""),
            ("  boot returns", "  read 1 of boot, F[0], shows ONES\n  boot returns"),
            (last, "  boot returns SWAPPED\n"),
            (last, last + "power on\n" + last),
            (last, last.replace("starts", "goes on after")[:-1] + ", leaves ONES\n"),
            ("failure forbidden-step", "failure wrong-order"),
            ("contract C2", "contract C1"),
            ("contract C2", "contract C3"),
            ("layout L1", "layout L2"),
            ("layout L1", "layout L2\nlayout L1"),
            ("U 3", "U 2"),
            ("n 1", "n +1"),
            ("n 1", "n 01"),
            ("n 1", "n \N{ARABIC-INDIC DIGIT ONE}"),
            ("n 1", "n \N{SUPERSCRIPT ONE}"),
            ("step 5", "step 05"),
        ]
        for old, new in changes:
            with self.subTest(old=old, new=new):
                self.assertIn(old, EXAMPLE)
                with self.assertRaises(Mismatch):
                    replay(EXAMPLE.replace(old, new).splitlines(), [])

    def test_a_run_without_a_failure_is_refused(self) -> None:
        head = EXAMPLE[: EXAMPLE.index("power on")]
        for failure, rest in [
            ("", "power on\n  boot returns NOTHING_TO_DO\n"),
            ("cut", "power on\n  boot is cut before step 1, erase T\n"),
            ("", ""),
        ]:
            text = head.replace("failure forbidden-step", f"failure {failure}") + rest
            with self.subTest(failure=failure), self.assertRaises(Mismatch):
                replay(text.splitlines(), [])

    def test_reads_and_lost_sectors_must_be_right(self) -> None:
        run = shortest_run(RotatingRecords(1, 1), C3, LOST)
        assert run
        lines = write_run(run)
        reads = [i for i, line in enumerate(lines) if line.startswith("  read ")]
        altered = [lines[:i] + lines[i + 1 :] for i in reads] + [[*lines[:-1], "  lost A[1]"]]
        altered.append([*lines[:-1], "power on", "  boot returns NOTHING_TO_DO", lines[-1]])
        self.assertGreater(len(altered), 5)
        for changed in altered:
            with self.assertRaises(Mismatch):
                replay(changed, [])

    def test_the_files_of_the_repository(self) -> None:
        folder = Path(__file__).resolve().parent.parent / "counterexamples"
        for file in sorted(folder.glob("*.txt")):
            with self.subTest(file=file.name):
                replay(file.read_text(encoding="utf-8").splitlines(), [])


class UpdatesTest(unittest.TestCase):
    def after(self, now: Situation, versions: tuple[int, int]) -> set[object]:
        """What a power-on without a cut can leave, when the lowest version is 2."""
        device = updates.Device(now, versions, lowest=2, kept=2)
        ways = updates.power_on(device, updates.RIGHT)
        return {left if isinstance(left, str) else left[:2] for is_cut, left in ways if not is_cut}

    def test_what_goes_wrong_with_each_way_to_use_the_number(self) -> None:
        found = [outcome[1:] for outcome in updates.examine_all()]
        self.assertEqual(found, [(None, None), (0, None), (None, 0), (1, None), (None, 0)])

    def test_new_images_of_every_version(self) -> None:
        """Image X is in slot A and has version 2. When nothing is on trial, Y can get
        any version, and the application asks for a trial of it or not."""
        idle, asked, on_trial = (Situation("XY", phase) for phase in ("idle", "asked", "on trial"))
        expected = {(now, (2, v)) for now in (idle, asked) for v in (1, 2, 3)}
        self.assertEqual(self.after(idle, (2, 1)), expected)
        # On trial Y does nothing, or it confirms itself. Then slot B is free for the next image.
        confirmed = [Situation("YX", phase) for phase in ("idle", "asked")]
        free = {(now, (v, 3)) for now in confirmed for v in (1, 2, 3)} | {(confirmed[0], (2, 3))}
        self.assertEqual(self.after(asked, (2, 3)), {(on_trial, (2, 3))} | free)
        # If Y is older, it does not run at all.
        self.assertEqual(self.after(asked, (2, 1)), {(on_trial, (2, 1))})
        # After the way back slot B is free again.
        self.assertEqual(self.after(on_trial, (2, 3)), expected)


class CommandTest(unittest.TestCase):
    def call(self, *arguments: object) -> tuple[int, str]:
        with redirect_stdout(io.StringIO()) as printed:
            code = command_line.main([str(argument) for argument in arguments])
        return code, printed.getvalue()

    def test_explore_and_replay(self) -> None:
        with tempfile.TemporaryDirectory() as name:
            results, runs = Path(name, "results.json"), Path(name, "runs")
            code, table = self.call("explore", "--quick", "--json", results, "--runs", runs)
            self.assertEqual(code, 0)
            self.assertIn("L3 under C2  1   4       103,853  holds       -     -     -", table)
            self.assertIn("  raise it to the image that is kept             nothing\n", table)
            cases = json.loads(results.read_text(encoding="utf-8"))["cases"]
            self.assertEqual({tuple(case) for case in cases}, {Case._fields})
            files = sorted(runs.iterdir())
            self.assertEqual((len(cases), len(files)), (27, 7))
            code, printed = self.call("replay", *files)
            self.assertEqual((code, len(printed.splitlines())), (0, 7))
            text = files[0].read_text(encoding="utf-8")
            files[0].write_text(text.replace("leaves ONES", "leaves ZEROS"), encoding="utf-8")
            self.assertEqual(self.call("replay", "--steps", *files)[0], 1)

    def test_only_a_line_feed_ends_a_line(self) -> None:
        ends = {" \t\r\n": 0, "\r": 1, "\v": 1, "\f": 1, "\x1c": 1, "\x85": 1, "\u2028": 1}
        with tempfile.TemporaryDirectory() as name:
            file = Path(name, "run.txt")
            for end, code in ends.items():
                with self.subTest(end=end):
                    file.write_bytes(EXAMPLE.replace("power on\n", f"power on{end}").encode())
                    self.assertEqual(self.call("replay", file)[0], code)

    def test_a_file_that_cannot_be_read_does_not_stop_the_others(self) -> None:
        long = EXAMPLE.replace("n 1\n", f"n {5000 * '1'}\n")
        with tempfile.TemporaryDirectory() as name:
            files = [Path(name, file) for file in ("bytes.txt", "long.txt", "example.txt")]
            for file, content in zip(files, (b"\xff", long.encode(), EXAMPLE.encode())):
                file.write_bytes(content)
            code, printed = self.call("replay", *files)
        come_true = ["does not come true" not in line for line in printed.splitlines()]
        self.assertEqual((code, come_true), (1, [False, False, True]))

    def test_an_unexpected_verdict_gives_exit_code_1(self) -> None:
        expected = mock.patch.object(command_line, "EXPECTED_TO_HOLD", {("L1", "C2")})
        with expected, mock.patch.dict(SIZES, L2=[], L3=[], Trial=[]):
            code, printed = self.call("explore", "--quick")
        self.assertEqual(code, 1)
        self.assertIn("NOT EXPECTED: L1 under C1 holds", printed)
        self.assertIn("NOT EXPECTED: L1 under C2 is broken", printed)


if __name__ == "__main__":
    unittest.main()
