#!/usr/bin/env python3
"""Counts the lines of `src/` in heaps, without comments, empty lines, imports, most attributes and the
first and last lines of traits and blocks.

    compiled                 the code that a normal build sees, without the lines that are marked as
                             trusted: the head of the trait `Flash` and the struct `Slots`
    trusted                  what a reader has to believe: everything that is marked as trusted, and the
                             programs that tell the stories of the theorems, see STORIES, with the
                             ghost variables in which they write down what happens
    statements_and_proofs    everything else about the library
    trial_...                the same three for the files of `Trial` and `Floor` alone, see TRIAL. The first
                             three leave them out
    any_code_trusted         the same as `trusted` for the theorems about any code, in unsteady.rs
    any_code_proofs          their proofs, in calm.rs and votes.rs

    tools/lines.py            counts and compares with results/lines.json
    tools/lines.py --write    counts and writes this file

The kind of each line comes from `line_count`, a tool in the source code of Verus. The first run builds
it from the pinned commit, which takes a few minutes.
"""
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "target" / "line_count"
RESULT = ROOT / "results" / "lines.json"
COMMIT = "7c69201dc9760da87be2306d74fc2f281a4fbf50"
ABOUT_ANY_CODE = {"unsteady.rs", "calm.rs", "votes.rs"}
# The kinds of lines that are counted, and those that are left out.
COUNTED = {"Trusted", "Spec", "Proof", "Exec", "Proof Exec", "Definitions"}
LEFT_OUT = {"", "Comment", "Directives", "Exec Directives", "Trusted Directives", "Layout"}
COMPILED = {
    "copy.rs", "flash.rs", "slots.rs", "swap.rs", "marks/mod.rs", "marks/units.rs",
    "marks/flag_and_marks.rs", "marks/rotating_records.rs", "marks/two_logs.rs", "trial.rs", "floor.rs",
}
STORIES = {"theorems.rs", "trial_theorems.rs"}
TRIAL = {"trial.rs", "trial_lemmas.rs", "trial_theorems.rs", "floor.rs"}


def labels(path: Path) -> list[tuple[str, str]]:
    """The kind of each line of a file. A line of `requires` or `ensures` is a statement, also in the
    head of a trait, where the tool calls it code. The tool has no kind for all lines with `type`."""
    command = [TOOL / "bin" / "line_count", "--print-all", path]
    printed = subprocess.check_output(command, text=True, stderr=subprocess.STDOUT).splitlines()
    begin = printed.index(f"# {path.name}") + 1
    source = path.read_text().splitlines()
    rows = [row.split("|", 2) for row in printed[begin : begin + len(source)]]
    assert [text[1:].rstrip() for _, _, text in rows] == source, f"{path}: the lines do not match"
    kinds = ["Spec" if "Functi" in detail else kind.strip() for kind, detail, _ in rows]
    for at, line in enumerate(source):
        if re.match(r"\s*(pub )?type \w", line):
            kinds[at] = "Definitions"
    assert set(kinds) <= COUNTED | LEFT_OUT, f"{path}: a new kind of line"
    return list(zip(kinds, source))


def lines_with(mark: str, source: list[str]) -> set[int]:
    """The lines of the items that carry this attribute, or all lines of a file that does."""
    found: set[int] = set()
    for at, line in enumerate(source):
        if re.match(rf"#!\[.*{mark}", line):
            return set(range(len(source)))
        if re.match(rf"#\[.*{mark}", line):
            end = source.index("{", at) if "(spec)" in line else source.index("}", at) + 1
            found |= set(range(at, end))
    return found


def written_down(source: list[str]) -> set[int]:
    """The lines that give a value to a ghost variable."""
    found: set[int] = set()
    for at, line in enumerate(source):
        if re.match(r"\s*let ghost ", line):
            end = next(n for n in range(at, len(source)) if source[n].endswith(";"))
            found |= set(range(at, end + 1))
        elif re.match(r"\s*\w+ = .*;$", line):
            found.add(at)
    return found


def main() -> None:
    if not (TOOL / "bin" / "line_count").exists():
        source = ["--git", "https://github.com/verus-lang/verus", "--rev", COMMIT, "line_count"]
        subprocess.run(["cargo", "install", "--locked", "--root", TOOL, *source], cwd=ROOT, check=True)
    heaps = "compiled", "trusted", "statements_and_proofs", "trial_compiled", "trial_trusted"
    lines = Counter(dict.fromkeys((*heaps, "trial_proofs", "any_code_trusted", "any_code_proofs"), 0))
    for path in sorted((ROOT / "src").rglob("*.rs")):
        name = path.relative_to(ROOT / "src").as_posix()
        rows = labels(path)
        source = [text for _, text in rows]
        trusted = lines_with(r"verus::trusted", source)
        if name in STORIES:
            trusted |= written_down(source)
        compiled = set()
        if name in COMPILED:
            compiled = set(range(len(source))) - lines_with(r"cfg\(verus_only\)", source)
        for at, (kind, _) in enumerate(rows):
            if kind not in COUNTED:
                continue
            if name in ABOUT_ANY_CODE:
                lines["any_code_trusted" if at in trusted else "any_code_proofs"] += 1
                continue
            is_code = "Exec" in kind or kind == "Definitions"
            if at in trusted or is_code and name in STORIES:
                lines["trial_trusted" if name in TRIAL else "trusted"] += 1
            elif is_code and at in compiled:
                lines["trial_compiled" if name in TRIAL else "compiled"] += 1
            else:
                lines["trial_proofs" if name in TRIAL else "statements_and_proofs"] += 1
    for kind, number in lines.items():
        print(f"{number:6,}  {kind.replace('_', ' ')}")
    if "--write" in sys.argv:
        RESULT.write_text(json.dumps(lines, indent=2) + "\n")
    elif json.loads(RESULT.read_text()) != lines:
        sys.exit("This is not what results/lines.json says, see `make results`.")


if __name__ == "__main__":
    main()
