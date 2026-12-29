#!/usr/bin/env python3
"""Checks that nothing is trusted but what docs/proof.md lists and that no proof is cut short, and looks
for code that the compiler would see in another way than the prover.

Verus refuses `assume` and similar shortcuts under --no-cheating, but not in code that is marked as
trusted. And it does not look at code outside of `verus! { ... }`, or at code that only a normal build
sees. The script knows some ways to get such code in, and there may be others. It goes through all files
of `src/` and refuses

- every trusted item that is not in the list below,
- words such as `assume`, or `global`, with which the prover takes the size of a type for granted,
- every attribute and macro that is not known to be harmless,
- imports under another name, since a macro could then hide behind a word of the language,
- code outside of `verus!`, everything that only the prover sees but is not in the second list, and
  another `src/prelude.rs` than the one below, which brings in the names for the prover,
- types and methods in the modules for the prover alone that are not in the third list. Rust takes a
  method that belongs to a type before one that a trait gives to it. So one that the compiler does not
  know could hide one that it knows,
- traits that are not in the fourth list, since a method of `vstd` could hide one of theirs,
- all characters but printable ASCII and the line feed. Rust takes some of them for blanks, and Python
  takes some for the end of a line where Rust does not,
- links, since it would not follow them, and files that do not end in `.rs`.

It also looks at the build. The compiler has to start from the same file as Verus and to be the Rust that
Verus calls, and `Cargo.toml` and `rust-toolchain.toml` may have only those settings that the script
knows.
"""
import re
import sys
import textwrap
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "src"

# Whole files, and single items with the words that follow the mark.
TRUSTED = {
    "flash.rs": ["all of it"],
    "model.rs": ["all of it"],
    "slots.rs": ["pub struct Slots"],
    "theorems.rs": [
        "pub enum Layout",
        "impl Layout",
        "the head of pub fn one_update",
        "pub enum Request",
        "pub ghost struct Day",
        "pub open spec fn leads_to",
        "the head of pub fn any_life",
    ],
    "trial_theorems.rs": [
        "the head of pub fn one_trial",
        "pub struct Wish",
        "pub ghost struct Moment",
        "pub open spec fn next_boot",
        "pub open spec fn is_right",
        "pub open spec fn wish_at",
        "pub open spec fn is_a_life",
        "the head of pub fn any_trials",
        "pub struct Places",
        "impl Places",
        "pub open spec fn version",
        "pub open spec fn version_in_a",
        "pub open spec fn may_run",
        "the head of pub fn any_updates",
        "pub ghost struct Start",
        "the head of pub fn whatever_is_written",
    ],
    "unsteady.rs": [
        "pub ghost enum Reads",
        "pub ghost struct Step",
        "pub ghost struct Units",
        "impl Units",
        "pub ghost struct Code",
        "pub ghost struct PowerOn",
        "pub ghost struct Cut",
        "impl Code",
        "pub open spec fn nobody_asks",
        "pub open spec fn at_most_in_a_row",
        "pub open spec fn all_cut",
        "the head of pub proof fn no_code_survives_unsteady_reads",
        "the head of pub proof fn one_unit_is_enough_otherwise",
        "the head of pub proof fn more_copies_stand_more_cuts",
    ],
}

# What a normal build leaves out. No code that is compiled may depend on it, so there are only modules
# and types for the prover here, and not a single statement.
ONLY_FOR_THE_PROVER = {
    "flash.rs": ["pub trait Device"],
    "lib.rs": [
        "mod calm",
        "mod lemmas",
        "mod model",
        "mod theorems",
        "mod trial_lemmas",
        "mod trial_theorems",
        "mod unsteady",
        "mod votes",
        "mod witness",
    ],
    "swap.rs": ["pub struct Meaning", "impl Meaning"],
    "trial.rs": ["pub enum Phase", "pub struct Meant"],
}

# All types and all methods in the modules for the prover alone. The methods are for these types only, and
# no other file has a type with one of these names.
OF_THE_PROVER = {
    "lemmas.rs": [],
    "model.rs": [
        "enum Past",
        "struct Unit",
        "type Sector",
        "type Memory",
        "enum Contract",
        "impl Contract",
        "struct Run",
        "impl Run",
    ],
    "calm.rs": [],
    "theorems.rs": ["enum Layout", "impl Layout", "enum Request", "struct Day"],
    "trial_lemmas.rs": [],
    "trial_theorems.rs": [
        "struct Wish",
        "struct Moment",
        "struct Places",
        "impl Places",
        "struct Start",
        "struct Found",
    ],
    "unsteady.rs": [
        "enum Reads",
        "struct Step",
        "struct Units",
        "impl Units",
        "struct Code",
        "struct PowerOn",
        "struct Cut",
        "impl Code",
    ],
    "votes.rs": [],
    "witness.rs": [
        "enum Damage",
        "struct Ram",
        "impl Ram",
        "impl Flash for Ram",
        "type Error",
        "impl Device for Ram",
    ],
}

TRAITS = {"flash.rs": ["Flash", "Device"], "marks/mod.rs": ["Marks"]}

SHORTCUTS = re.compile(r"\b(assume\w*|admit\w*|axiom\w*|uninterp|unimplemented|todo|global)\b")
MARK = r"(?:cfg_attr\(verus_only, )?verus::trusted(?:\(spec\))?\)?"
HARMLESS = re.compile(
    rf"trigger\b.*|derive\([\w, ]*\)|no_std|forbid\(unsafe_code\)|cfg\(verus_only\)|{MARK}"
    r"|verifier::(opaque|type_invariant|reject_recursive_types\(\w+\)|rlimit\(\d+\))"
)
# A word with a `!` behind it is a macro, also if there is a blank or a new line between the two. In
# front of some words of the language the `!` means "not".
NOT = "if|while|match|return|in|else|ensures|requires|invariant|implies|by"
MACROS = re.compile(rf"\b(?!(?:verus|seq|set|iset)!|(?:{NOT})\b)\w+\s*!(?!=)|\bcfg\w*")
RENAMED = re.compile(r"\buse\b[^;]*\bas\b[^;]*;")
ATTRIBUTE = re.compile(r"#!?\[([^\[\]]*(?:\[[^\]]*\][^\[\]]*)*)\]")
# What may stand outside of `verus!`: attributes, modules and imports.
OUTSIDE = re.compile(
    r"#!?\[[^\[\]]*\]|(pub(\(crate\))? )?mod \w+;|(pub )?use [\w:{}, *]+;|extern crate \w+;"
)

# What makes a type or gives it methods, also within a function, and the head of an `impl`.
TYPE = re.compile(r"\b(?:struct|enum|union|type|mod)\s+\w+|\bimpl\b[^{]*")
IMPL = re.compile(r"\bimpl\b([^{]*)\{")
TRAIT = re.compile(r"\btrait\s+(\w+)")

# The macro that removes the proofs before the compiler sees the code. It has the version of Verus.
MACRO = {"verus_builtin_macros": "=0.0.0-2026-12-20-0236"}
# The other tables of Cargo.toml. None of them changes what the compiler sees.
TABLES = {"package", "lib", "dependencies", "lints", "workspace", "profile"}

# The only file that a normal build sees differently. It brings in this macro, the names for the prover
# one by one, and those of `vstd`. A name that hides one of the language, for example `u16`, would get in
# here only.
PRELUDE = """
#[cfg(not(verus_only))]
pub use verus_builtin_macros::verus;

#[cfg(verus_only)]
pub use crate::model::{
    content, cut_in_erase, cut_in_program, erased, image, in_place, is_ones, is_zeros,
    only_image_changed, only_sector_changed, programmed, Contract, Memory, Run, Sector, Unit,
};
#[cfg(verus_only)]
pub use vstd::prelude::*;
"""


def without_comments(text: str) -> str:
    """The text without its comments. This would be wrong if a string or a comment between `/*` and `*/`
    could hold `//`, so neither is allowed, see `problems_in`."""
    return re.sub(r"//.*", "", text)


def without_parameters(head: str) -> str:
    """For example `impl Flash for Ram` for `impl<const W: usize> Flash<W> for Ram<W>`."""
    while (shorter := re.sub(r"<[^<>]*>", " ", head)) != head:
        head = shorter
    return " ".join(head.split())


def items_with(mark: str, text: str) -> list[str]:
    """The words that follow each place where this attribute stands, for example `pub enum Layout`."""
    items = []
    for found in re.finditer(rf"#(!?)\[({mark})\]", text):
        if found[1]:
            items.append("all of it")
            continue
        rest = re.sub(r"#\[[^\]]*\]", "", text[found.end() :])
        head = re.match(r"\s*([\w\s]*\w|.*)", rest)[1]
        if head == "impl":
            head = f"impl {without_parameters(IMPL.search(rest)[1]).split(' for ')[-1]}"
        items.append(("the head of " if "(spec)" in found[2] else "") + " ".join(head.split()))
    return items


def compare(what: str, found: dict[str, list[str]], known: dict[str, list[str]]) -> list[str]:
    names = sorted(found.keys() | known.keys())
    return [
        f"src/{name}: {what} is {found.get(name)}, not {known.get(name)}"
        for name in names
        if found.get(name) != known.get(name)
    ]


def outside(text: str) -> tuple[list[tuple[int, str]], bool]:
    """All that stands outside of `verus! { ... }`, line by line, and whether the last such block ends as
    it should. The braces are counted, so a brace in quotes is not allowed, see `problems_in`."""
    found, depth, ends_well = [], 0, True
    for number, line in enumerate(text.splitlines(), 1):
        if depth == 0:
            if line == "verus! {":
                depth, ends_well = 1, False
            elif line.strip():
                found.append((number, line.strip()))
            continue
        for at, sign in enumerate(line, 1):
            depth += (sign == "{") - (sign == "}")
            if depth == 0:
                ends_well = line == "} "  # verusfmt ends the macro with `} // verus!`
                if line[at:].strip():
                    found.append((number, line[at:].strip()))
                break
    return found, ends_well


def problems_in(text: str) -> list[tuple[int, str]]:
    found = []
    for number, line in enumerate(text.splitlines(), 1):
        words = line.strip()
        attributes, rest = ATTRIBUTE.findall(line), ATTRIBUTE.sub("", line)
        if SHORTCUTS.search(line):
            found.append((number, f"a shortcut: {words}"))
        if '"' in line or "/*" in line or re.search(r"'\\?[{}]", line):
            found.append((number, f"a string, a brace in quotes, or a comment that is not behind `//`: {words}"))
        if any(not HARMLESS.fullmatch(a) for a in attributes) or "#" in rest:
            found.append((number, f"an attribute that is not known: {words}"))
    lines, ends_well = outside(text)
    found += [(n, f"code outside of verus!: {words}") for n, words in lines if not OUTSIDE.fullmatch(words)]
    code = ATTRIBUTE.sub("", text)
    for what, words in ("a macro that is not known", MACROS), ("an import under another name", RENAMED):
        for place in words.finditer(code):
            number = code.count("\n", 0, place.start()) + 1
            found.append((number, f"{what}: {' '.join(place[0].split())}"))
    if not ends_well:
        found.append((len(text.splitlines()), "verus! does not end with `} // verus!`"))
    return found


def problems_in_the_build() -> list[str]:
    """Verus starts from `src/lib.rs`, and so does the compiler if nothing says otherwise."""
    build = tomllib.loads((ROOT / "Cargo.toml").read_text())
    found = []
    if build["lib"] != {"name": "image_swap"}:
        found.append("Cargo.toml: the compiler may not start from the file that is proved")
    if build["dependencies"] != MACRO or build["package"]["edition"] != "2021":
        found.append("Cargo.toml: another macro, or another edition of Rust than the one of Verus")
    toolchain = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]
    verus = (ROOT / "tools" / "get-verus.sh").read_text()
    if f"rustup run {toolchain['channel']} rustc" not in verus:
        found.append("rust-toolchain.toml: another version of Rust than the one of Verus")
    settings = build.keys() - TABLES | build["package"].keys() & {"build", "links"}
    settings |= toolchain.keys() - {"channel", "profile", "components"}
    # The file `rust-toolchain` would win over `rust-toolchain.toml`.
    files = [name for name in ("build.rs", ".cargo", "rust-toolchain") if (ROOT / name).exists()]
    for name in [*sorted(settings), *files]:
        found.append(f"{name}: this can change what the compiler sees")
    for path in [SOURCE, *sorted(SOURCE.rglob("*"))]:
        if path.is_symlink():
            found.append(f"{path.relative_to(ROOT)}: a link, behind which nobody looks")
        elif path.is_file() and path.suffix != ".rs":
            found.append(f"{path.relative_to(ROOT)}: a file that this script does not read")
    return found


def main() -> None:
    problems = problems_in_the_build()
    trusted: dict[str, list[str]] = {}
    left_out: dict[str, list[str]] = {}
    of_the_prover: dict[str, list[str]] = {}
    names = {item.split()[-1] for items in OF_THE_PROVER.values() for item in items} - {"Error"}
    for path in sorted(SOURCE.rglob("*.rs")):
        name = path.relative_to(SOURCE).as_posix()
        if re.search(rb"[^\n -~]", path.read_bytes()):
            problems.append(f"src/{name}: a character that is not printable ASCII")
        text = without_comments(path.read_text())
        if name == "prelude.rs":
            if text.split() != PRELUDE.split():
                problems.append(f"src/{name} is not what this script expects")
            continue
        found = problems_in(text)
        if TRAIT.findall(text) != TRAITS.get(name, []):
            found.append((1, f"other traits than {TRAITS.get(name, [])}: {TRAIT.findall(text)}"))
        types = [without_parameters(words) for words in TYPE.findall(text)]
        if f"mod {name.removesuffix('.rs')}" in ONLY_FOR_THE_PROVER["lib.rs"]:
            of_the_prover[name] = types
        elif taken := {words.split()[-1] for words in types if "impl" not in words} & names:
            found.append((1, f"a type with a name that belongs to the prover: {', '.join(taken)}"))
        problems += [f"src/{name}:{number}: {what}" for number, what in found]
        if items := items_with(MARK, text):
            trusted[name] = items
        if items := items_with(r"cfg\(verus_only\)", text):
            left_out[name] = items
    problems += compare("trusted", trusted, TRUSTED)
    problems += compare("only for the prover", left_out, ONLY_FOR_THE_PROVER)
    problems += compare("what makes a type or gives it methods", of_the_prover, OF_THE_PROVER)
    if problems:
        sys.exit("\n".join(problems))
    print("Verus cannot tell whether these parts say the right thing. A reader has to judge them:")
    for name, items in trusted.items():
        words = f"src/{name}: {', '.join(items)}"
        print(textwrap.fill(words, 100, initial_indent="  ", subsequent_indent="    "))
    print("Nothing else is marked as trusted. No proof is cut short, and no code was found that the")
    print("compiler and Verus would see differently.")
    print("docs/proof.md lists what else has to be trusted.")


if __name__ == "__main__":
    main()
