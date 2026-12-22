#!/usr/bin/env python3
"""Checks that nothing is trusted but what docs/proof.md lists, and that no proof is cut short.

Verus refuses `assume` and similar shortcuts under --no-cheating, but not in code that is marked as
trusted. So this script looks for them in all files of `src/`.
"""
import re
import sys
from pathlib import Path

SOURCE = Path(__file__).resolve().parent.parent / "src"

# Whole files, and single items with the words that follow the mark.
EXPECTED = {
    "flash.rs": ["all of it"],
    "limits/any_code.rs": ["all of it"],
    "limits/first_op.rs": [
        "pub open spec fn contents",
        "pub enum FirstOp",
        "the head of pub proof fn first_op_has_to_be_an_erase",
    ],
    "limits/steady_reads.rs": [
        "the head of pub proof fn unsteady_reads_defeat_all_code",
        "the head of pub proof fn steady_reads_are_enough",
    ],
    "model.rs": ["all of it"],
    "slots.rs": ["pub struct Slots"],
    "theorems.rs": [
        "pub enum Layout",
        "impl Layout",
        "the head of pub fn one_update",
        "pub struct Asked",
        "the head of pub fn any_life",
    ],
}

SHORTCUTS = re.compile(
    r"\b(assume|admit|axiom|assume_specification|external_body|external_fn_specification"
    r"|external_type_specification|external_trait_specification|uninterp|unimplemented|todo"
    r"|exec_allows_no_decreases_clause)\b|verifier::external\b|verifier\(external"
)
MARK = re.compile(r"#(!?)\[(?:cfg_attr\(verus_only, )?verus::trusted(\(spec\))?\)?\]")


def without_comments(text: str) -> str:
    return re.sub(r"//.*", "", text)


def trusted_items(text: str) -> list[str]:
    items = []
    for mark in MARK.finditer(text):
        if mark.group(1):
            items.append("all of it")
            continue
        rest = re.sub(r"#\[[^\]]*\]", "", text[mark.end() :])
        head = re.match(r"\s*([\w\s]*\w)", rest).group(1)
        items.append(("the head of " if mark.group(2) else "") + " ".join(head.split()))
    return items


def main() -> None:
    problems, found = [], {}
    for path in sorted(SOURCE.rglob("*.rs")):
        name = path.relative_to(SOURCE).as_posix()
        text = without_comments(path.read_text())
        for number, line in enumerate(text.splitlines(), 1):
            if SHORTCUTS.search(line):
                problems.append(f"src/{name}:{number}: {line.strip()}")
        if items := trusted_items(text):
            found[name] = items
    for name in sorted(found.keys() | EXPECTED.keys()):
        if found.get(name) != EXPECTED.get(name):
            problems.append(f"src/{name}: trusted is {found.get(name)}, not {EXPECTED.get(name)}")
    if problems:
        sys.exit("\n".join(problems))
    for name, items in found.items():
        print(f"trusted in src/{name}: {', '.join(items)}")
    print("Nothing else is trusted, and no proof is cut short.")


if __name__ == "__main__":
    main()
