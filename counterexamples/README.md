# Runs in which something goes wrong

Each file here is a run of the library, from the first power-on to the failure. Its name gives the
layout, the contract and what goes wrong: `image-lost`, or `forbidden-step` for a program step that the
contract does not allow. There is one file for each cross in the figure of the [README](../README.md),
and one power cut is enough in each of them. For L1 a second file ends at the forbidden step itself.
One more file shows the same under C3 for `Trial`, the swap that has to be confirmed. The runs under C3
are the shortest there are. What breaks all three layouts there in the same way stands in
[layouts.md](../docs/layouts.md#with-unsteady-reads), and [a test](../sim/tests/unsteady_reads.rs)
plays it.

These runs have images of one sector. In `L1_C2_mixture.txt` they have two, and it shows what the loss
of an image can do to a device: slot A ends up with one sector of each, and the boot reports success.

`make demo RUN=counterexamples/L1_C2_mixture.txt` tells a run step by step, and
[results/demo.txt](../results/demo.txt) is this story for `L1_C2_image-lost.txt`. `make check` replays
all of them, on the compiled library and on the model in Python. The format is in the
[specification](../docs/specification.md#7-written-runs-counterexample-files).
