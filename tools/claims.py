#!/usr/bin/env python3
"""Checks docs/claims.md: everything that the README says is listed there, and what it rests on is true.
The section of docs/layouts.md that puts the figure of the README into words belongs to it.

Each row of the page holds sentences of the README, word for word, and what they rest on:

    results/summary.json cases = 54        the value in this file, and the number in the sentence
    proof one_update                       a function that Verus has accepted
    source 6                               a row of docs/sources.md
    fault "No marks at all"                a planted fault that went as expected
    file src/model.rs                      a file of the repository
    make demo                              a target of the Makefile
    why: ...                               an explanation, a limit or an instruction, with its reason

Every number in a sentence has to stand in its reasons as well. The rows of a table count as one
sentence each, and so does a command with the comment behind it. The script also looks at the links
between the pages of the repository, and at the theorem that docs/proof.md shows.
"""
import json
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Not a number: a name such as C2, a part of a date, and the label (1) of an item.
NUMBER = re.compile(r"(?<![\w.,-])(?!(?<=\()\d\))\d+(?:,\d{3})*(?:\.\d+)*(?![\w-])")
WORDS = {"1": ("one", "single"), "2": ("two",), "6": ("six",), "7": ("seven",)}


def plain(markdown: str) -> str:
    """The words of a text without links, emphasis and code marks."""
    text = re.sub(r"\[([^\]]*)\](?:\([^)]*\)|\[[^\]]*\])", r"\1", markdown)
    return " ".join(re.sub(r"[*`]", "", text).split())


def split(words: str) -> list[str]:
    return [s for s in re.split(r"(?<=[.?!:])\s+(?=[A-Z0-9\"])", words) if s]


def statements(page: str) -> list[str]:
    """Everything that a page says, in the order in which it says it."""
    found = []
    page = re.sub(r"^```\w+\n.*?^```$", "", page, flags=re.S | re.M)
    # Headings, badges and the addresses of links say nothing. What stands right below one does.
    page = re.sub(r"^(#+ .*|\[!\[.*|\[[\w-]+\]: \S+)$", "", page, flags=re.M)
    for block in re.split(r"\n\s*\n", page):
        lines = block.strip().splitlines()
        if not lines:
            continue
        if "<picture>" in lines:
            found += split(" ".join(re.search(r'alt="([^"]*)"', block)[1].split()))
            found += split(plain(re.sub(r"<[^>]*>", "", block)))
        elif lines[0].startswith("|"):
            head, _, *rows = ([plain(cell) for cell in line.split("|")[1:-1]] for line in lines)
            # A question in the head of a column belongs to each answer below it.
            asked = [f"{words} " if words.endswith("?") else "" for words in head[1:]]
            for first, *others in rows:
                found.append(f"{first}: " + " / ".join(q + a for q, a in zip(asked, others)))
        else:
            for item in re.split(r"\n(?=- |\d\. )", "\n".join(lines)):
                found += split(plain(re.sub(r"^(- |\d\. )", "", item)))
    return found


def look_up(data, path: str) -> str:
    for key in path.split("."):
        if key not in data:
            return "missing"
        data = data[key]
    return f"{data:,}" if isinstance(data, int) else str(data)


def problem_with(reason: str, words: str) -> str | None:
    kind, _, rest = reason.partition(" ")
    if kind.startswith("results/"):
        path, _, expected = rest.partition(" = ")
        found = look_up(json.loads((ROOT / kind).read_text()), path)
        if found != expected:
            return f"it is {found}"
        said = any(form in re.findall(r"\w+", words.lower()) for form in WORDS.get(expected, ()))
        said = said or re.search(rf"(?<![\w.,]){re.escape(expected)}(?![\w])", words)
        return None if said or not expected[0].isdigit() else "not in the sentence"
    if kind == "proof":
        accepted = json.loads((ROOT / "results" / "proofs.json").read_text())["functions"]
        return None if any(name.endswith(f"::{rest}") for name in accepted) else "no such proof"
    if kind == "source":
        page = (ROOT / "docs" / "sources.md").read_text()
        number = rest.partition(",")[0]
        return None if re.search(rf"^\| {number} \|", page, re.M) else "no such source"
    if kind == "fault":
        faults = json.loads((ROOT / "results" / "faults.json").read_text())["faults"]
        good = any(f'"{fault["name"]}"' == rest and fault["as_expected"] for fault in faults)
        return None if good else "no such fault"
    if kind == "file":
        return None if (ROOT / rest).exists() else "no such file"
    if kind == "make":
        found = re.search(rf"^{rest}:", (ROOT / "Makefile").read_text(), re.M)
        return None if found else "no such target"
    return None if kind == "why:" and rest else "not a reason that this script knows"


def figure_in_words() -> str:
    page = (ROOT / "docs" / "layouts.md").read_text()
    return re.search(r"^## The figure in words\n(.*?)(?=^## |\Z)", page, re.S | re.M)[1]


def check_claims() -> tuple[int, list[str]]:
    readme = statements((ROOT / "README.md").read_text() + "\n\n" + figure_in_words())
    page = (ROOT / "docs" / "claims.md").read_text()
    problems, covered = [], Counter()
    for quoted, reasons in re.findall(r"^\| (?!What the|---)(.*?) \| (.*?) \|$", page, re.M):
        words = plain(quoted)
        missing = words
        for statement in sorted(set(readme), key=len, reverse=True):
            covered[statement] += missing.count(statement)
            missing = missing.replace(statement, "")
        if missing.strip():
            problems.append(f"not in the README: {missing.strip()}")
        for reason in reasons.split("<br>"):
            if problem := problem_with(plain(reason), words):
                problems.append(f"{reason.strip()}: {problem}")
        for number in NUMBER.findall(words):
            if number not in NUMBER.findall(reasons):
                problems.append(f"no reason for the number {number}: {words}")
    # A sentence that is true in one place can be false in another one, so each has to be quoted.
    for statement in Counter(readme) - covered:
        how = "not often enough" if covered[statement] else "not"
        problems.append(f"{how} in docs/claims.md: {statement}")
    return len(readme), problems


def lonely_rows(page: Path) -> list[str]:
    """Rows that belong to no table, for example after an empty line. They would show as plain text."""
    problems, before = [], ""
    lines = page.read_text().splitlines()
    for line, after in zip(lines, [*lines[1:], ""]):
        if line.startswith("|") and not before.startswith("|") and not after.startswith("|--"):
            problems.append(f"{page.relative_to(ROOT)} has a row outside of a table: {line[:60]}")
        before = line
    return problems


def anchors(page: Path) -> set[str]:
    """What a link can name behind the #: the headings, in the form that GitHub gives them."""
    text = re.sub(r"```.*?```", "", page.read_text(), flags=re.S)
    heads = (plain(head).lower() for head in re.findall(r"^#+ (.*)$", text, re.M))
    return {re.sub(r"[^\w\- ]", "", head).replace(" ", "-") for head in heads}


def names_of_links(page: Path) -> list[str]:
    """Links such as `[text][name]` need a line `[name]: address`, and such a line needs a link."""
    text = re.sub(r"```.*?```|`[^`]*`", "", page.read_text(), flags=re.S)
    used = set(re.findall(r"\]\[([^\]]+)\]", text))
    known = set(re.findall(r"^\[([^\]]+)\]: \S+$", text, re.M))
    return [f"{page.relative_to(ROOT)} has no address or no link for [{name}]" for name in used ^ known]


def check_theorem() -> list[str]:
    """The theorem that docs/proof.md shows has to be the one of the code. Its last line is a comment."""
    page, code = ROOT / "docs" / "proof.md", ROOT / "src" / "theorems.rs"
    shown = re.search(r"```rust\n(pub fn .*?\n) *//.*?\n```", page.read_text(), re.S)
    if shown and shown[1] in code.read_text():
        return []
    return ["docs/proof.md shows another theorem than src/theorems.rs"]


def check_pages() -> tuple[int, list[str]]:
    """All links from page to page, and rows of tables that stand alone."""
    pages = [ROOT / "README.md", ROOT / "counterexamples" / "README.md"]
    pages += sorted((ROOT / "docs").glob("*.md"))
    count, problems = 0, []
    for page in pages:
        text = re.sub(r"```.*?```", "", page.read_text(), flags=re.S)
        for target in re.findall(r"\]\(([^)\s]+)[^)]*\)|(?:src|srcset)=\"([^\"]+)\"", text):
            name, _, anchor = "".join(target).partition("#")
            if "://" in name:
                continue
            count += 1
            to = page.parent / name if name else page
            if not to.exists() or anchor and anchor not in anchors(to):
                problems.append(f"{page.relative_to(ROOT)} links to {''.join(target)}, which is not there")
        problems += lonely_rows(page) + sorted(names_of_links(page))
    return count, problems


def main() -> None:
    said, problems = check_claims()
    links, broken = check_pages()
    if problems := problems + broken + check_theorem():
        sys.exit("\n".join(problems))
    print(f"All {said} statements of the README stand in docs/claims.md, and their numbers are right.")
    print(f"All {links} links between the pages work.")


if __name__ == "__main__":
    main()
