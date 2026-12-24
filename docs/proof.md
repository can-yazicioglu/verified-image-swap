# What is proved, and how

The proofs are about the Rust code in `src/` that is compiled and run. They are part of the source
text, and a normal build leaves them out. `make verify` checks all of them.

## The statements

| | What it says | Where |
|---|---|---|
| Result | A boot that returns without an error either had nothing to do and changed nothing, or it has exchanged the two images bit for bit | `Swap::boot` |
| No loss | Whatever a cut leaves behind, in a boot or in a request, is a state from which the next boot can go on. In each of these states both images are complete, spread over the slots and the scratch sector | `Swap::boot`, `Swap::request` |
| End | A cut never throws the progress back. After any finite number of cuts one boot without a cut finishes the swap | `Swap::boot`, `one_update` |
| Life cycle | In any life of a device the images change places once for each request that got through. A request that was cut counts in full or not at all, and without a request nothing moves | `Swap::request`, `any_life` |
| Contract | Every program step is one that the contract allows. No sector outside the given ones is touched, no index is out of range, no sum overflows, nothing panics | all code |
| Price | One update needs at most so many erases, for any number of cuts | `one_update` |

The two functions `one_update` and `any_life` in [`src/theorems.rs`](../src/theorems.rs) put
everything together. They are programs that nobody runs. Each plays a story on a device whose power
fails whenever it likes, and the promise at its head is the theorem. The story itself is the body of
the function, with the loops that switch the power on again, so it belongs to what a reader has to
read.

```rust
pub fn one_update<const W: usize, D: Device<W>>(device: &mut D, slots: Slots, layout: Layout)
    requires
        layout.fits(old(device)@, slots),
        layout.holds_under(old(device).run().contract),
    ensures
        exchanged(old(device)@, final(device)@, slots.a, slots.b, slots.len),
        untouched_but(old(device)@, final(device)@, layout.used(slots)),
        // and a bound for the number of erases
```

## A power cut in the proof

A power cut is an operation on the flash that returns an error. It leaves its sector or unit in any
state that the contract allows, and after it the flash cannot be used until the power comes back.
So the code has to hold its promises on every early return, and that is all there is to it. The
number of cuts is finite but not known. The model carries a counter that goes down with each cut and
that the code cannot see. That turns "after any finite number of cuts" into an ordinary loop that
ends.

## Why no image gets lost

The proof follows the two images instead of the sectors. After `k` steps every part of an image has a
*home*, the sector that holds it now. A step copies one home to a sector that is nobody's home, and
only then the home moves. A cut in the copy damages a sector that nobody needs. This part is in
[`src/slots.rs`](../src/slots.rs) and does not depend on the layout.

The marks are proved separately. The trait `Marks` in [`src/marks/mod.rs`](../src/marks/mod.rs) says
what the swap needs from them: a mark that is cut says `k` or `k + 1` steps, nothing else. Each layout
is proved to keep this under its contract.

## What has to be trusted

Verus proves that the code fits the definitions. Whether the definitions say the right thing is for
the reader to judge. These are the parts to read.

- [`src/model.rs`](../src/model.rs) and [`src/flash.rs`](../src/flash.rs): what flash does, what a cut
  can leave behind, and what it means that two images have changed places.
- The two theorems in [`src/theorems.rs`](../src/theorems.rs), heads and stories, and `Slots` in
  [`src/slots.rs`](../src/slots.rs).

They are marked with `#[verus::trusted]`, and Verus refuses a trusted part that depends on anything
else in the crate. The module `src/witness.rs` tests the definitions: it proves that a flash with all
these properties exists, applies the theorem to it, and shows that a cut can do its worst.

Also trusted are Verus with its solver Z3, the Rust compiler, and the driver behind the trait `Flash`.
Nothing else is assumed: the proofs run with `--no-cheating`, which refuses `assume`, `admit` and
functions whose body is not checked, and `tools/check_trusted.py` looks for the same words in the
trusted files, where Verus would let them pass.
