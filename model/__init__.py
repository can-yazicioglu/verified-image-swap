"""A model of the image swap, searched for every sequence of power cuts.

It was written from the specification, docs/specification.md, and shares no code
with the search in `sim/`. All section numbers refer to the specification.

    flash          units, contracts, and what a power cut leaves (sections 1 and 5)
    layouts        the program with the layouts L1, L2, L3 and Trial (sections 2 and 3)
    wrong_layouts  the layouts that are known to be wrong (section 6)
    sectors        numbers for sector contents, so that a state is a short tuple
    calls          the steps of every call, recorded once and used often
    graph          every run as a path in a graph, with the checks of section 4
    trial          these checks for a swap that has to be confirmed
    search         verdict, number of states, fewest cuts and shortest runs
    runs           shortest runs as text (section 7)
    replay         repeats such a text on a flash of its own
    floor          the lowest version that may run, and every cut in its life
    updates        trials and the lowest version used together, call by call

Commands:

    python3 -m model explore [--quick] [--json FILE] [--runs FOLDER]
    python3 -m model replay [--steps] FILE...
    python3 -m unittest model.test_model
"""
