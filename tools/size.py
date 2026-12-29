#!/usr/bin/env python3
"""Builds the swap for two microcontrollers and prints how many bytes of code each layout takes.

    tools/size.py            compares the sizes with results/size.json
    tools/size.py --write    writes this file

The program in `firmware/` checks the sectors and boots. Counted are all its functions but the entry
point and the stub of the flash driver. Routines that the compiler adds, for divisions and for copies
in RAM, are listed separately. The script fails if a function that can panic is left.
"""
import json
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULT = ROOT / "results" / "size.json"
TARGETS = ["riscv32imc-unknown-none-elf", "thumbv6m-none-eabi"]
LAYOUTS = {"L1": "flag-and-marks", "L2": "rotating-records", "L3": "two-logs", "Trial": "trial"}
LEFT_OUT = {"_start", "flash_read", "flash_erase", "flash_program"}
SYMTAB, FUNCTION, EXECUTABLE = 2, 2, 4


def functions(elf: bytes) -> dict[str, int]:
    """Names and sizes of all functions in a 32-bit little-endian ELF file."""
    assert elf[:6] == b"\x7fELF\x01\x01", "not a 32-bit little-endian ELF file"
    table = struct.unpack_from("<I", elf, 32)[0]
    entry_size, entries = struct.unpack_from("<HH", elf, 46)
    sections = [struct.unpack_from("<10I", elf, table + i * entry_size) for i in range(entries)]
    code = sum(size for _, _, flags, _, _, size, *_ in sections if flags & EXECUTABLE)
    found = {}
    for _, kind, _, _, start, size, link, *_ in sections:
        if kind != SYMTAB:
            continue
        names = sections[link][4]
        for at in range(start, start + size, 16):
            name, _, length, info = struct.unpack_from("<IIIB", elf, at)
            if info & 15 == FUNCTION and length:
                text = elf[names + name : elf.index(b"\0", names + name)].decode()
                found[text] = length
    assert 0 <= code - sum(found.values()) < 16, "some code belongs to no function"
    return found


def is_helper(name: str) -> bool:
    return "compiler_builtins" in name or name.startswith(("__", "mem"))


def measure(target: str, feature: str) -> dict[str, int]:
    folder = ROOT / "firmware" / "target"
    build = ["cargo", "build", "--quiet", "--locked", "--release", "--target-dir", folder]
    subprocess.run(
        [*build, "--target", target, "--features", feature], cwd=ROOT / "firmware", check=True
    )
    found = functions((folder / target / "release" / "firmware").read_bytes())
    can_panic = [name for name in found if "panick" in name]
    if can_panic:
        sys.exit(f"{target}, {feature}: these functions can panic: {', '.join(can_panic)}")
    if not LEFT_OUT <= found.keys():
        sys.exit(f"{target}, {feature}: one of {', '.join(sorted(LEFT_OUT))} is not there")
    counted = {name: size for name, size in found.items() if name not in LEFT_OUT}
    helpers = sum(size for name, size in counted.items() if is_helper(name))
    return {"swap": sum(counted.values()) - helpers, "helpers": helpers}


def main() -> None:
    subprocess.run(["rustup", "target", "add", *TARGETS], cwd=ROOT, check=True, capture_output=True)
    sizes = {t: {name: measure(t, feature) for name, feature in LAYOUTS.items()} for t in TARGETS}
    print("Bytes of code, and of helper routines that the compiler adds")
    print(f"{'':28}" + "".join(f"{layout:>12}" for layout in LAYOUTS))
    for target, row in sizes.items():
        cells = (f"{size['swap']} + {size['helpers']}" for size in row.values())
        print(f"{target:28}" + "".join(f"{cell:>12}" for cell in cells))
    print("No function that can panic is left in any of them.")
    if "--write" in sys.argv:
        RESULT.write_text(json.dumps(sizes, indent=2) + "\n")
    elif json.loads(RESULT.read_text()) != sizes:
        sys.exit("This is not what results/size.json says, see `make results`.")


if __name__ == "__main__":
    main()
