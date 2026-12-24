# make check     tests and both searches, without Verus
# make verify    the proofs
# make demo      one power cut loses an image, step by step. RUN=file tells another run
# make firmware  the size on two instruction sets
#
# All of them need rustup, which fetches the pinned Rust, and Python 3.11 or newer. `make verify` also
# needs curl and unzip, to download Verus once (40 MB).

PYTHON = python3
CUTS = cargo run --quiet --locked --release --package power-cuts --
RUN = counterexamples/L1_C2_image-lost.txt
VERUS = $(shell tools/get-verus.sh)

.PHONY: check test search verify demo firmware build

check: test search
	@echo "All checks passed. The proofs have a check of their own: make verify"

test: build
	cargo test --quiet --locked
	$(PYTHON) -m unittest --quiet model.test_model

search: build
	$(CUTS) explore
	$(PYTHON) -m model explore
	$(CUTS) replay counterexamples/*.txt
	$(PYTHON) -m model replay counterexamples/*.txt

# --no-cheating refuses assume, admit and trusted bodies everywhere but in code that is marked as
# trusted. The notes on triggers that Verus has chosen by itself are left out.
verify:
	$(VERUS) --crate-type lib --no-cheating --triggers-mode silent src/lib.rs
	$(PYTHON) tools/check_trusted.py

demo: build
	@$(CUTS) demo $(RUN)

build:
	@test -x target/release/power-cuts || echo "Building, which takes a minute or two the first time."
	@cargo build --quiet --locked --release --package power-cuts

firmware:
	$(PYTHON) tools/size.py
