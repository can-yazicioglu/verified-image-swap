# What is proved, and how

The proofs are about the Rust code in `src/` that is compiled and run. They are part of the source
text, and a normal build leaves them out. `make verify` checks all of them.

## The statements

They hold for L1 under C1, and for L2 and L3 under C1 and C2. This is the table `holds_under` in
[`src/theorems.rs`](../src/theorems.rs). [layouts.md](layouts.md) describes the layouts, and
[contracts.md](contracts.md#the-three-contracts) the contracts.

- **Result.** A boot that returns without an error either had nothing to do, changed nothing and erased
  nothing, or it has exchanged the two images bit for bit. This is the promise of `Swap::boot`.
- **No loss.** Whatever a cut leaves behind, in a boot or in a request, is a state from which the next
  boot can go on. In each of these states both images are complete, spread over the slots and the
  scratch sector. This is part of `Swap::boot` and `Swap::request`.
- **No copy of half a step.** If no unit of the two images was cut when nothing was due, no copy reads
  one that was, however many cuts follow. The library reads such units only among its marks. See
  `images_are_whole` in [`src/swap.rs`](../src/swap.rs).
- **End.** A cut never throws the progress back. After any finite number of cuts one boot without a cut
  finishes the swap. See `Swap::boot` and `one_update`.
- **Life cycle.** At each power-on the device boots, and if the boot gets through, the application may
  write a new image to slot B, and then it may ask once. Nothing moves before the first request. When
  the next boot gets through, the two images that stood there have changed places if the request got
  through, and they are where they were if there was none. A request that was cut counts in full or not
  at all. Each cut takes at most one boot or one request, and after it the application can ask as
  before. See `Swap::request`, `any_life` and `leads_to`.
- **Trial.** A boot that puts the new image on trial has exchanged the images. If the new image
  confirms itself, they stay there until it asks for the next trial. If it does not, the next boot that
  gets through brings the old order back, bit for bit. A confirmation that was cut counts in full or
  not at all. See [`src/trial.rs`](../src/trial.rs) and `any_trials` in
  [`src/trial_theorems.rs`](../src/trial_theorems.rs).
- **Lowest version.** The number that `Floor` keeps never goes down, also if raising it is cut. If the
  boot loader uses it as [layouts.md](layouts.md#the-lowest-version-that-may-run) says, no image starts
  that is older than one that has started before without a trial, whatever else is written to the
  flash. See `raise` in [`src/floor.rs`](../src/floor.rs) and `whatever_is_written` in
  [`src/trial_theorems.rs`](../src/trial_theorems.rs).
- **Both together.** In any life in which new images of any version come in, this number is never in
  the way of an image that is kept. One on trial does not start only if it is older, or if its number
  is 4,294,967,295, which is [no version](layouts.md#the-lowest-version-that-may-run). See
  `any_updates` in the same file.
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
that got through: a new image, a part of one, or nothing. Then it asks for a swap if it wishes to. (The
list of its wishes stands at the start, but the theorem holds for every list, so the application can
also decide after a look at the flash.) The story ends with one more boot that gets through. What a
real application writes to sectors that the library does not use is left out. The function returns the
whole life, from one boot that got through to the next. Its head says what follows from each of these
days, that the application asked exactly when it wished to, and that a power-on is missing from the
list only if a cut has hit it. Both stories keep the value `swap` over every cut. It only says where
the sectors are, so a real device makes the same one again at each power-on.

The stories of trials and of updates are made in the same way. What happens to the images in a life
with trials stands in `is_a_life`, and the theorem about updates promises the same and more. In the
story of `whatever_is_written` all sectors but three can change in any way after each power-on.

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

Here `old(device)` is the device before the call and `final(device)` the one after it, `@` stands for
what its flash holds, `|||` for "or" and `==>` for "implies". `W` is the number of bytes in a unit.

## A power cut in the proof

A power cut is an operation on the flash that returns an error. It leaves its sector or unit in any
state that the contract allows (a torn write), and after it the flash cannot be used until the power
comes back. A cut between two operations leaves the same as a cut right before the second one, and a
cut after the last one leaves the same as a call that has returned. So the code has to hold its
promises on every early return, and that is all there is to it.

That every state a crash can leave must be one that recovery accepts is an old idea. For smart cards a
cut has been modelled as an exception, and functions say what holds after it, in Java Card and in C
(rows 32 and 33 of [sources.md](sources.md#earlier-proofs)). A proof about a secure coprocessor does
the same with restarts (row 29), and the proof of Flashix reduces crashes to operations of the flash
that fail (row 21). In Crash Hoare Logic, the logic of [FSCQ](https://github.com/mit-pdos/fscq), each
specification has a crash condition (row 28). In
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

## Why no code survives unsteady reads

Three more theorems are not about the library, but about what any code can do. They stand in
[`src/unsteady.rs`](../src/unsteady.rs).

Here, *code* is anything that goes only by what the flash shows after a power-on, and whose calls end.
It may write at every boot, for example write again what it has read. It may keep any number of copies,
let them vote, and check what it reads. It need not move the images either, a pointer to the one that
starts will do. A boot returns if no cut hits it. The code does *as asked* if this is true of all boots
that return:

- None of them gives up. Each has decided in which order the images are. For code that moves them this
  is the order in which they stand when the boot returns, judged by what the flash shows at this
  power-on, and if one is not complete then, the code has given up.
- If nobody asks between two of them, the images are in the same order after both.
- If the application asks right after the first one, the request gets through, and nobody asks again,
  they have changed places after the second one. If a cut hits this request, both orders are right.

The flash is kinder than the one of contract C3. All reads after one power-on agree, and the code may
write to any unit at any time, also without an erase. A cut can harm all units on which its step works,
which for an erase are those of its sector, and no others. What such a unit shows from then on, until a
step on it is complete, is one of these:

- *Unsteady*: anything, and it can be something else at each power-on. It can also be content that
  passes every check.
- *Steady*: anything, but always the same. This is the first promise.
- *Old or new*: what it could show before or what the step was to leave, and at each power-on it can be
  the other one.

That a cut can leave anything is the careful choice for a proof that the library survives. For a proof
that no code survives, it is not: a real cut may leave less, for example each bit at its old or its new
value.

**No code survives every number of cuts with unsteady reads** (`no_code_survives_unsteady_reads`). For
each code there is a life with a finite number of cuts and at most one request in which it does not do
as asked. This need not mean that an image is lost. With a pointer both stay whole, but a later boot
can start the other one, although nobody has asked again. How many cuts it takes depends on the code.
The theorem holds under C3 as well, and the third promise of C1 would not help.

The other two theorems are about code that keeps one bit, for example which image starts, and not about
code that copies images.

**More copies stand more cuts** (`more_copies_stand_more_cuts`). Code can keep `2k + 1` copies of this
bit. Each boot reads every copy once, takes what most of them show, and writes this to all of them, one
after the other. It does as asked as long as no more than `k` power-ons in a row are cut. So three
copies are enough if each cut is followed by a power-on without one. The theorem does not say that this
is the least number. The same can be done under C3, if each copy has a sector of its own, so that a cut
harms no more than one of them, and if anything but the one content counts as the other. Then a boot
must vote only once, because a second vote could come out differently, and each boot erases all copies,
also if nothing is due. To keep copies and repair them after a crash is an old idea (row 52 of
[sources.md](sources.md#what-storage-promises)), and so is a vote among `2f + 1` copies of which `f`
can be wrong (row 68). To repair only the copies that differ, as in row 52, is not enough here, because
a loose one can look right.

**In the two other cases a single unit is enough** (`one_unit_is_enough_otherwise`), and it holds the
bit. With steady reads the code writes only what a request wants. With old or new each boot also writes
back what it has read, and no cut can harm a bit while its own value is written over it. So on such a
flash steady reads are one way out, but not the only one. On flash that takes a new content only after
an erase, one unit in a sector of its own is still enough with steady reads, if each request begins
with an erase: erased means one order, and anything else the other. For old or new it is left open
there whether any code can do as asked. This is also what is left of C3 if no garbage ever passes a
checksum: a unit that was cut then shows its old content, its new one, or something that the code can
tell from both. No garbage passes, for example, if a cut leaves each bit at its old or its new value,
and each content is stored together with its complement, since every step here begins or ends with all
ones.

The idea of the first proof: suppose some code always does as asked, and call a flash *calm* if every
boot leaves the images in the same order until somebody asks. After a boot that returns the flash has
to be calm. Now the application asks. One step of the request brings the calm of the other order. The
power fails in this step, but the flash looks as if the step was complete. The calm has not come,
because the flash can still show everything that it could show before this step. The next boot sees
nothing wrong. If it returned, the images would be in the other order, and the flash would have to be
calm. So one step of this boot brings the calm, and the power fails in this step as well, and so on.

Each time think of the flash in which the step was completed, and let it go through the same later
boots and cuts. It stays calm, and the real one, which is never calm, can always look the same. At
first the two differ only in units of the step that was cut. There always is a unit that can show more
in the real one than in the calm one, since otherwise the real one would be calm as well. No two of the
calm ones have this unit in common, because each later cut hits its units in all of them. In the end
there are more of these flashes than units, which cannot be. The proof is in
[`src/calm.rs`](../src/calm.rs).

This says nothing about code that knows more than this flash shows, for example from a second memory.
To read a unit again until it looks the same twice does not help, because all reads after one power-on
can agree. The theorem says what can happen, not how likely it is. So random numbers do not help,
because they can be the same at each power-on. And code gains nothing if a boot may give up and restart
the device. If one of the next boots decides, take them together as one boot of the theorem, since the
flash can show the same after each restart. If none does, the device never starts again. Steps that the
application makes later in the same power-on, without a request, count as steps of the boot.

That there must be a single step that decides is an old idea, for example in the proof of Fischer,
Lynch and Paterson that a protocol for agreement can run forever if one process may stop (row 66 of
[sources.md](sources.md#what-storage-promises)). For boots that only read, Lamport proved something
close about registers that are read while they are written (row 63, page 26). That a request that was
cut may still count in the next boot that returns, but not later, has names in the theory of shared
memory, for example persistent atomicity. For a stricter rule, strict linearizability, Aguilera and
Frølund proved something close about registers with many readers (both in row 64). Golab proved a
result of the same kind for processes that agree on a value with test-and-set objects, and of which
each can crash on its own and come back (row 65). And crashes that wipe the memory of the nodes can
drive a network protocol into states that no run without a crash reaches (row 69).

## What is not proved

- **The images under C3.** That each of the three layouts can lose an image there after one cut is
  shown by runs, see [`counterexamples/`](../counterexamples).
- **From the kinder flash to C3.** The theorems about any code are proved for the flash that is
  described above. The step from it to C3 is made in words, and so is what stands there about copies
  that look right, about copies and single units in sectors of their own, and about checksums, random
  numbers, restarts and steps after a boot. The same goes for what
  [layouts.md](layouts.md#with-unsteady-reads) says about code whose boots change nothing when nothing
  is due.
- **One branch of L2.** If record 2 shows garbage, and the other two do not show which one is the
  newest, a boot does nothing. After a complete `format` only unsteady reads can lead there. A test and
  the search look after it.
- **Reads.** The proofs say nothing about reads of other sectors, which the simulated flash refuses.
- **Which image is right.** The proofs follow two images, whatever they contain. They do not know
  whether one is complete or signed, and its version is for them just the number in its first four
  bytes. So the boot loader of the stories checks no image. A real one leaves out a step if an image is
  bad, as in [the second example](contracts.md#a-new-image-on-trial). This is tested, not proved.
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
- For trials and the lowest version, the marked parts of
  [`src/trial_theorems.rs`](../src/trial_theorems.rs) and all functions below them, which tell the
  stories. The steps of these proofs are in `src/trial_lemmas.rs`.
- [`src/unsteady.rs`](../src/unsteady.rs), but only for the theorems about any code. The library does
  not depend on it.

The theorems need nothing else. Whoever wants to use what `Swap::boot` and `Swap::request` promise on
their own also has to read the heads of these functions in [`src/swap.rs`](../src/swap.rs) and the
definitions in them, such as `meaning` and `recoverable`. The same goes for the functions of `Trial`
and `Floor`.

All of these but the stories are marked with `#[verus::trusted]`, and Verus refuses a marked part that
depends on anything else in the crate. The stories call the swap, so they cannot carry the mark.
[results.md](results.md) counts the lines. There are more of them than lines of code. What a reader
gains is that neither the code nor the lines of proof have to be believed, and that the statements hold
for every size (an image can have up to a third of 2<sup>32</sup> sectors, and a sixth with `Trial`),
every content and any finite number of cuts. The module `src/witness.rs` tests the definitions: it
proves that a flash with all these properties exists, applies the theorems to it, says once more in
other words what the theorems promise for images of any length and what one boot and one request of a
swap promise on their own, and shows that a cut can do its worst, that each erase is counted and that
no contract allows another second attempt than the one that C1 names. The end of `src/calm.rs` and
`enough_copies` in `src/votes.rs` test the definitions for the theorems about any code.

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
