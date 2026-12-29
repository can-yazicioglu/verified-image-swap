# make check     tests, both searches and the claims of the README, without Verus
# make verify    the proofs
# make demo      one power cut loses an image, step by step. RUN=file tells another run
# make firmware  the size on two instruction sets
# make page      tests the web page and puts it into target/page
# make core      the search once more with the library on a RISC-V core (a quarter of an hour)
# make lines     how much code and how much proof
# make faults    plants every fault and sees which checks notice (more than two hours)
# make results   makes all numbers, tables and figures again (about three hours on two cores)
#
# If there is a file for it in results/, a target compares what it finds with that file and fails if it
# is not the same (for the demo `make check` does this). Only `make results` writes these files.
#
# Most of them need rustup, which fetches the pinned Rust, and Python 3.11 or newer. `make verify` also
# needs curl and unzip, to download Verus once (40 MB). `make page` needs Node 18 or newer, and `make core`
# curl, g++ and Verilator. `make faults` and `make results` need all of this. The first time `make firmware`
# and `make page` fetch more targets of Rust, and `make lines` builds a tool from the source code of
# Verus.

PYTHON = python3
# All files here are UTF-8, whatever the locale says.
export PYTHONUTF8 = 1
CUTS = cargo run --quiet --locked --release --package power-cuts --
RUN = counterexamples/L1_C2_image-lost.txt

.PHONY: check test search claims verify demo firmware page core lines faults results python build

check: python test search claims
	@echo "All checks passed. The proofs have a check of their own: make verify"

test: build
	@echo "Building and running the tests, which takes a minute or more. One of them is slow and ignored"
	@echo "here. The workflow in .github/ runs it as well."
	cargo test --quiet --locked
	$(PYTHON) -m unittest --quiet model.test_model

search: build
	mkdir -p target/results
	$(CUTS) explore --json target/results/cuts.json
	cmp target/results/cuts.json results/cuts.json
	$(CUTS) cost > target/results/cost.txt
	cmp target/results/cost.txt results/cost.txt
	$(CUTS) demo $(RUN) > target/results/demo.txt
	cmp target/results/demo.txt results/demo.txt
	$(PYTHON) -m model explore --json target/results/model.json
	cmp target/results/model.json results/model.json
	$(CUTS) replay counterexamples/*.txt
	$(PYTHON) -m model replay counterexamples/*.txt

claims:
	$(PYTHON) tools/report.py
	$(PYTHON) tools/figure.py
	$(PYTHON) tools/claims.py

verify: python
	$(PYTHON) tools/proofs.py
	$(PYTHON) tools/check_trusted.py

demo: build
	@$(CUTS) demo $(RUN)

python:
	@$(PYTHON) -c 'import sys; sys.exit(sys.version_info < (3, 11) and "This needs Python 3.11 or newer.")'

build:
	@command -v cargo > /dev/null || { echo "This needs Rust, see https://rustup.rs"; exit 1; }
	@cargo --version >&2
	@test -x target/release/power-cuts || echo "Building, which takes a minute or two the first time." >&2
	@cargo build --quiet --locked --release --package power-cuts

firmware: python
	$(PYTHON) tools/size.py

page:
	cd page && rustup target add wasm32-unknown-unknown
	cd page && cargo test --quiet --locked
	cd page && CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(CURDIR)=." cargo build --quiet --locked \
		--release --target wasm32-unknown-unknown
	mkdir -p target/page
	cp page/index.html page/page.css page/page.js page/device.js target/page
	cd page && cp "$${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/page.wasm" ../target/page/swap.wasm
	cd page && cp "$$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" ../target/page/licences.html
	node page/test.mjs target/page/swap.wasm
	@echo "To see it: $(PYTHON) -m http.server --directory target/page"

core: build
	$(PYTHON) tools/core.py

lines: python
	$(PYTHON) tools/lines.py

faults: python
	$(PYTHON) tools/faults.py

results: python build
	$(CUTS) explore --json results/cuts.json
	$(CUTS) cost > results/cost.txt
	$(CUTS) counterexamples counterexamples
	$(CUTS) demo $(RUN) > results/demo.txt
	$(PYTHON) -m model explore --json results/model.json
	$(PYTHON) tools/proofs.py --write
	$(PYTHON) tools/size.py --write
	$(PYTHON) tools/core.py --write
	$(PYTHON) tools/lines.py --write
	$(PYTHON) tools/report.py --write
	$(PYTHON) tools/figure.py --write
	$(PYTHON) tools/faults.py --write
	$(PYTHON) tools/report.py --write
	$(PYTHON) tools/claims.py
