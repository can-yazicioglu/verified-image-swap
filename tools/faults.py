#!/usr/bin/env python3
"""Plants the faults of `faults/faults.toml` one by one in a copy and sees which checks notice.

    tools/faults.py                 all faults
    tools/faults.py --sample        about one for each layer, and most of those in the checks
    tools/faults.py --kind code     only those in code, statements and definitions
    tools/faults.py --kind checks   only those in the checks
    tools/faults.py --only WORDS    the faults whose name contains these words
    tools/faults.py --write         all faults, and writes results/faults.json

Fails if something goes in another way than `faults/faults.toml` expects, or, without --write, than
results/faults.json says.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORK = ROOT / "target" / "faults"
COPY = WORK / "copy"
RESULT = ROOT / "results" / "faults.json"
ENVIRONMENT = {**os.environ, "CARGO_TARGET_DIR": str(WORK / "build"), "PYTHONDONTWRITEBYTECODE": "1"}
FAILURES = {
    "forbidden_step": "a forbidden step",
    "wrong_order": "images in the wrong order",
    "image_lost": "a lost image",
    "goes_down": "a lower version than before",
    "too_high": "a version that is too high",
}


def needs_git() -> None:
    if not (ROOT / ".git").exists():
        sys.exit("This needs a clone made with git, because each fault goes into a copy of its files.")


def fresh_copy() -> None:
    """A copy of everything that git knows, so that nothing else can play a part."""
    shutil.rmtree(COPY, ignore_errors=True)
    names = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT, text=True).split("\0")
    for name in filter(None, names):
        (COPY / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / name, COPY / name)


def plant(fault: dict) -> None:
    path = COPY / fault["file"]
    text = path.read_text()
    if text.count(fault["old"]) != 1:
        sys.exit(f"{fault['name']}: the text to replace is not there exactly once")
    path.write_text(text.replace(fault["old"], fault["new"]))


def proof(verus: str) -> tuple[str, str]:
    """Whether Verus refuses the copy, and in which functions."""
    command = [verus, "--crate-type", "lib", "--no-cheating", "--no-external-by-default"]
    command += ["--triggers-mode", "silent", "--output-json", "--time-expanded", "src/lib.rs"]
    run = subprocess.run(command, cwd=COPY, capture_output=True, text=True)
    if "not allowed with `--no-cheating`" in run.stderr:
        return "refused", "the assumption itself"
    try:
        report = json.loads(run.stdout)
        result = report["verification-results"]
        modules = report["times-ms"]["smt"]["smt-run-module-times"]
    except (json.JSONDecodeError, KeyError):
        sys.exit(f"The copy does not compile:\n{run.stderr}")
    if result["encountered-vir-error"] or not result["is-verifying-entire-crate"]:
        sys.exit(f"The copy was not verified as a whole:\n{run.stderr}")
    if result["success"]:
        return "accepted", ""
    # Verus also reports an error if the solver runs out of resources. This alone refuses nothing.
    errors = [line for line in run.stderr.splitlines() if line.startswith("error: ")]
    reasons = [e for e in errors if "aborting due to" not in e and "resource limit" not in e.lower()]
    if not reasons:
        return "undecided", "the solver gave up"
    failed = [f["function"] for m in modules for f in m["function-breakdown"] if not f["success"]]
    if not failed:
        sys.exit(f"The copy was refused, but no function was:\n{run.stderr}")
    names = sorted({"::".join(name.split("::")[-2:]) for name in failed})
    return "refused", ", ".join(f"`{name}`" for name in names)


def cuts() -> dict[str, dict]:
    """What the power cuts do to the compiled copy, for images of one sector."""
    command = ["cargo", "build", "--quiet", "--locked", "--release", "--package", "power-cuts"]
    build = subprocess.run(command, cwd=COPY, env=ENVIRONMENT, capture_output=True, text=True)
    if build.returncode:
        sys.exit(f"The copy does not compile:\n{build.stderr}")
    found = WORK / "cuts.json"
    found.unlink(missing_ok=True)
    command = [WORK / "build" / "release" / "power-cuts", "explore", "--quick", "--json", found]
    run = subprocess.run(command, cwd=COPY, capture_output=True, text=True, timeout=900)
    if not found.exists():
        sys.exit(f"The search ended without a result:\n{run.stdout}\n{run.stderr}")
    results = json.loads(found.read_text())
    floor = {"layout": "Floor", "other_failure": None}
    cases = results["cases"] + [floor | case for case in results["lowest_version"]]
    return {f"{c['layout']} under {c['contract']}, {c['U']} units": c for c in cases}


def difference(with_fault: dict[str, dict], without: dict[str, dict]) -> tuple[str, str]:
    """Whether a verdict has changed, or something has gone wrong that is wrong on any flash. Gives the
    first case in which this is so."""
    for name, case in with_fault.items():
        has_changed = case["verdict"] != without[name]["verdict"]
        if not has_changed and case["other_failure"] == without[name]["other_failure"]:
            continue
        where = name.split(",")[0]
        if case["verdict"] == "holds":
            return "found", f"{where} seems to hold"
        numbers = [(case[key], words) for key, words in FAILURES.items() if case.get(key) is not None]
        if not has_changed or not numbers:
            return "found", f"{where}: {case['other_failure']}"
        number, words = min(numbers)
        after = f"after {number} cut{'' if number == 1 else 's'}" if number else "without a cut"
        return "found", f"{where}: {words} {after}"
    return "not found", ""


def is_found_by(test: str) -> bool:
    """Whether this test of the compiled copy fails, one of those for what the search does not try."""
    command = ["cargo", "test", "--quiet", "--locked", "--package", "power-cuts", "--tests", test]
    run = subprocess.run(command, cwd=COPY, env=ENVIRONMENT, capture_output=True, text=True)
    return f"{test} --- FAILED" in run.stdout


def in_the_code(faults: list[dict], verus: str) -> list[dict]:
    """Plants each fault and asks the prover and the power cuts."""
    if not faults:
        return []
    fresh_copy()
    without = cuts()
    if proof(verus) != ("accepted", ""):
        sys.exit("The proofs do not go through even without a fault.")
    rows = []
    for fault in faults:
        fresh_copy()
        plant(fault)
        seen, where = proof(verus)
        found, what = "same code", ""
        if fault["cuts"] != "same code":
            found, what = difference(cuts(), without)
        test = fault.get("test", "")
        good = (seen, found) == (fault["proof"], fault["cuts"]) and (not test or is_found_by(test))
        rows.append({
            "name": fault["name"], "file": fault["file"], "proof": seen, "refused_in": where,
            "why_accepted": fault.get("why_accepted", ""), "cuts": found, "first_wrong": what,
            "why": fault.get("why", ""), "test": test, "as_expected": good,
        })
        tell(rows[-1], f"proof: {seen} {where}", f"cuts:  {found} {what or fault.get('why', '')}")
    return rows


def in_the_checks(faults: list[dict]) -> list[dict]:
    """Each check has to pass without the fault, and to fail with it for the right reason."""
    rows, passes = [], {}
    for fault in faults:
        fresh_copy()
        command = fault["run"]
        if command not in passes:
            failed, _ = run_check(command)
            passes[command] = not failed
        plant(fault)
        failed, output = run_check(command)
        good = failed and passes[command] and fault["says"] in output
        rows.append(row_of_check(fault, good))
        tell(rows[-1], f"{fault['run']}", f"{'says' if good else 'does not say'} {fault['says']}")
    return rows


def row_of_check(fault: dict, good: bool) -> dict:
    return {
        "name": fault["name"], "file": fault["file"], "check": fault["run"], "says": fault["says"],
        "as_expected": good,
    }


def run_check(command: str) -> tuple[bool, str]:
    run = subprocess.run(command.split(), cwd=COPY, env=ENVIRONMENT, capture_output=True, text=True)
    return run.returncode != 0, run.stdout + run.stderr


def tell(row: dict, *lines: str) -> None:
    print(f"{'ok  ' if row['as_expected'] else 'NOT AS EXPECTED '}{row['name']}")
    for line in lines:
        print(f"      {line}", flush=True)


def write(faults: list[dict], checks: list[dict]) -> None:
    in_code = [row for row in faults if row["cuts"] != "same code"]
    numbers = {
        "planted": len(faults),
        "refused_by_the_proof": sum(row["proof"] == "refused" for row in faults),
        "in_the_compiled_code": len(in_code),
        "found_by_power_cuts": sum(row["cuts"] == "found" for row in in_code),
        "found_by_other_tests": sum(row["test"] != "" for row in in_code),
        "in_the_checks": len(checks),
    }
    text = json.dumps({**numbers, "faults": faults, "checks": checks}, indent=2)
    RESULT.write_text(text + "\n")


def main() -> None:
    options = argparse.ArgumentParser()
    options.add_argument("--kind", choices=("code", "checks"))
    options.add_argument("--only", default="")
    options.add_argument("--sample", action="store_true")
    options.add_argument("--write", action="store_true")
    chosen = options.parse_args()
    if chosen.write and (chosen.kind or chosen.only or chosen.sample):
        sys.exit("--write needs all faults")
    needs_git()
    planted = tomllib.loads((ROOT / "faults" / "faults.toml").read_text())
    faults = [f for f in planted["fault"] if f.get("sample", not chosen.sample)]
    faults = [fault for fault in faults if chosen.only in fault["name"]]
    checks = [fault for fault in planted["check"] if chosen.only in fault["name"]]
    checks = [fault for fault in checks if fault.get("sample", True) or not chosen.sample]
    if chosen.kind == "code":
        checks = []
    if chosen.kind == "checks":
        faults = []
    get = [ROOT / "tools" / "get-verus.sh"]
    verus = os.environ.get("VERUS") or subprocess.check_output(get, text=True).strip()
    ENVIRONMENT["VERUS"] = verus
    in_code = in_the_code(faults, verus)
    if chosen.write:
        # Each check has to pass without its fault. So the pages with these numbers come first, as they
        # are if nothing goes in another way than expected.
        write(in_code, [row_of_check(fault, True) for fault in checks])
        subprocess.run([sys.executable, ROOT / "tools" / "report.py", "--write"], check=True)
    in_checks = in_the_checks(checks)
    surprises = sum(not row["as_expected"] for row in in_code + in_checks)
    print(f"Faults: {len(in_code + in_checks)}. Not as expected: {surprises}.")
    if chosen.write:
        write(in_code, in_checks)
    if surprises or not in_code + in_checks:
        sys.exit(1)
    if chosen.write:
        return
    known = json.loads(RESULT.read_text())
    other = [r["name"] for r in in_code + in_checks if r not in known["faults"] + known["checks"]]
    if other:
        sys.exit("\n".join(["This is not what results/faults.json says, see `make results`.", *other]))


if __name__ == "__main__":
    main()
