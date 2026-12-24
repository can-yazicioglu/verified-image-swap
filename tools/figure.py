#!/usr/bin/env python3
"""Draws the main figure of the README from results/summary.json, for light and for dark pages.

    tools/figure.py            draws both and compares them with the files in docs/figures/
    tools/figure.py --write    writes these files
"""
import json
import sys
from html import escape
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONT = "-apple-system,'Segoe UI','Noto Sans',Helvetica,Arial,'DejaVu Sans Condensed',sans-serif"
# The margin leaves room for wide fonts.
WIDTH, MARGIN = 616, 6

LIGHT = {
    "page": "#ffffff", "text": "#1f2328", "muted": "#59636e", "line": "#818b98", "erased": "#ffffff", "set": "#59636e",
    "good": "#116329", "good_back": "#dafbe1", "bad": "#a40e26", "bad_back": "#ffebe9",
    "old": "#0a3069", "old_back": "#b6e3ff", "new": "#5c2200", "new_back": "#ffd8b5",
}
DARK = {
    "page": "#0d1117", "text": "#f0f6fc", "muted": "#9198a1", "line": "#656c76", "erased": "#0d1117", "set": "#9198a1",
    "good": "#7ee787", "good_back": "#12261e", "bad": "#ffa198", "bad_back": "#2d1619",
    "old": "#cae8ff", "old_back": "#0c2d6b", "new": "#ffdfb6", "new_back": "#6b2f00",
}

CONTRACTS = {"C1": "zero again", "C2": "one attempt", "C3": "unsteady reads"}
LAYOUTS = {
    "L1": ("marks and a flag", "+0 erases"),
    "L2": ("three records", "+1 per copy"),
    "L3": ("two logs, pointer", "+2 per boot"),
}


class Drawing:
    def __init__(self, colours: dict[str, str]) -> None:
        self.colours = colours
        self.parts: list[str] = []

    def text(self, x, y, words, size=20, colour="text", weight=400, anchor="start"):
        self.parts.append(
            f'<text x="{x:g}" y="{y:g}" font-size="{size}" font-weight="{weight}" '
            f'text-anchor="{anchor}" fill="{self.colours[colour]}">{escape(words)}</text>'
        )

    def box(self, x, y, width, height, fill="none", stroke=None, radius=6):
        edge = f' stroke="{self.colours[stroke]}" stroke-width="2"' if stroke else ""
        self.parts.append(
            f'<rect x="{x:g}" y="{y:g}" width="{width:g}" height="{height:g}" rx="{radius}" '
            f'fill="{self.colours.get(fill, fill)}"{edge}/>'
        )

    def tick(self, x, y, colour="good"):
        self.path(f"M{x:g} {y:g}l5 6l10 -13", colour)

    def cross(self, x, y, colour="bad"):
        self.path(f"M{x:g} {y - 6:g}l12 12M{x + 12:g} {y - 6:g}l-12 12", colour)

    def path(self, shape, colour, width=3.5):
        self.parts.append(
            f'<path d="{shape}" fill="none" stroke="{self.colours[colour]}" '
            f'stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>'
        )

    def svg(self, height: float, title: str) -> str:
        width, height = WIDTH + 2 * MARGIN, height + 2 * MARGIN
        area = f'x="{-MARGIN}" y="{-MARGIN}" width="{width}" height="{height:g}"'
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{-MARGIN} {-MARGIN} {width} {height:g}" '
            f'width="{width}" height="{height:g}" role="img" font-family="{FONT}">\n'
            f"<title>{escape(title)}</title>\n"
            f'<rect {area} fill="{self.colours["page"]}"/>\n'
            + "\n".join(self.parts) + "\n</svg>\n"
        )


FIRST, STEP, CELL, ROW, HEAD = 178, 148, 142, 72, 62


def table(d: Drawing, broken: dict[str, dict]) -> float:
    """Layouts against contracts. What is not broken is proved."""
    d.text(0, 24, "contract", 20, "muted")
    d.path("M90 18h22m-7 -6l7 6l-7 6", "muted", 2)
    d.text(0, 48, "layout", 20, "muted")
    d.path("M74 34v18m-6 -7l6 7l6 -7", "muted", 2)
    for column, (name, words) in enumerate(CONTRACTS.items()):
        middle = FIRST + column * STEP + CELL / 2
        d.text(middle, 24, name, 23, weight=600, anchor="middle")
        d.text(middle, 48, words, 20, "muted", anchor="middle")
    for row, (name, (words, price)) in enumerate(LAYOUTS.items()):
        label(d, row, name, words)
        for column, contract in enumerate(CONTRACTS):
            if failure := broken.get(f"{name} under {contract}"):
                cuts = failure["image_lost"]
                cell(d, row, column, False, "image lost", f"by {cuts} cut{'s' * (cuts > 1)}")
            else:
                cell(d, row, column, True, "proved", price)
    y = HEAD + len(LAYOUTS) * ROW + 18
    d.text(0, y, "+: erases of mark sectors in a boot that has work to do.", 20, "muted")
    d.text(0, y + 25, "+2 holds if one log has room for all marks.", 20, "muted")
    return y + 35


def label(d: Drawing, row: int, name: str, words: str) -> None:
    y = HEAD + row * ROW
    d.text(0, y + 28, name, 21, weight=600)
    d.text(0, y + 52, words, 20, "muted")


def cell(d: Drawing, row: int, column: int, good: bool, first: str, second: str) -> None:
    x, y = FIRST + column * STEP, HEAD + row * ROW
    name = "good" if good else "bad"
    d.box(x, y, CELL, ROW - 8, f"{name}_back")
    (d.tick if good else d.cross)(x + 8, y + 22)
    d.text(x + (30 if good else 27), y + 28, first, 20, name, 600)
    d.text(x + 9, y + 52, second, 20, name)


def strip(d: Drawing, top: float) -> float:
    """The run in counterexamples/L1_C2_image-lost.txt."""
    d.text(0, top + 20, "How one cut breaks L1 under C2", 20, weight=600)
    for x, words in ((0, "marks"), (112, "slot A"), (174, "slot B"), (236, "scratch")):
        d.text(x, top + 50, words, 20, "muted")
    for x, fill, words in ((374, "set", "set"), (442, "erased", "erased"), (546, "", "cut")):
        if fill:
            d.box(x, top + 6, 14, 16, fill, "line", 3)
        else:
            d.text(x + 7, top + 20, "!", 20, "bad", 600, "middle")
        d.text(x + 22, top + 20, words, 20, "muted")
    stages = [
        ("#!.", ("new", "new", "old"), "The power fails in the second", "mark. It still reads as erased."),
        ("#!#", ("new", "old", "old"), "The next boot sets it again,", "against C2. The swap is done."),
        ("#!#", ("old", "old", "old"), "It still looks erased. The next", "boot copies old over new."),
    ]
    y = top + 60
    for marks, sectors, first, second in stages:
        for i, mark in enumerate(marks):
            fill = "set" if mark == "#" else "erased"
            d.box(i * 34 + 1, y + 1, 28, 44, fill, "line" if mark in "#." else "bad", 4)
        d.text(49, y + 30, marks[1], 20, "bad", 600, "middle")
        for i, image in enumerate(sectors):
            d.box(112 + i * 62, y, 54, 46, f"{image}_back", None, 4)
            d.text(139 + i * 62, y + 30, image, 20, image, anchor="middle")
        d.text(310, y + 19, first, 20)
        d.text(310, y + 43, second, 20)
        y += 62
    return y


def numbers(d: Drawing, top: float, tiles) -> float:
    d.path(f"M0 {top:g}H{WIDTH}", "line", 1.5)
    for x, number, words in tiles:
        anchor = "end" if x == WIDTH else "start"
        d.text(x, top + 36, number, 25, weight=600, anchor=anchor)
        d.text(x, top + 61, words, 20, "muted", anchor=anchor)
    return top + 78


def draw(colours: dict[str, str]) -> str:
    found = json.loads((ROOT / "results" / "summary.json").read_text())
    d = Drawing(colours)
    y = table(d, found["cuts_until_failure"])
    y = strip(d, y + 16)
    lines = found["lines"]
    tiles = [
        (0, f"{lines['compiled']:,}", "lines of code"),
        (146, f"{lines['trusted']:,}", "to trust"),
        (242, f"{lines['statements_and_proofs']:,}", "of proof"),
        (342, "10 s", "to verify"),
        (WIDTH, f"{found['most_states']:,}", "states in one case"),
    ]
    y = numbers(d, y + 8, tiles)
    return d.svg(y, "Which way to keep the progress survives power cuts under which contract")


def main() -> None:
    for name, colours in (("light", LIGHT), ("dark", DARK)):
        path, picture = ROOT / "docs" / "figures" / f"answer-{name}.svg", draw(colours)
        if "--write" in sys.argv:
            path.write_text(picture)
        elif path.read_text() != picture:
            sys.exit(f"{path.relative_to(ROOT)} is not up to date, see `make results`.")
    print("The figure shows what results/summary.json says.")


if __name__ == "__main__":
    main()
