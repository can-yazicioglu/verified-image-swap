# What flash promises

A proof about flash is only as good as its idea of what a power cut leaves behind. This page says
what the proofs here assume, in words and in code, and what the manuals of real parts say about it.
The numbers in square brackets lead to [sources.md](sources.md).

## Common ground

A sector is a row of write units. Erasing a sector sets every unit to all ones. A unit can be
programmed once after an erase. What is not being written or erased stays as it is.

| A power cut during | leaves behind |
|---|---|
| the erase of a sector | any content in every unit of it, each on its own |
| a program step | any content in that unit, which may also look finished or untouched |

A driver error is treated like a power cut: the operation may have done anything to the unit or
sector it was working on, and the run is over. In the code this is `erased`, `cut_in_erase`,
`programmed` and `cut_in_program` in [`src/model.rs`](../src/model.rs), and the trait `Flash` in
[`src/flash.rs`](../src/flash.rs).

## The three contracts

| | May a unit be programmed that was cut? | Does a unit that was cut always read the same? |
|---|---|---|
| **C1**, zero again | Yes, with zeros, if it still reads as erased | Yes, until the next erase or program step |
| **C2**, one attempt | No, not before the next erase | Yes, until the next erase |
| **C3**, unsteady reads | No, not before the next erase | No, every read can show something else |

C1 promises the most and C3 the least. C1 and C2 are the two cases of `Contract` in `src/model.rs`.
Nobody can see from the content whether a unit has had its attempt, so the model keeps a flag for
each unit that the code cannot read. C3 needs no code of its own here, because the theorem about it
covers all code at once. Its definitions are in
[`src/limits/any_code.rs`](../src/limits/any_code.rs).

C1 asks for less than one might expect. It says nothing about zeros over a unit that reads as
anything but erased, because the textbook layout does not need that.

## What manuals say

The contracts are models, not data sheets. This is where a few parts stand, as far as their manuals
say it. All of them were read on 22 December 2026.

| Part | Second program step on a unit | After an operation that did not finish | Nearest |
|---|---|---|---|
| STM32L47x to L4Ax [1] | Refused, unless the new value is all zeros | The content is not guaranteed after a reset | C1 in part |
| STM32U5 [2] | As above | After a write that a reset has cut, the page must be erased first | C2 |
| STM32H743 [3] | Advised against, since the check bits can become wrong | The content is not guaranteed after a reset | C2 |
| Renesas RA6M4 [4] | Not possible without an erase | Data in an area where an operation was suspended is undefined and should not be read | C2, reads open |
| Nordic nRF52840 [5] | A word can be written twice between two erases | A page is undefined after an incomplete partial erase | between C1 and C2 |
| Infineon XMC4500 [6] | A page can be programmed once | A page can look erased, look finished, hold garbage, or read differently under other conditions | C3 |

Two things stand out.

- The exception for zeros speaks of an address that has been programmed. None of these manuals says
  that it also holds after a program step that was cut, and the one for the U5 says the opposite.
- None of these manuals promises that a unit reads the same every time after a cut. Measurements on a
  microcontroller show cells that do not, after erase and program operations that were stopped early
  [7, 8]. One of these papers uses them as a source of random numbers [8]. So the promise that cannot
  be replaced is one that is not made in writing, and whoever builds on it should test the part at
  hand.

## What a driver can do

Many parts add check bits to each unit and report an error when a unit that was cut is read. If a
read keeps failing, every boot ends at the same place, and that is not covered by "any finite number
of cuts". A driver can return a fixed content instead, for example one that is not all ones. Then
the unit reads the same every time, and the layouts can deal with it.

The copy of an image never reads a unit that was cut: every sector is erased before it is filled
again, and only complete copies are read. Only the marks have to cope with half-finished units.

## Left out of all contracts

- Damage outside the sector or unit that was being worked on. The XMC4500 manual names a case [6].
- Wear. A sector that has been erased too often does not keep any of these promises.
- Data that reads well after a cut and fades later [6, 9].
- Faults that somebody causes on purpose, for example by disturbing the supply.
