# make check     tests, both searches and the claims of the README, without Verus
# make verify    the proofs
# make demo      one power cut loses an image, step by step. RUN=file tells another run
# make firmware  the size on two instruction sets
# make lines     how much code and how much proof
# make faults    plants every fault and sees which checks notice (almost half an hour)
# make results   runs all of it and writes results/ and the pages and figures that are made from it
#                (half an hour)
#
# If there is a file for it in results/, a target compares what it finds with that file and fails if it
# is not the same. Only `make results` writes these files.
#
# Most of them need rustup, which fetches the pinned Rust, and Python 3.11 or newer. `make verify` also
# needs curl and unzip, to download Verus once (40 MB). The first time `make firmware` fetches two more
# targets of Rust, and `make lines` builds a tool from the source code of Verus.

PYTHON = python3
CUTS = cargo run --quiet --locked --release --package power-cuts --
RUN = counterexamples/L1_C2_image-lost.txt

.PHONY: check test search claims verify demo firmware lines faults results python build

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
	@cargo --version > /dev/null
	@test -x target/release/power-cuts || echo "Building, which takes a minute or two the first time."
	@cargo build --quiet --locked --release --package power-cuts

firmware: python
	$(PYTHON) tools/size.py

lines: python
	$(PYTHON) tools/lines.py

faults: python
	$(PYTHON) tools/faults.py

results: python build
	$(CUTS) explore --json results/cuts.json
	$(CUTS) cost > results/cost.txt
	$(CUTS) demo $(RUN) > results/demo.txt
	$(CUTS) counterexamples counterexamples
	$(PYTHON) -m model explore --json results/model.json
	$(PYTHON) tools/proofs.py --write
	$(PYTHON) tools/size.py --write
	$(PYTHON) tools/lines.py --write
	$(PYTHON) tools/report.py --write
	$(PYTHON) tools/figure.py --write
	$(PYTHON) tools/faults.py --write
	$(PYTHON) tools/report.py --write
	$(PYTHON) tools/claims.py
