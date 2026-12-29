#!/usr/bin/env python3
"""Runs the proofs, and looks at which functions Verus has accepted.

    tools/proofs.py            compares them with results/proofs.json
    tools/proofs.py --write    writes this file

So a proof cannot drop out unnoticed, for example with a module that is not part of the crate any
more. VERUS=/path/to/verus takes the place of the pinned download.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULT = ROOT / "results" / "proofs.json"
NAMES = {"FlagAndMarks": "L1", "RotatingRecords": "L2", "TwoLogs": "L3"}
CONTRACTS = {"contract is ZeroRetry": {"C1"}, "true": {"C1", "C2"}}
ANY_CODE = "unsteady::no_code_survives_unsteady_reads"

# --no-cheating refuses assume, admit and bodies that are not checked everywhere but in code that is
# marked as trusted, and --no-external-by-default does not leave out code that stands outside of
# `verus! { ... }`. Notes on triggers that Verus has chosen by itself, and on functions that take a
# while, are not shown.
OPTIONS = ["--crate-type", "lib", "--no-cheating", "--no-external-by-default"]
OPTIONS += ["--triggers-mode", "silent", "--no-report-long-running"]


def verus() -> str:
    if "VERUS" in os.environ:
        return os.environ["VERUS"]
    get = subprocess.run([ROOT / "tools" / "get-verus.sh"], stdout=subprocess.PIPE, text=True)
    if get.returncode:
        sys.exit(get.returncode)  # the script has said why
    return get.stdout.strip()


def proved() -> set[tuple[str, str]]:
    """The layouts and contracts of the theorems, from their table in `src/theorems.rs`. The theorems
    about trials and the lowest version hold under both contracts, because they do not ask for one."""
    text = (ROOT / "src" / "trial_theorems.rs").read_text()
    for name in "one_trial", "any_trials", "any_updates", "whatever_is_written":
        head = re.search(rf"pub fn {name}<.*?\n\{{", text, re.S)
        assert head and "contract" not in head[0], f"{name} depends on the contract"
    text = (ROOT / "src" / "theorems.rs").read_text()
    table = text[text.index("fn holds_under") : text.index("fn price")]
    rows = re.findall(r"Layout::(\w+) \{ \.\. \} => (.*),", table)
    assert [name for name, _ in rows] == list(NAMES), "the table of the theorems has changed"
    found = {(NAMES[name], contract) for name, words in rows for contract in CONTRACTS[words]}
    return found | {(name, contract) for name in ("Trial", "Floor") for contract in CONTRACTS["true"]}


def in_words() -> str:
    """The same as a list, for example `L2 under C1 and C2`."""
    contracts: dict[str, list[str]] = {}
    for layout, contract in sorted(proved(), key=lambda pair: (pair[0] == "Floor", pair)):
        contracts.setdefault(layout, []).append(contract)
    return ", ".join(f"{layout} under {' and '.join(names)}" for layout, names in contracts.items())


def main() -> None:
    command = [verus(), *OPTIONS, "--output-json", "--time-expanded", "src/lib.rs"]
    print(" ".join([Path(command[0]).name, *OPTIONS, "src/lib.rs"]))
    print("This takes less than a minute.", flush=True)
    run = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, text=True)
    if run.returncode:
        sys.exit("Verus does not accept the proofs.")
    report = json.loads(run.stdout)
    result, times = report["verification-results"], report["times-ms"]
    if not (result["success"] and result["is-verifying-entire-crate"]):
        sys.exit("Verus has not looked at the whole crate.")
    names = [f for m in times["smt"]["smt-run-module-times"] for f in m["function-breakdown"]]
    found = {
        "verus": report["verus"]["version"],
        "verified": result["verified"],
        "errors": result["errors"],
        "functions": sorted(f["function"].removeprefix("lib::") for f in names),
    }
    print(f"{found['verified']} verified, {found['errors']} errors, {times['total'] / 1000:.0f} s")
    if "--write" in sys.argv:
        RESULT.write_text(json.dumps(found, indent=2) + "\n")
    elif found != (known := json.loads(RESULT.read_text())):
        keys = [key for key in ("verus", "verified", "errors") if found[key] != known[key]]
        other = [f"{key}: {found[key]}, not {known[key]}" for key in keys]
        other += sorted(set(found["functions"]) ^ set(known["functions"]))
        sys.exit("\n".join(["This is not what results/proofs.json says, see `make results`.", *other]))
    print(f"Proved for any size and any finite number of cuts: {in_words()}.")
    assert ANY_CODE in found["functions"], f"Verus has not looked at {ANY_CODE}"
    print("Proved for any code that goes by nothing but the flash: with unsteady reads none survives")
    print("every number of cuts.")


if __name__ == "__main__":
    main()
