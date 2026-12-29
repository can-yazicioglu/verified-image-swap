#!/bin/sh
# Builds the test bench and the program for the core, in the folder rtl of the target folder. The core
# is one Verilog file of another project. It is fetched first, and its SHA-256 is checked.
set -eu

commit=ef203c2b0a3fb793280f5114941416c425c5b461
sum=0836050971b3c6cdd28ac3b1e5719a67fb645161912bef1e472e63995ceb0622
root=$(cd "$(dirname "$0")/.." && pwd)
out=${CARGO_TARGET_DIR:-$root/target}/rtl
core=$out/picorv32.v

if ! command -v verilator >/dev/null; then
    echo "This needs Verilator 5, for example from the package verilator of Ubuntu 24.04." >&2
    exit 1
fi
mkdir -p "$out"
if [ ! -f "$core" ]; then
    # It gets its name only when it is complete.
    curl --fail --location --silent --show-error --output "$core.part" \
        "https://raw.githubusercontent.com/YosysHQ/picorv32/$commit/picorv32.v"
    mv "$core.part" "$core"
fi
if command -v sha256sum >/dev/null; then
    found=$(sha256sum "$core" | cut -d ' ' -f 1)
else
    found=$(shasum -a 256 "$core" | cut -d ' ' -f 1)
fi
if [ "$found" != "$sum" ]; then
    echo "$core has SHA-256 $found instead of $sum." >&2
    exit 1
fi

# All registers that nothing sets begin with random bits.
verilator --cc --exe --build -O3 --x-initial unique --x-assign unique -Wno-fatal -Wno-lint \
    --top-module picorv32 -GCOMPRESSED_ISA=1 -GENABLE_MUL=1 -GENABLE_DIV=1 -GBARREL_SHIFTER=1 \
    -CFLAGS "-O2 -std=c++17 -Wall" --Mdir "$out/build" -o "$out/bench" "$core" "$root/rtl/bench.cpp" >&2
cd "$root/rtl/program"
rustup --quiet target add riscv32imc-unknown-none-elf
cargo build --quiet --locked --release --target riscv32imc-unknown-none-elf --target-dir "$out/cargo"
cp "$out/cargo/riscv32imc-unknown-none-elf/release/on-a-core" "$out/program"
