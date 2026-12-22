# The proofs. Needs rustup, curl and unzip. Verus itself is downloaded once, 40 MB, and its hash is
# checked. To use another copy: make verify VERUS=/path/to/verus
VERUS = $(shell tools/get-verus.sh)

.PHONY: verify firmware

# --no-cheating refuses assume, admit and trusted bodies everywhere but in code that is marked as
# trusted. The notes on triggers that Verus has chosen by itself are left out.
verify:
	$(VERUS) --crate-type lib --no-cheating --triggers-mode silent src/lib.rs
	python3 tools/check_trusted.py

# How large the swap gets on a microcontroller. Fetches the standard library for two targets.
firmware:
	python3 tools/size.py
