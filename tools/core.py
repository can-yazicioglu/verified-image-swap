#!/usr/bin/env python3
"""Lets the search follow the library on a RISC-V core, for images of one sector, and compares each case
with the library on this computer. `rtl/build.sh` builds the core, which needs Verilator.

    tools/core.py            compares, also the numbers in results/core.json
    tools/core.py --write    compares, and writes this file
    tools/core.py --sample   compares only the cases with the smallest sectors
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILT = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "rtl"
RESULT = ROOT / "results" / "core.json"


def main() -> None:
    if subprocess.run([ROOT / "rtl" / "build.sh"], stdout=subprocess.DEVNULL).returncode:
        sys.exit("The test bench was not built.")
    command = ["cargo", "run", "--quiet", "--locked", "--release", "--package", "power-cuts", "--"]
    sample = ["--sample"] if "--sample" in sys.argv else []
    command += ["core", *sample, BUILT / "bench", BUILT / "program"]
    text = ""
    # The rows appear one by one, because all of them together take minutes.
    with subprocess.Popen(command, cwd=ROOT, stdout=subprocess.PIPE, text=True) as search:
        for line in search.stdout:
            print(line, end="", flush=True)
            text += line
    if search.returncode:
        sys.exit(search.returncode)
    if sample:
        return
    last = r"in all (\d+) cases: (\d+) power-ons, (\d+) clock cycles"
    names = "cases", "power_ons", "clock_cycles"
    found = dict(zip(names, map(int, re.search(last, text).groups())))
    if "--write" in sys.argv:
        RESULT.write_text(json.dumps(found, indent=2) + "\n")
    elif found != json.loads(RESULT.read_text()):
        sys.exit("results/core.json has other numbers, see `make results`.")


if __name__ == "__main__":
    main()
