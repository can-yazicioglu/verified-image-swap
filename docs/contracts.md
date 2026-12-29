# What flash promises

A proof about flash is only as good as its idea of what a power cut leaves behind. This page says what
the proofs here assume, what the manuals of real parts say about it, and what that leaves to do for
whoever uses the library. The numbers in square brackets are rows of [sources.md](sources.md).

## Common ground

A sector is a row of write units. Erasing a sector sets every unit to all ones. A unit can be
programmed once after an erase. What is not being written or erased stays as it is. An erase that gets
through repairs whatever a cut has left in the sector. For a cut in an erase an application note says
so [7].

| A power cut during | leaves behind |
|---|---|
| the erase of a sector | any content in every unit of it, each on its own |
| a program step | any content in that unit, which may also look finished or untouched |

A driver error is treated like a power cut: the operation may have done anything to the unit or sector
it was working on, and the run is over. A reset in the middle of a step, for example by a watchdog,
counts as a power cut as well. In the code this is `erased`, `cut_in_erase`, `programmed` and
`cut_in_program` in [`src/model.rs`](../src/model.rs), and the trait `Flash` in
[`src/flash.rs`](../src/flash.rs).

Many systems count on a checksum to find what a cut has left, for example VeriBetrKV [59] and the smart
cards in [23]. Nothing here does.

## The three contracts

| Contract | May a unit be programmed again after a cut? | Does a unit that was cut always read the same? |
|---|---|---|
| **C1**, zero again | With zeros, if a program step on it was cut and it still reads as erased | Yes, until the next erase or program step |
| **C2**, one attempt | Not before the next erase | Yes, until the next erase |
| **C3**, unsteady reads | Not before the next erase | No, every read can show anything |

C1 promises the most and C3 the least. Under C3 a new attempt needs an erase, and a cut in that attempt
leaves the unit unsteady again, whatever it held before. None of the three layouts holds there, and [no
other code does](proof.md#why-no-code-survives-unsteady-reads) that goes only by what the flash shows.

C1 and C2 are the two cases of `Contract` in `src/model.rs`. Nobody can see from the content whether a
unit has had its attempt, so the model keeps for each unit what has happened to it since the last
complete erase: nothing, a program step, a program step that was cut, or an erase that was cut. C3 is
not in this file, because the library is not proved under it. Both searches cover it, see section 1 of
the [specification](specification.md#contracts).

What a chip does with a program step that the contract forbids is left open. In the two searches such a
step leaves anything, and it may report success. On a chip that refuses it with an error L1 loses no
image, but the device may never start again, see
[layouts.md](layouts.md#l1-one-mark-per-copy-and-a-flag).

C1 asks for less than one might expect. It says nothing about zeros over a unit that reads as anything
but erased, over one that was programmed with all ones, or after an erase that was cut, because L1 does
not need any of that.

Where a layout holds, the library never copies a unit that was cut while it worked. It erases every
sector before it fills it, and as long as the marks are right, it reads only complete copies. So only
the marks have to cope with half-finished units, and only they need steady reads. This is proved as
well, for images that have no such unit when the swap is asked for (`images_are_whole` in
[`src/swap.rs`](../src/swap.rs) and [`src/trial.rs`](../src/trial.rs)). If a part does not keep the
first promise, its marks can still lie in another memory that does, such as FRAM, with a driver that
maps their sectors to it. Cuts while the application writes to slot B are a matter for the
[application](#a-new-image).

## What manuals say

The contracts are models, not data sheets. Six manuals were read for the rules that matter here, rows 1
to 6 of [sources.md](sources.md#manuals-and-measurements). They are no survey: these parts were taken
because their rules differ. A longer list, with the write rules of 19 models and the sections of the
manuals, belongs to the tests of embassy-boot [42]. Flash that lets bits be cleared again at any time
is missing here, for example that of the STM32F4 or serial NOR chips [42]. There L1 may set a mark
again, and it still counts on steady reads.

What they say about the two promises of the [README](../README.md), after an erase or a program step
that did not finish:

| Part | 1. Steady reads | 2. No other damage |
|---|---|---|
| STM32L47x to L4Ax [1] | Not said | Not said: the content of the flash is not guaranteed after a reset |
| STM32U5 [2] | Not said | Only what was being accessed is not guaranteed after a power-down or a reset |
| STM32H743 [3] | Not said | Not said: the content of the flash is not guaranteed after a reset |
| Renesas RA6M4 [4] | Not said: data in the area is undefined and should not be read | Not said: the flash can be damaged if the supply leaves its range |
| Nordic nRF52840 [5] | Not said: a page is undefined after an incomplete partial erase | Only this page is named |
| Infineon XMC4500 [6] | No, a page can read differently under other conditions | Not for the erase of a logical sector: a cut one can make its whole physical sector unreadable |

And about a second program step on a unit, with the contract that has this rule:

| Part | Second program step | Contract |
|---|---|---|
| STM32L47x to L4Ax [1] | Refused, unless the new value is all zeros | C1 in part |
| STM32U5 [2] | Refused, unless the new value is all zeros and the old one is not. After a system reset during a write the page has to be erased first | C1 in part, less than C2 after such a reset |
| STM32H743 [3] | Advised against, since the check bits can become wrong | C2 |
| Renesas RA6M4 [4] | Not possible without an erase, after which data flash can read as anything | C2 |
| Nordic nRF52840 [5] | A word can be written twice between two erases | More than C2, but not C1 |
| Infineon XMC4500 [6] | A page can be programmed once, with an exception for a marker inside the page | C2 |

So none of the six manuals promises everything that C1 or C2 asks for. In detail:

- **Steady reads.** The manual of the XMC4500 describes a marker that is programmed after each
  operation, and it warns that the marker itself can become unreadable later. Reads with a margin do
  not settle it either [6]. An application note on NOR flash says that the data read cannot be trusted
  after a loss of power during an erase [7]. And the code of ST for the emulation of an EEPROM gives a
  potential instability of a unit that reads as erased as the reason why it writes zeros there after
  each reset [9]. All three layouts rely on steady reads. So whoever builds on them has to test the
  part at hand.
- **Zeros over a unit that was cut.** Many parts take zeros a second time [42]. But none of the six
  manuals says that the exception for zeros also holds after a cut. The one for the U5 asks for an
  erase after a system reset that has cut a write, because the place may no longer be writable, and
  leaves open whether the chip reports that [2]. On two lines of the STM32G0 zeros fail over a double
  word that was programmed with all ones [10]. C1 does not ask for this case, but it shows that a unit
  that reads as erased can refuse zeros. With the two writes of the nRF52840 [5], L1 is covered for one
  cut in each mark, but not for two. (Two cuts in a row are a known failure in the tests of
  embassy-boot as well [42].)
- **Zeros in practice.** An application note of ST counts on them all the same: on the L4, the U5 and
  ten other series its software writes them over units that fail their check after a power failure, and
  leaves a unit alone if that fails [8]. In the tests of this software some units that a cut had hit
  took no data any more, although they could read as erased, and zeros were the remedy [9]. On NAND
  chips an erase that was cut makes later program steps in the same block unreliable [14]. Measurements
  on a microcontroller at low voltage show that each further attempt adds to what the last one has done
  [15], which speaks for C1.
- **The rest of the flash.** Two manuals say that the content of the flash is not guaranteed after a
  reset, and do not limit this to the unit or the page that was being worked on [1, 3]. For the L4 the
  application note of ST does limit it [8]. The application note on NOR flash gives a reason for damage
  elsewhere: cells that were erased too far leak. With a very low probability other cells in the same
  physical block are then read wrong, until the erase has been repeated [7]. If a request was cut in an
  erase and does not count, the library does not repeat this erase before the next request.
- **The cut itself.** Two manuals put a loss of the supply during an operation outside the allowed
  operating conditions [4, 6].

## Bits that read differently each time

They have been seen, and others had to deal with them:

- Power-fail tests of the file system JFFS found unstable bits after an erase that was cut, on many
  types of flash chips. They can show the right value by chance, and to read the whole block several
  times did not find them reliably. So JFFS2 marks each block when its erase is complete [11].
- A developer of UBIFS describes the same for NAND flash after a cut in a program step. The page can
  look empty and still corrupt what is written there next, and a checksum that is right once can be
  wrong at the next read. So since 2011 UBIFS cleans up every block that a cut may have hit, also one
  that looks good [49].
- Measurements on a microcontroller show cells that change from read to read, after erase and program
  operations that a command had stopped early [12, 13]. One of these papers uses them as a source of
  random numbers [13].
- They have been used in an attack. A counter in RFID tags was kept in two slots of EEPROM. Writes that
  were cut at chosen moments left bits that read as 1 or as 0 by chance, and that was enough to set the
  counter back [45].
- The proof of SCFTL lets a page that was not synchronised hold anything after a crash, and each read
  returns what is there [24]. The one of Flashix assumes that there are no unstable bits, and that a
  power cut does not corrupt data [21]. These are close to the two promises of the
  [README](../README.md). The test flash of littlefs v3-alpha has a mode that makes unstable bits [48].

## What other software does

- wolfBoot sets its marks by programming the same place again, and it has several modes for flash that
  does not allow this. For the one with two copies its manual warns that the swap is not safe against a
  loss of power. For a journal in one sector it names very unlikely cases in which a loss of power
  leaves the journal corrupted, and offers two sectors in turn against them [46].
- In the simulator of MCUboot a byte that was torn may be written once more with the same value [40],
  which is close to C1.
- The specification of littlefs says that the bit which shows a new commit can look unchanged after an
  attempt to program it. So each commit can carry a checksum of the erased flash behind it, to make
  sure that only erased bytes are programmed [47].
- `NorFlash`, an interface for flash drivers in Rust, says what a loss of power may do: what was being
  written or erased is undefined, and the rest of the page is unchanged. No word is written twice [60].
  This is close to C2. A second trait, `MultiwriteNorFlash`, allows a second write to the same word,
  which can only turn ones into zeros. Nothing is said about steady reads. A driver for `NorFlash` can
  serve this library if the part keeps both promises of the [README](../README.md).
- The key-value store of Wasefire names steady reads as a precondition [61].
- SQLite assumes the second promise of the [README](../README.md) for disks, under the name powersafe
  overwrite [58].

## What an integrator has to do

These are the points that came up here. A real part can ask for more.

### The dependency

The crate `image_swap` comes from the package `verified-image-swap`, which is not on crates.io. It was
built and proved with Rust 1.100.1. These lines in `Cargo.toml` bring it in:

```toml
[dependencies.verified-image-swap]
git = "https://github.com/can-yazicioglu/verified-image-swap"
tag = "v1.2.0"
```

### The calls

A driver implements the trait `Flash`, five small functions as in
[firmware/src/main.rs](../firmware/src/main.rs). Then the factory, the boot loader and the application
need one call each:

```rust
use image_swap::{Slots, Swap};

// Error is a type of your own. Two slots of six sectors each
let slots = Slots { a: 16, b: 22, scratch: 28, len: 6 };
// Two logs and a pointer
let swap = Swap::with_two_logs(&flash, slots, [29, 30], 31)
    .ok_or(Error::Sectors)?;

// Factory, until it gets through
swap.format(&mut flash)?;

// Boot loader, at each power-on
// Start slot A only after Ok
swap.boot(&mut flash)?;

// Application, to ask for the swap
swap.request(&mut flash)?;
```

### The driver

`erase` and `program` return `Ok` only when the operation is complete, not when it has begun. If its
power-fail comparator is on, the nRF52840 writes nothing while the supply is low [5], so there the
driver has to look whether the step was done. A step that fails is not repeated in the driver, because
C2 allows one attempt only. While a call of the library runs, nothing else writes to the flash. A boot
makes all copies that are left in one call, so a watchdog that runs has to be fed in the driver. `read`
has to show the flash itself. Where a cache can still hold what was there before an erase or a program
step, the driver clears it [1, 3, 4]. A separate flash chip can go on with a step when only the
processor is reset. So the driver waits until the chip is ready before the first read, as the one in
Zephyr does [50].

The library takes a unit that reads as all ones for erased. If an erase sets the bits of a part to
zeros, the driver inverts everything that it reads and writes. The data flash of the RA6M4 can show
anything after an erase [4]. There the driver always has to ask the chip whether a unit is blank, and
to return all ones if it is.

After a system reset that cut an erase or a program step, the STM32U5 wants the same page erased before
any other step [2]. With L2 the driver can do this before the first call of the library, because
nothing else of value stands in this page. With L1, L3 and `Trial` other marks would go with it, so
there such a reset is not covered.

### Check bits

Many parts add check bits to each unit and report an error when a unit that was cut is read. A driver
must not pass this error on. A boot that needs the unit would end there, and so would every later one,
which is not covered by "any finite number of cuts". The driver returns a fixed content instead, so
that the unit reads the same every time. On some parts a failed check is no error of the read but an
interrupt, for example on the STM32L4 [1], or a bus error, as on the STM32H743 [3], and then the
handler has to see to this. It works only if the check fails every time. A unit that passes it now and
then shows two contents, which neither C1 nor C2 covers. ST says that the check bits of its parts are
not designed for a reliable detection of steps that were cut [8]. So they alone do not make the reads
steady.

With L2 and L3 this content should be all ones. On some parts a unit that was erased fails the check as
well [46], and an erased unit has to read as all ones, or the library takes every mark for one that is
set. With L1 all ones are right only if the unit still takes zeros. Otherwise the driver returns
something else, for example all zeros, but it asks the chip first whether the unit is just erased.

The library copies images through the same `read`. If a unit of an image fails its check for another
reason, such as wear, the copy holds the fixed content with check bits that are right, and the error
cannot be seen any more. Only a check of the whole image, such as a signature, still finds it.

### The supply

In the model a run ends with the cut. A real supply falls slowly, and a processor that gets too little
of it can execute instructions wrongly and corrupt the flash. The data sheet of the ATmega8A warns of
this, and one of its remedies is to hold the chip in reset, for example with the brown-out detector
[16]. The reset has to come while the processor and the flash still work.

### Three programs

The factory, the boot loader and the application have to name the same slots, the same layout with the
same sectors for the marks in the same order, and units of the same size. They also need versions of
the library that keep the marks in the same way, as 1.0.0, 1.1.0 and this one do. Nothing in the flash
says what the others have named.

`Swap` and `Trial` do not mix either. What a finished swap leaves in the marks looks to `Trial` like an
image on trial, and its first boot would bring the old image back. A `format` in the same sectors is no
way out, because a cut in it can cost an image. So a device that changes from `Swap` to `Trial` needs
three other sectors for the marks of `Trial`. `format` has to get through there while no swap is due,
and before the new boot loader runs for the first time.

### The factory

`format` prepares the marks. It has to get through before the first boot. The device cannot tell
whether it did, because what a cut leaves behind can look like a swap that is due. So it is repeated
until it returns without an error, as in the two theorems. After that it must not run again. If it was
cut, the next boot could take what is left for a swap, and if a swap was due, it would be forgotten. In
both cases slot A can hold parts of both images for good. A chip that was only erased is no substitute:
with L2 each request then returns without an error, and nothing is ever swapped. `Floor` has a `format`
of its own. Without it the lowest version can be any number, and then no image may run. A second one
sets it back to 0.

### An error

After an error of any function of the library the device restarts, as after a power cut. If it was the
boot, slot A can hold parts of both images. So the boot loader must not start it, and the next boot
goes on.

### A new image

The application writes it to slot B after a boot that returned without an error, and asks for the swap
when the image is complete. It erases each sector of the slot before it writes there, also one that
reads as erased. A swap programs every unit that it copies, even if it holds nothing but ones. If the
power fails while the application writes, it erases the sector that was hit and writes it again, also
if it reads right. From the request on it leaves both slots alone until the next boot. It never writes
to slot A, to the scratch sector or to the marks. The library has no part in this. Its promises hold
for whatever the slots contain when the request is made.

With `Trial` the application also waits until its own confirmation has got through. Until then slot B
holds the old image, the only one to go back to.

### A request that was cut

It counts in full or not at all, and the next boot may already have carried it out. What that boot
returns does not settle it, because it can be cut as well, right after its last mark. An application
that simply asks again can bring the old image back. So it first looks at the image that runs, for
example at its version, and asks only if the new one still waits in slot B.

With `Trial` an image that has failed waits there as well. So the application counts the trials of each
image in flash, before it asks, and gives up after a few. Otherwise an image that never works is tried
for ever. That `boot` has returned `WentBack` is not enough to go by, because a cut can take this
answer away.

### A new image on trial

With `Trial` in place of `Swap` the new image has to call `confirm` as soon as it knows that it works,
and before that it must not change anything that the old one needs. What counts as working is for the
application to say. Until the confirmation has returned without an error, the next boot may bring the
old image back. A power cut looks the same to the device as a crash. An image that hangs is only found
out by a watchdog, which the boot loader starts before it starts an image on trial. One that goes on
and never confirms itself needs a limit of time. As long as it has not confirmed itself, its `request`
returns without an error and changes nothing.

These are the calls, together with the [lowest version that may
run](layouts.md#the-lowest-version-that-may-run):

```rust
use image_swap::{Floor, Trial, Tried};

let trial = Trial::new(&flash, slots, [29, 30], 31)
    .ok_or(Error::Sectors)?;
// Three sectors that nothing else uses
let floor = Floor::new(&flash, [32, 33], 34)
    .ok_or(Error::Sectors)?;

// Factory, until both get through
trial.format(&mut flash)?;
floor.format(&mut flash)?;

// Boot loader, at each power-on. The function
// version_in is your own. It checks the image in
// this slot, and a bad one has no version
let tried = trial.boot(&mut flash)?;
let in_a = version_in(&mut flash, slots.a)?;
let kept = match tried {
    Tried::OnTrial => {
        version_in(&mut flash, slots.b)?
    }
    _ => in_a,
};
// If the old image has gone bad, the new one
// can still start
if let Some(version) = kept {
    floor.raise(&mut flash, version)?;
}
if let Some(version) = in_a {
    if floor.allows(&mut flash, version)? {
        start(slots.a);
    }
}
restart();

// Application, once it knows that it works.
// Without a trial this changes nothing
trial.confirm(&mut flash)?;
// Now slot B is free for the next image. Once it
// is complete there
trial.request(&mut flash)?;
```

`Floor` cannot see whether something else uses its three sectors. The other two check only their own.
It can be used with `Swap` as well. But there no old image comes back, so the application has to ask
`allows` about a new image before it asks for the swap, or nothing may start any more. The largest
version is 4,294,967,294 (`Floor::LARGEST`). An image with the one number above it never starts.

### Wear

Each swap erases the scratch sector once for each sector of an image, and a sector of slot A only once.
With 64 sectors for an image and a part that allows 10,000 erases of a sector, the scratch sector lasts
for 156 swaps. The marks can wear out before it. L2 spreads one erase for each copy over three sectors,
so each of them gets slightly more than the scratch sector. L3 erases its pointer twice for each swap,
once more for each boot after a cut, and once more for each further log that it has to open. Without
cuts and with room for all marks in one log this is more than the scratch sector gets only if an image
has a single sector. `Trial` erases the pointer three times for each trial. If the old image comes
back, the scratch sector is erased twice for each sector of an image.

### Sizes

All sectors have the same size. A unit is what one call of `program` writes, and it can consist of
several pieces of the part. With L1 one sector has to hold three units for each sector of an image. L2
and L3 fit images of any size. They store numbers, so their units need at least four bytes, and L3
needs at least two units in a sector. The functions `with_...` and the `new` of `Trial` and `Floor`
return `None` if the sectors do not fit. A `Swap`, a `Trial` and a `Floor` have to come from them,
because the proofs count on what they check.

## Testing a part

Nothing of this was done here. A test that speaks for C2, for one part with its supply and its driver,
has to

- cut the supply itself, not only the reset line, during erases and during program steps, at moments
  spread over the whole operation,
- read each unit that was cut many times, at the lowest and at the highest supply voltage and
  temperature of the device, and again after days and after ageing in an oven, because data can read
  well after a cut and fade later [6, 14],
- compare all other sectors with what they held, above all those in the same physical block,
- after a cut in a program step, compare the other units of the same sector as well, above all those
  that were programmed before it (L1 and L3 count on them, L2 does not),
- erase each sector that was hit once more, also after cuts in several such erases in a row, and see
  that all its units then read as erased, take a program step and keep it,
- do all this again with sectors that were erased as often as the device will ever do it.

For C1 it also has to set the same mark again after the cut, with a cut in that step as well, and to
see whether the mark then reads as set every time. One unit that reads differently, or one change
elsewhere, rules out C1 and C2 for this part. Good runs only make them likely.

## Left out of all contracts

- What a processor does while its supply falls, see above [16].
- Damage outside the sector or unit that was being worked on. At least four of the manuals leave room
  for it, and on NAND chips with several bits in a cell a cut can damage what an earlier program step
  had completed [14].
- Wear. A sector that has been erased too often does not keep any of these promises.
- Faults that somebody causes on purpose, for example by disturbing the supply so that a step goes
  wrong. An attacker who only cuts the power is covered as long as the part keeps its contract for cuts
  at chosen moments as well. The RFID tags in [45] did not.
