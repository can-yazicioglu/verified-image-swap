#!/usr/bin/env python3
"""Compares the two searches with each other and with the theorems, and looks after the files that are
made from `results/`: the summary and the pages docs/results.md and docs/faults.md.

    tools/report.py            compares, and fails if one of these files is not up to date
    tools/report.py --write    compares, and writes these files
"""
import json
import re
import sys
import tomllib
from pathlib import Path

from proofs import NAMES, proved

ROOT = Path(__file__).resolve().parent.parent
FAILURES = "forbidden_step", "wrong_order", "image_lost"


def result(name: str):
    return json.loads((ROOT / "results" / f"{name}.json").read_text())


def compare(ours: dict, others: dict) -> None:
    """Both searches have to go through the same cases and to find the same in each."""
    fields = "layout", "contract", "n", "U", "verdict", "power_on_states", *FAILURES
    found, other = ({tuple(case[f] for f in fields) for case in one["cases"]} for one in (ours, others))
    if found != other:
        sys.exit("\n".join(f"only one of the searches finds {case}" for case in found ^ other))
    if ours["lowest_version"] != others["lowest_version"]:
        sys.exit("the two searches do not find the same for the lowest version")


def compare_with_proofs(cases: list[dict]) -> None:
    """What is proved has to hold in both searches, and what holds there has to be proved."""
    for case in cases:
        is_proved = (case["layout"], case["contract"]) in proved()
        if is_proved != (case["verdict"] == "holds"):
            sys.exit(f"{case} is {'' if is_proved else 'not '}covered by the theorems")


def compare_with_list() -> None:
    """The results have to be about all faults of the list, and about no others."""
    planted = tomllib.loads((ROOT / "faults" / "faults.toml").read_text())
    tried = result("faults")
    for listed, rows in (planted["fault"], tried["faults"]), (planted["check"], tried["checks"]):
        if [fault["name"] for fault in listed] != [row["name"] for row in rows]:
            sys.exit("results/faults.json has other faults than faults/faults.toml, see `make results`.")
        if other := [row["name"] for row in rows if not row["as_expected"]]:
            sys.exit(f"results/faults.json says that this went in another way than expected: {other}")


def summary() -> dict:
    """The numbers that the README and the figure use."""
    found, faults, proofs = result("cuts"), result("faults"), result("proofs")
    cases, model = found["cases"], result("model")
    compare(found, model)
    versions = [{"layout": "Floor", **version} for version in found["lowest_version"]]
    compare_with_proofs(cases + versions)
    broken = {}
    for case in cases:
        if case["verdict"] == "broken":
            cuts = {name: case[name] for name in FAILURES}
            cell = f"{case['layout']} under {case['contract']}"
            if broken.setdefault(cell, cuts) != cuts:
                sys.exit(f"{cell}: the number of cuts depends on the size")
    largest = max(cases, key=lambda case: case["power_on_states"] or 0)
    for layouts in (size := result("size")).values():
        for parts in layouts.values():
            parts["together"] = sum(parts.values())
    return {
        "cases": len(cases),
        "most_states": largest["power_on_states"],
        "runs_for_them": largest["runs"],
        "runs_with_a_cut": largest["cut_runs"],
        "cuts_until_failure": broken,
        "ways_to_use_the_lowest_version": {
            row["order"]: {name: row[name] for name in ("nothing_may_run", "an_older_one_runs")}
            for row in model["orders"]
        },
        "verified": proofs["verified"],
        "errors": proofs["errors"],
        "faults": {key: value for key, value in faults.items() if isinstance(value, int)},
        "lines": result("lines"),
        "size": size,
        "core": result("core"),
    }


def filled(template: str, values: dict[str, str]) -> str:
    text = (ROOT / "tools" / template).read_text()
    for name, value in values.items():
        assert "{" + name + "}" in text, f"{template} has no place for {name}"
        text = text.replace("{" + name + "}", value)
    return text


def counted(number: int | None) -> str:
    return "not counted" if number is None else f"{number:,}"


def cuts_in_words(cuts: int | None) -> str:
    return "never" if cuts is None else f"{cuts} cut{'s' * (cuts != 1)}"


def held() -> list[str]:
    """A row for each size of a layout, with the searches under C1 and C2 that have found nothing
    wrong."""
    rows: dict[tuple, dict[str, str]] = {}
    for case in result("cuts")["cases"]:
        size = case["layout"], case["n"], case["U"]
        if case["verdict"] == "holds":
            cells = f"{case['power_on_states']:,} | {case['runs']:,}"
            rows.setdefault(size, {"C1": "breaks | breaks", "C2": "breaks | breaks"})[case["contract"]] = cells
    return [
        f"| {layout}, {n}\u00a0×\u00a0{units} | {cells['C1']} | {cells['C2']} |"
        for (layout, n, units), cells in sorted(rows.items())
    ]


def costs() -> dict[str, str]:
    """What stands in results/cost.txt. The data sectors cost the same in all layouts."""
    text = (ROOT / "results" / "cost.txt").read_text()
    sectors, units = re.search(r"for images of (\d+) sectors, (\d+) units in each", text).groups()
    layout, rows, data = "", [], {}
    what = "one update|a boot after a cut|if it goes back"
    row = rf"^(L\d|Trial)? +({what}) +(\S+) +(\S+) +(\S+) +(\S+)$"
    for name, what, *for_data, erases, programs in re.findall(row, text, re.M):
        layout = name or layout
        assert data.setdefault(what, for_data) == for_data, "the layouts differ in the data sectors"
        rows.append(f"| {layout}, {what} | {erases} | {programs} |")
    assert len(rows) == 2 * len([*NAMES, "Trial"]) + 1, "the table of the prices has changed"
    return {
        "COST": "\n".join(rows),
        "COST_SECTORS": sectors,
        "COST_UNITS": units,
        "UPDATE_ERASES": data["one update"][0],
        "UPDATE_PROGRAMS": data["one update"][1],
        "AFTER_ERASES": data["a boot after a cut"][0],
        "AFTER_PROGRAMS": data["a boot after a cut"][1],
        "BACK_ERASES": data["if it goes back"][0],
        "BACK_PROGRAMS": data["if it goes back"][1],
        "COST_NOTES": text[text.index("The cut comes at") :].strip(),
    }


def sizes(targets: dict[str, dict]) -> list[str]:
    """Three rows for each target: the code of a boot, the routines of the compiler, and the sum."""
    names = {"riscv32imc-unknown-none-elf": "RISC-V", "thumbv6m-none-eabi": "Thumb"}
    return [
        f"| {names[target]}, {words} | "
        + " | ".join(f"{size[part]:,}" for size in layouts.values()) + " |"
        for target, layouts in targets.items()
        for part, words in (("swap", "code"), ("helpers", "added"), ("together", "sum"))
    ]


def results_page(numbers: dict) -> str:
    return filled("results.md.in", {
        "HELD": "\n".join(held()),
        "BROKEN": "\n".join(
            f"| {cell} | "
            + " | ".join("never" if cuts[f] is None else str(cuts[f]) for f in FAILURES) + " |"
            for cell, cuts in numbers["cuts_until_failure"].items()
        ),
        "VERSIONS": "\n".join(
            f"| {row['contract']} | {row['U']} | {counted(row['power_on_states'])} | "
            f"{counted(row['cuts'])} | {cuts_in_words(row['goes_down'])} |"
            for row in result("cuts")["lowest_version"]
        ),
        "ORDERS": "\n".join(
            f"| {way[0].upper()}{way[1:]} | {cuts_in_words(cuts['nothing_may_run'])} "
            f"| {cuts_in_words(cuts['an_older_one_runs'])} |"
            for way, cuts in numbers["ways_to_use_the_lowest_version"].items()
        ),
        "SIZES": "\n".join(sizes(numbers["size"])),
        **costs(),
        "CUT_RUNS": f"{numbers['runs_with_a_cut']:,}",
        "CASES": str(numbers["cases"]),
        "CORE_CASES": str(result("core")["cases"]),
        "CORE_POWER_ONS": f"{result('core')['power_ons']:,}",
        "CORE_CYCLES": f"{result('core')['clock_cycles']:,}",
        "VERIFIED": str(numbers["verified"]),
        "ERRORS": str(numbers["errors"]),
        **{key.upper(): f"{value:,}" for key, value in numbers["lines"].items()},
    })


def faults_page() -> str:
    found = result("faults")
    in_code, in_statements, by_test = [], [], {}
    for row in found["faults"]:
        refused = row["refused_in"] or f"nothing. {row['why_accepted']}"
        if row["cuts"] == "same code":
            in_statements.append(f"| {row['name']} | {refused} |")
        else:
            in_code.append(f"| {row['name']} | {row['first_wrong'] or 'nothing. ' + row['why']} | {refused} |")
        if row["test"]:
            by_test.setdefault(row["test"], []).append(row["name"])
    return filled("faults.md.in", {
        "PLANTED": str(found["planted"]),
        "IN_THE_CHECKS": str(found["in_the_checks"]),
        "MISSED": str(found["found_by_other_tests"]),
        "IN_THE_COMPILED_CODE": str(found["in_the_compiled_code"]),
        "IN_CODE": "\n".join(in_code),
        "IN_STATEMENTS_COUNT": str(len(in_statements)),
        "IN_STATEMENTS": "\n".join(in_statements),
        "TESTS": "\n".join(
            f"- `{test}`:" + "".join(f"\n  - {name}" for name in names)
            for test, names in by_test.items()
        ),
        "CHECKS": "\n".join(f"| {row['name']} | `{row['check']}` |" for row in found["checks"]),
    })


def main() -> None:
    if "--write" not in sys.argv:
        compare_with_list()
    numbers = summary()
    files = {
        ROOT / "results" / "summary.json": json.dumps(numbers, indent=2) + "\n",
        ROOT / "docs" / "results.md": results_page(numbers),
        ROOT / "docs" / "faults.md": faults_page(),
    }
    for path, text in files.items():
        if "--write" in sys.argv:
            path.write_text(text)
        elif path.read_text() != text:
            sys.exit(f"{path.relative_to(ROOT)} is not up to date, see `make results`.")
    print(f"Both searches find the same in all {numbers['cases']} cases.")


if __name__ == "__main__":
    main()
