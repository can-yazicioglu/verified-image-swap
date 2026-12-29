"""The command line. See the package for the commands."""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import NamedTuple

from . import floor, updates
from .flash import CONTRACTS
from .graph import FORBIDDEN, LOST
from .layouts import LAYOUTS, SIZES
from .replay import Mismatch, replay
from .runs import cuts_in_words, write_run
from .search import Case, examine, shortest_run

EXPECTED_TO_HOLD = {("L1", "C1")} | {
    (layout, contract) for layout in ("L2", "L3", "Trial") for contract in ("C1", "C2")
}

TABLE_HEAD = "layout       n   U        states  verdict  step order  lost"


def table_row(case: Case) -> str:
    states = "-" if case.power_on_states is None else f"{case.power_on_states:,}"
    step, order, lost = ("-" if cuts is None else cuts for cuts in case[-3:])
    return (
        f"{case.layout} under {case.contract} {case.n:2} {case.U:3} {states:>13}  {case.verdict:7}"
        f"{step:>6}{order:>6}{lost:>6}"
    )


def search_cases(quick: bool, json_file: Path | None, folder: Path | None) -> bool:
    """Search all cases. Gives whether every verdict is the expected one."""
    cases = []
    print(TABLE_HEAD)
    for contract in CONTRACTS:
        for layout, sizes in SIZES.items():
            for n, units in sorted(sizes):
                if n == 1 or not quick:
                    cases.append(examine(LAYOUTS[layout](n, units), CONTRACTS[contract]))
                    print(table_row(cases[-1]), flush=True)
    print("\nThe last three columns give the smallest number of cuts until a step is started")
    print("that is not allowed, until the images are in the wrong order, and until one is lost.")
    versions = floor.examine_all()
    print("\nThe lowest version, read and raised at any power-on:")
    print("contract  U  verdict  power-on states  goes down")
    for found in versions:
        states = f"{found.power_on_states or 0:15,}" if found.verdict == "holds" else f"{'':15}"
        goes_down = cuts_in_words(found.goes_down)
        print(f"{found.contract:8}  {found.U}  {found.verdict:7}  {states}  {goes_down}")
    orders = updates.examine_all()
    print("\nTrials and the lowest version together. The way to use it, and what goes wrong:")
    for order in orders:
        print(f"  {order.order:47}{updates.in_words(order)}")
    if json_file:
        text = as_json(cases=cases, lowest_version=versions, orders=orders)
        json_file.write_text(text, encoding="utf-8")
    if folder:
        write_runs(folder)
    says = {"holds": "holds", "broken": "is broken"}
    unexpected = [
        f"{case.layout} under {case.contract} {says[case.verdict]}"
        for case in cases
        if (case.verdict == "holds") != ((case.layout, case.contract) in EXPECTED_TO_HOLD)
    ]
    unexpected += [
        f"the lowest version under {found.contract} {says[found.verdict]}"
        for found in versions
        if (found.verdict == "holds") != (found.contract != "C3")
    ]
    unexpected += [
        f"to {order.order}"
        for order in orders
        if (order[1:] == (None, None)) != (order.order == updates.RIGHT)
    ]
    for result in unexpected:
        print(f"NOT EXPECTED: {result}")
    return not unexpected


def as_json(**results: Sequence[NamedTuple]) -> str:
    """One line for each result."""
    lists = []
    for name, rows in results.items():
        lines = ",\n".join("  " + json.dumps(row._asdict()) for row in rows)
        lists.append(f'"{name}": [\n{lines}\n]')
    return "{" + ", ".join(lists) + "}\n"


def write_runs(folder: Path) -> None:
    """Write the shortest failing runs, for the first size of each layout."""
    folder.mkdir(parents=True, exist_ok=True)
    for layout, sizes in SIZES.items():
        for contract in CONTRACTS:
            if (layout, contract) not in EXPECTED_TO_HOLD:
                for kind in (FORBIDDEN, LOST):
                    run = shortest_run(LAYOUTS[layout](*sizes[0]), CONTRACTS[contract], kind)
                    if run:
                        text = "\n".join(write_run(run)) + "\n"
                        file = folder / f"{layout}_{contract}_{kind}.txt"
                        file.write_text(text, encoding="utf-8")


def replay_files(files: list[Path], with_steps: bool) -> bool:
    """Repeat written runs. Gives whether all of them come true."""
    all_true = True
    for file in files:
        told: list[str] = []
        try:
            result = replay(file.read_bytes().decode("utf-8").split("\n"), told)
        except (Mismatch, OSError, ValueError) as reason:  # bytes or numbers that cannot be read
            result = f"does not come true, {reason}"
            all_true = False
        print(f"{file}: {result}")
        if with_steps:
            print("\n".join(told))
    return all_true


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="model", description="Search and replay an image swap.")
    commands = parser.add_subparsers(dest="command", required=True)
    searching = commands.add_parser("explore", help="search every sequence of power cuts")
    searching.add_argument("--quick", action="store_true", help="only the sizes with n = 1")
    searching.add_argument("--json", type=Path, metavar="FILE", help="write the results")
    searching.add_argument("--runs", type=Path, metavar="FOLDER", help="write shortest runs")
    repeating = commands.add_parser("replay", help="repeat written runs")
    repeating.add_argument("--steps", action="store_true", help="show every step")
    repeating.add_argument("files", type=Path, nargs="+", metavar="FILE")
    given = parser.parse_args(arguments)
    if given.command == "explore":
        is_right = search_cases(given.quick, given.json, given.runs)
    else:
        is_right = replay_files(given.files, given.steps)
    return 0 if is_right else 1


if __name__ == "__main__":
    sys.exit(main())
