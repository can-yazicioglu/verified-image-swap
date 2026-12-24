"""Tests of the flash, the contracts, the counting, the runs and the replay."""

from __future__ import annotations

import io
import json
import random
import re
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from . import __main__ as command_line
from . import wrong_layouts as wrong
from .calls import with_every_choice
from .flash import CONTRACTS, GARBAGE, ONES, SHAKY, ZEROS, Content, PowerCuts, Unit
from .graph import (
    EVERY_KIND,
    FORBIDDEN,
    LOST,
    ORDER,
    POWER_ON,
    REFUSED,
    UNTRUE,
    Cell,
    Event,
    Failure,
)
from .layouts import LAYOUTS, SIZES, FlagAndMarks, RotatingRecords, Swap, TwoLogs
from .replay import Images, Mismatch, ScriptedFlash, replay
from .runs import write_run
from .search import Case, Run, count_states, examine, explore, refuse_overlap, shortest_run

C1, C2, C3 = CONTRACTS.values()

# The cuts and the power-ons until forbidden-step, wrong-order and image-lost.
Fails = tuple["tuple[int, int] | None", ...]
L1_FAILS: Fails = ((1, 2), (1, 3), (1, 4))
L2_FAILS: Fails = (None, (1, 3), (1, 3))
L3_FAILS: Fails = (None, (1, 3), (2, 3))
# For each layout and U with n = 1: the number of states under C1, C2 and C3, or
# how the case fails.
RESULTS: dict[tuple[str, int], tuple[int | Fails, ...]] = {
    ("L1", 3): (1_900, L1_FAILS, L1_FAILS),
    ("L2", 1): (492, 492, L2_FAILS),
    ("L2", 2): (8_339, 8_339, L2_FAILS),
    ("L3", 4): (99_077, 99_077, L3_FAILS),
    ("L3", 2): (16_667, 16_667, L3_FAILS),
    ("L3", 3): (44_955, 44_955, L3_FAILS),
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


def sector(*units: tuple[Content, bool]) -> tuple[Unit, ...]:
    return tuple(Unit(content, started) for content, started in units)


class FlashTest(unittest.TestCase):
    half_written = sector(("X[0][0]", True), (ONES, False), (ONES, False))

    def test_a_cut_step_on_data(self) -> None:
        cuts = PowerCuts(C2, FlagAndMarks(1, 3).marks())
        all_ones, all_garbage = sector(*[(ONES, True)] * 3), sector(*[(GARBAGE, True)] * 3)
        kept = sector(("X[0][0]", True), (ONES, True), (ONES, True))
        self.assertEqual(cuts.during_erase("T", self.half_written), [all_ones, all_garbage, kept])
        torn = cuts.during_program("T", self.half_written, 1, "X[0][1]")
        self.assertEqual([units[1].content for units in torn], [ONES, GARBAGE, "X[0][1]"])
        for units in torn:
            self.assertTrue(units[1].started)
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
                self.assertTrue(all(unit.started for units in torn for unit in units))
                fresh = sector(*[(ONES, False)] * swap.units)
                torn = cuts.during_program(name, fresh, unit, value)
                self.assertEqual({units[unit] for units in torn}, {(c, True) for c in left})

    def test_only_c3_makes_units_shaky(self) -> None:
        for contract in (C1, C2, C3):
            cuts = PowerCuts(contract, FlagAndMarks(1, 3).marks())
            torn = cuts.during_erase("M", self.half_written)
            torn += cuts.during_program("T", self.half_written, 1, ZEROS)
            shaky = [any(unit.content == SHAKY for unit in units) for units in torn]
            self.assertEqual(set(shaky), {contract is C3})

    def test_when_a_program_step_may_start(self) -> None:
        for contract in (C1, C2, C3):
            for value in (ZEROS, 5):
                self.assertTrue(contract.allows(Unit(ONES, False), value))
                self.assertFalse(contract.allows(Unit(GARBAGE, True), value))
                self.assertFalse(contract.allows(Unit(ZEROS, True), value))
            self.assertFalse(contract.allows(Unit(ONES, True), 5))
            self.assertEqual(contract.allows(Unit(ONES, True), ZEROS), contract is C1)
            with self.assertRaises(Mismatch):  # a replay must not do such a step silently
                ScriptedFlash(FlagAndMarks(1, 3), contract).program("M", 0, ZEROS)


class SearchTest(unittest.TestCase):
    def test_two_swaps_without_cuts_at_every_size(self) -> None:
        for swap in (LAYOUTS[layout](*size) for layout in SIZES for size in SIZES[layout]):
            flash = ScriptedFlash(swap, C2)
            images = Images(flash, swap)
            swap.format(flash)
            for order in ("YX", "XY"):
                with self.subTest(layout=swap.name, n=swap.n, U=swap.units, order=order):
                    flash.begin([])
                    self.assertEqual((swap.boot(flash), flash.steps), ("NOTHING_TO_DO", 0))
                    self.assertEqual((swap.ask(flash), swap.ask(flash)), ("ASKED", "ALREADY_DUE"))
                    self.assertEqual((swap.boot(flash), images.order()), ("SWAPPED", order))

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

    def test_layouts_that_are_known_to_be_wrong(self) -> None:
        cases: list[tuple[Swap, str, int]] = [
            (wrong.NoFlag(1, 3), LOST, 1),
            (wrong.FlagAlwaysErased(1, 3), LOST, 2),
            (wrong.TwoRecordsWithPrevious(1, 1), LOST, 1),
            (wrong.TwoRecordsWithoutNext(1, 1), LOST, 1),
            (wrong.SameLogAgain(1, 2), FORBIDDEN, 1),
        ]
        for swap, kind, fewest in cases:
            with self.subTest(layout=type(swap).__name__):
                contract = C1 if swap.name == "L1" else C2
                failure, cuts, _ = explore(Cell(swap, contract), EVERY_KIND)
                self.assertEqual((failure and failure.kind, cuts), (kind, fewest))
                run = shortest_run(swap, contract, kind)
                assert run
                self.assertTrue(replay(write_run(run), [], swap).startswith(kind))
        # Under C1 a mark that still reads ONES may be written again.
        self.assertIsNone(explore(Cell(wrong.SameLogAgain(1, 2), C1), EVERY_KIND)[0])

    def test_the_last_mark_does_not_save_l1(self) -> None:
        for n in (1, 2):
            swap = wrong.LastMarkCounts(n, 3 * n)
            self.assertEqual(examine(swap, C1).verdict, "holds")
            self.assertEqual(examine(swap, C2)[4:], ("broken", None, 1, 1, 2))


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
        choice, written = random.Random(1), list[str]()
        l1, l2, l3 = FlagAndMarks(1, 3), RotatingRecords(1, 1), TwoLogs(1, 2)
        for swap, contract in 25 * [(l1, C2), (l1, C3), (l2, C3), (l3, C3)]:
            run = random_run(Cell(swap, contract, carry_on=True, grouped=False), choice)
            if run.failure.kind not in (REFUSED, UNTRUE):  # section 7 has no file for them
                lines = write_run(run)
                self.assertTrue(replay(lines, []).startswith(run.failure.kind), lines)
                written += lines
        for pattern in (r"read \d+ of boot, T\[\d\], shows", "goes on after", "is cut after"):
            self.assertTrue(any(re.search(pattern, line) for line in written), pattern)

    def test_the_example_of_the_specification(self) -> None:
        told: list[str] = []
        result = replay(EXAMPLE.splitlines(), told)
        self.assertEqual(result, "forbidden-step after 1 power cut and 3 power-ons")
        self.assertEqual(told[-1], "    step 5, program M[0] ZEROS, not allowed")

    def test_cuts_before_and_after_a_step(self) -> None:
        """An erase that was completed before the cut leaves units that can be used."""
        cut = "  boot is cut during step 5"
        more = "  boot is cut before step 5, program M[0] ZEROS\npower on\n"
        more += "  boot is cut after step 1, erase T\npower on\n"
        replay(EXAMPLE.replace(cut, more + cut).splitlines(), [])
        ask = "  ask returns ASKED\n"
        more = "  ask is cut after step 1, erase M\npower on\n  boot returns NOTHING_TO_DO\n"
        replay(EXAMPLE.replace(ask, more + ask).splitlines(), [])

    def test_an_altered_run_is_refused(self) -> None:
        last = "  boot starts step 5, program M[0] ZEROS, not allowed\n"
        changes = [
            ("leaves ONES", "leaves GARBAGE"),
            ("leaves ONES", "leaves ONES ONES"),
            ("leaves ONES", "leaves 4"),
            ("leaves ONES", "leaves 4294967295"),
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

    def test_reads_and_lost_sectors_must_be_right(self) -> None:
        run = shortest_run(TwoLogs(1, 2), C3, LOST)
        assert run
        lines = write_run(run)
        reads = [i for i, line in enumerate(lines) if line.startswith("  read ")]
        altered = [lines[:i] + lines[i + 1 :] for i in reads] + [[*lines[:-1], "  lost A[1]"]]
        self.assertGreater(len(altered), 5)
        for changed in altered:
            with self.assertRaises(Mismatch):
                replay(changed, [])

    def test_the_files_of_the_repository(self) -> None:
        folder = Path(__file__).resolve().parent.parent / "counterexamples"
        for file in sorted(folder.glob("*.txt")):
            with self.subTest(file=file.name):
                replay(file.read_text(encoding="utf-8").splitlines(), [])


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
            self.assertIn("L3 under C2  1   4        99,077  holds       -     -     -", table)
            cases = json.loads(results.read_text(encoding="utf-8"))["cases"]
            self.assertEqual({tuple(case) for case in cases}, {Case._fields})
            files = sorted(runs.iterdir())
            self.assertEqual((len(cases), len(files)), (18, 6))
            code, printed = self.call("replay", *files)
            self.assertEqual((code, len(printed.splitlines())), (0, 6))
            text = files[0].read_text(encoding="utf-8")
            files[0].write_text(text.replace("leaves ONES", "leaves ZEROS"), encoding="utf-8")
            self.assertEqual(self.call("replay", "--steps", *files)[0], 1)

    def test_an_unexpected_verdict_gives_exit_code_1(self) -> None:
        expected = mock.patch.object(command_line, "EXPECTED_TO_HOLD", {("L1", "C2")})
        with expected, mock.patch.dict(SIZES, L2=[], L3=[]):
            code, printed = self.call("explore", "--quick")
        self.assertEqual(code, 1)
        self.assertIn("NOT EXPECTED: L1 under C1 holds", printed)
        self.assertIn("NOT EXPECTED: L1 under C2 is broken", printed)


if __name__ == "__main__":
    unittest.main()
