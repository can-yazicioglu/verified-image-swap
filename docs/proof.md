# What is proved, and how

The proofs are about the Rust code in `src/` that is compiled and run. They are part of the source
text, and a normal build leaves them out. `make verify` checks all of them.

## The statements

They hold for L1 under C1, and for L2 and L3 under C1 and C2. This is the table `holds_under` in
[`src/theorems.rs`](../src/theorems.rs). [layouts.md](layouts.md) describes the layouts, and
[contracts.md](contracts.md#the-three-contracts) the contracts.

- **Result.** A boot that returns without an error either had nothing to do and changed nothing, or it
  has exchanged the two images bit for bit. This is the promise of `Swap::boot`.
- **No loss.** Whatever a cut leaves behind, in a boot or in a request, is a state from which the next
  boot can go on. In each of these states both images are complete, spread over the slots and the
  scratch sector. This is part of `Swap::boot` and `Swap::request`.
- **End.** A cut never throws the progress back. After any finite number of cuts one boot without a cut
  finishes the swap. See `Swap::boot` and `one_update`.
- **Life cycle.** At each power-on the device boots, and if the boot gets through, the application may
  write a new image to slot B, and then it may ask once. Nothing moves before the first request. When
  the next boot gets through, the two images that stood there have changed places if the request got
  through, and they are where they were if there was none. A request that was cut counts in full or not
  at all. Each cut takes at most one boot or one request, and after it the application can ask as
  before. See `Swap::request`, `any_life` and `leads_to`.
- **Contract.** Every program step is one that the contract allows. No sector outside the given ones is
  changed, no index is out of range, no sum overflows, and nothing panics. This holds for all functions
  in `src/`, as long as the caller does [what is asked of
  it](contracts.md#what-an-integrator-has-to-do).
- **Price.** One update needs at most a certain number of erases. It is a sum: so many for the copies,
  for the marks, and for each cut. For L3 this counts on room for all marks in one log. See
  `one_update`.

The two functions `one_update` and `any_life` in [`src/theorems.rs`](../src/theorems.rs) put everything
together. They are programs that nobody runs. Each plays a story on a device whose power fails whenever
it likes, and the promise at its head is the theorem. In both stories `format` is repeated until it
gets through once. In the first one the application asks once, and the function returns whether this
request got through. In the second one the application writes what it likes to slot B after each boot
that got through: a new image, a part of one, or nothing. Then it asks for a swap if it wishes to. What
a real application writes to sectors that the library does not use is left out. The function returns
the whole life, from one boot that got through to the next. Its head says what follows from each of
these days, that the application asked exactly when it wished to, and that a power-on is missing from
the list only if a cut has hit it. Both stories keep the value `swap` over every cut. It only says
where the sectors are, so a real device makes the same one again at each power-on.

```rust
pub fn one_update<const W: usize, D: Device<W>>(
    device: &mut D,
    slots: Slots,
    layout: Layout,
) -> (got_through: bool)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        ({
            let (before, after) = (old(device)@, final(device)@);
            ||| exchanged(before, after, slots.a, slots.b, slots.len)
            ||| !got_through && in_place(before, after, slots.a, slots.b, slots.len)
        }),
        old(device).run().cuts_left == 0 ==> got_through,
        untouched_but(old(device)@, final(device)@, layout.used(slots)),
        // and a bound for the number of erases
```

## A power cut in the proof

A power cut is an operation on the flash that returns an error. It leaves its sector or unit in any
state that the contract allows (a torn write), and after it the flash cannot be used until the power
comes back. A cut between two operations leaves the same as a cut right before the second one, and a
cut after the last one leaves the same as a call that has returned. So the code has to hold its
promises on every early return, and that is all there is to it.

That every state a crash can leave must be one that recovery accepts is an old idea. For smart cards a
cut has been modelled as an exception that nobody catches, and functions say what holds after it, in
Java Card and in C (rows 32 and 33 of [sources.md](sources.md)). In Crash Hoare Logic, the logic of
[FSCQ](https://github.com/mit-pdos/fscq), each specification has a crash condition (row 28). In
[PoWER](https://www.usenix.org/system/files/osdi25-leblanc.pdf) it is a precondition of each write.
Here a cut is an error that is returned, and what holds after it is a promise of each function that can
be cut. For `Swap::boot` it says that the two images are as before or exchanged. That each state after
a crash is one that the specification allows is known as crash refinement (row 31).

The number of cuts is finite but not known. The model carries a counter that goes down with each cut
and that the code cannot see. That turns "after any finite number of cuts" into an ordinary loop that
ends.

## Why no image gets lost

The proof follows the two images instead of the sectors. What the flash means as a whole, two complete
images and whether they are to change places, is `Swap::meaning` (an abstraction function). After `k`
copies every part of an image has a *home*, the sector that holds it now. The next copy goes from one
home to a sector that is nobody's home, and only then the home moves. A cut in the copy damages a
sector that nobody needs. This part is in [`src/slots.rs`](../src/slots.rs) and does not depend on the
layout.

The marks are proved separately. The trait `Marks` in [`src/marks/mod.rs`](../src/marks/mod.rs) says
what the swap needs from them: when a mark is cut, the marks say `k` or `k + 1` copies, nothing else.
Each layout is proved to keep this under its contract.

## What is not proved

- **C3.** It is not in the proofs. That each of the three layouts can lose an image there after one cut
  is shown by runs, see [`counterexamples/`](../counterexamples). For other code there is [an argument
  in words](layouts.md#without-steady-reads).
- **One branch of L2.** If all three records show garbage, a boot does nothing. After a complete
  `format` only unsteady reads can lead there. A test and the search look after it.
- **Reads.** The proofs say nothing about reads of other sectors, which the simulated flash refuses.
  That no unit is copied that was cut while the library worked is [only
  tested](contracts.md#the-three-contracts).
- **Which image is right.** The proofs follow two images, whatever they contain. They do not know which
  one is newer, complete or signed.
- **Time.** Nothing is said about how long a boot takes, only about how many erases it needs. If the
  supply never lasts for one copy, no boot gets further.
- **The stack.** Nothing is said about how much of it the code needs.
- **16-bit cores.** Verus takes `usize` to have at least 32 bits.

## What has to be trusted

Verus proves that the code fits the definitions. Whether the definitions say the right thing is for the
reader to judge. These are the parts to read.

- [`src/model.rs`](../src/model.rs) and [`src/flash.rs`](../src/flash.rs): what flash does, what a cut
  can leave behind, and what it means that two images have changed places.
- `Slots` in [`src/slots.rs`](../src/slots.rs), and the heads of the two theorems in
  [`src/theorems.rs`](../src/theorems.rs) with the definitions before them.
- The stories of these theorems in the same file: the bodies of the two functions, and `exchange`,
  `live`, `format_until_done` and `boot_until_done`, which they call, with the ghost variables in which
  `live` writes down each day. Verus would accept a life that never touches the device and makes up its
  days, or one in which nobody ever writes a new image. The steps of the proofs that these stories need
  are in [`src/lemmas.rs`](../src/lemmas.rs), and nobody has to read them.

The theorems need nothing else. Whoever wants to use what `Swap::boot` and `Swap::request` promise on
their own also has to read the heads of these functions in [`src/swap.rs`](../src/swap.rs) and the
definitions in them, such as `meaning` and `recoverable`.

All of these but the stories are marked with `#[verus::trusted]`, and Verus refuses a marked part that
depends on anything else in the crate. The stories call the swap, so they cannot carry the mark.
[results.md](results.md) counts the lines of all parts together. There are more of them than lines of
code. What a reader gains is that neither the code nor the lines of proof have to be believed, and that
the statements hold for every size (an image can have up to a third of 2<sup>32</sup> sectors), every
content and any finite number of cuts. The module `src/witness.rs` tests the definitions: it proves
that a flash with all these properties exists, applies `one_update` and `any_life` to it with each of
the three layouts, says once more in other words what the theorems promise for images of any length and
what one boot and one request promise on their own, and shows that a cut can do its worst, that each
erase is counted and that no contract allows another second attempt than the one that C1 names.

These programs have to be trusted as well:

- Verus with its solver Z3 and its library `vstd`, which contains axioms about sequences, sets and
  arrays, and about functions of Rust such as `checked_mul`,
- the macro `verus!` from the crate `verus_builtin_macros`, which removes the proofs from the code that
  is compiled, and the Rust compiler,
- the driver behind the trait `Flash`, and the flash itself,
- `tools/check_trusted.py`, for the points in the next paragraph.

Nothing else is assumed. The proofs run with `--no-cheating`, which refuses `assume`, `admit` and
functions whose body is not checked. `tools/check_trusted.py` looks for such words in the marked parts,
where Verus would let them pass. It also refuses other marked parts than those above. And it looks for
code that the compiler would see in another way than the prover, for example a method for the prover
alone that hides one that is compiled, or a setting in `Cargo.toml` that brings in other code. Its
first lines list the ways that it knows. It is no proof that there are no others.
