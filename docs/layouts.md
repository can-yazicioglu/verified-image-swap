# Three ways to keep the progress

The numbers in square brackets lead to [sources.md](sources.md).

The swap copies one sector at a time. For sector `i` of the two images there are three steps: slot A
to the scratch sector, slot B to slot A, the scratch sector to slot B. An image of `n` sectors needs
`3n` steps. Each step destroys what the one before it was copied from. So after a power cut the code
must know exactly how far it had come. It can repeat the last complete step only as long as the next
one has not begun.

The marks say how far it had come. The three layouts differ in what they ask of the flash and in how
many erases they need. In the pictures `F` is a unit that reads as erased, `0` one that is all zeros,
and `?` one that a cut has hit.

## L1, one mark per step and a flag

This is the textbook way: one write unit for each step, set to zeros when the step is complete.

```
marks   0 0 0 F F F F F F     three of nine steps are done
flag    0                     the marks count
```

A mark counts as set when it reads anything but erased. The flag has a sector of its own. It is set
only after the marks have been erased completely, and it is erased only while all marks are set.
Without the flag, the erase that prepares the next swap could be cut, and what it leaves behind
would look like a swap in progress.

- Holds under C1. Breaks under C2 after one cut: a mark that was cut can still read as erased. The
  next boot repeats the step and then has to program this unit a second time.
- Needs as many units in one sector as there are steps.
- Costs two erases of a mark sector for each swap, and none for a cut.

## L2, three records in turn

A record is a number: 0 when there is nothing to do, `k + 1` when a swap is due and `k` steps are
done. Each new record goes to the next of three sectors, which is erased first.

```
sector 0    4        the oldest, erased next
sector 1    5
sector 2    6        the newest: five steps are done
```

A cut can damage only the record that is being written. The other two follow one another, and that
tells which one is the newest, whatever the damaged one shows. After the last step the numbers start
again at 0, so there is always a record that follows.

- Holds under C1 and C2, because no unit is programmed twice without an erase.
- Costs one erase of a mark sector for every step, `3n + 1` for each swap.

## L3, two logs and a pointer

A log starts with its *base*, the number of steps that were done when it was opened. Each unit after
it is a mark for one more step. A pointer in a third sector says which of the two logs counts.

```
log 0     0 0 0 ? F F F F F      base 0, two marks, one that was cut
log 1     3 0 0 0 F F F F F      base 3, three marks: six steps are done
pointer   0                      log 1 counts
```

After a power-on the code cannot tell which units of a log had an attempt before the cut. So it never
writes on in the old log. It erases the other one, writes the progress into it as the new base, and
turns the pointer. While the pointer is being erased and written it can show anything, but at that
moment both logs are complete and say the same. If a log is full, the next one is opened in the same
way.

- Holds under C1 and C2, because every program step goes to a unit that this very boot has erased.
- Whatever the three sectors hold, it means something. There is no state that the code cannot read.
- Costs two erases of a mark sector for a request and two for each boot that has work to do, however
  many steps the swap has. This counts on room for all marks in one log. With less room every full
  log costs two more.

## What they cost

Erases of mark sectors, without those of the image sectors, which are the same for all three: `3n`
for a swap, and one more for each cut that hits a copy.

| | L1 | L2 | L3 |
|---|---|---|---|
| to prepare the marks once | 1 | 3 | 2 |
| for each swap | 2 | `3n + 1` | 4 |
| for each cut during a boot, at most | 0 | 1 | 2 |

The theorem `one_update` in [`src/theorems.rs`](../src/theorems.rs) proves an upper bound for the
sum, with any number of cuts. The bound is a little higher than this table, since it charges every
cut the most expensive operation it could have hit.

Under C2 an erase in every boot cannot be avoided by code that decides from its marks alone. If its
first operation on the marks was a program step, a cut could leave that unit looking untouched. The
next boot would see the same marks and start with the same step, which C2 no longer allows. This is
`first_op_has_to_be_an_erase` in [`src/limits/first_op.rs`](../src/limits/first_op.rs). It is not
known here whether one erase for each boot is enough, or whether L3 with its two is the best.

L3 is not presented as a new idea. Two banks that take turns are a common way to store records, and
the MCUboot project is discussing one for its own swap status [18].
