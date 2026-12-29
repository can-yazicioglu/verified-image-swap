# Three ways to keep the progress

The swap copies one sector at a time. For sector `i` of the two images there are three copies: slot A
to the scratch sector, slot B to slot A, the scratch sector to slot B. An image of `n` sectors needs
`3n` copies. Each of them destroys what the one before it was made from. So after a power cut the code
must know exactly how far it had come. It can repeat the last complete copy only as long as the next
one has not begun. In the source code these copies are the steps of a job.

The marks say how far it had come. A mark takes one write unit, the smallest piece of flash that can be
programmed. The three layouts differ in what they ask of the flash and in how many erases they need.
C1, C2 and C3 are the [three contracts](contracts.md#the-three-contracts) for flash. In the pictures a
dot is a unit that reads as erased, `0` one that is all zeros, and `!` one that a cut has hit, whatever
it reads as. Other ways to exchange two images are not covered. The one of embassy-boot needs no
scratch sector but one more page in the second slot (row 42 of [sources.md](sources.md#practice)).
MCUboot has others without one, and says that its swap through a scratch sector may be removed (row
40).

## Which one to take

L3 (two logs and a pointer), if units have at least four bytes and the flash has three sectors to spare
for the marks. It holds with the two promises of the [README](../README.md), and it needs far fewer
erases than L2 if a log has room for many marks. L2 (three records in turn) is for flash in which a cut
in a program step can harm the whole sector, or has to be followed by an erase as on the [STM32U5 after
a reset](contracts.md#the-driver). L1 (marks and a flag) saves one sector, but it needs a third
promise, which makes contract C1. The price of all three is space: the marks take whole sectors, and on
a part with sectors of 128 KB, such as the STM32H743 (row 3), three of them are 384 KB. If the reads of
a part are not steady, none of the three will do in its flash. Then the marks of this library have to
lie in [another memory](contracts.md#the-three-contracts).

## L1, one mark per copy and a flag

One write unit for each copy, written when the copy is complete. embassy-boot keeps its progress in
this way (row 42 of [sources.md](sources.md#practice)). MCUboot has an entry for each step as well, and
it sets one more flag when the whole swap is complete (row 40). Neither was checked here. In this
layout a mark is set to zeros.

```
marks   0 0 0 . . . . . .
flag    set
```

Here the flag is set, so the marks count, and three of nine copies are done.

A mark counts as set when it reads anything but erased. (In embassy-boot it counts only if no byte of
it reads as erased. So a mark with a byte that does is set again there.) A boot goes on at the first
mark that is not set, and it does not look at the marks behind it. If all marks are set, the swap is
complete. The flag has a sector of its own. It is set only after the marks have been erased completely.
Without the flag, the erase that prepares the next swap could be cut, and what it leaves behind would
look like a swap in progress. In 2026 a public issue showed this for a boot loader, with a model of
torn erases, and the code has been repaired since (row 43).

The erase of the flag can be cut as well, and then the flag can look set. So a request erases it only
while all marks are set, or after it has erased all marks. If the flag looks set then, the first case
means that nothing is due, and the second one that a swap is due and no copy is done. Both are right
after a request that was cut. Three other ways break under C1, as [planted faults](faults.md) show.

- Holds under C1.
- Breaks under C2 after one cut. A mark that was cut can still read as erased. The next boot repeats
  the copy and then has to program this unit a second time. C2 does not say what this attempt does.
  - The chip reports success, and the unit still looks erased. Then a later boot repeats a copy that
    must not be repeated, and an image is lost. With images of more than one sector the device can
    start a mixture of both ([a run](../counterexamples/L1_C2_mixture.txt)). No manual that was read
    for this describes such a chip in full. The one for the STM32U5 says that the place may no longer
    be writable, and leaves open whether the chip reports it (row 2). In tests of ST some units that a
    cut had hit took no data any more, although they could read as erased, and zeros were the remedy
    (row 9). And on the STM32H743 a second step can leave wrong check bits (row 3). A driver that
    returns all ones for such a unit has the same effect. A boot could read each mark back and stop if
    it still looks erased. Then the device gets stuck as with the chip in the next point.
  - The chip refuses with an error. Then no image is lost, but no boot gets past this mark any more,
    and the device does not start again. A request is never stuck, because it erases the marks and the
    flag before it sets the flag. A test has these cases for all three layouts.
- Needs as many units in one sector as there are copies.
- Costs two erases of a mark sector for each swap, and none for a cut in a boot.

### Two small changes do not save L1

A cut can leave a mark as if nothing had happened. The next boot then finds the same marks, makes the
same copy, and programs this unit again, which C2 does not allow. Neither of these changes helps:

- **To take the last mark that is set,** whatever stands before it. One cut can still lose an image.
  Both programs test this.
- **One more mark for the whole swap,** set after the last copy. One cut can still leave the images in
  the wrong order, and two can lose one of them. The model in Python tests this.

Under C1 the model finds nothing wrong with the two for images of one and two sectors, but that is not
proved. L2 and L3 erase a sector before they write to it, and they keep the old marks in another one
until the new ones are complete.

## L2, three records in turn

A record is a number: 0 when there is nothing to do, `k + 1` when a swap is due and `k` copies are
done. Each new record goes to the next of three sectors, which is erased first.

```
sector 0    4
sector 1    5
sector 2    6
```

Here sector 2 holds the newest record, and five copies are done. Sector 0 holds the oldest one and is
erased next.

A cut can damage only the record that is being written. The other two follow one another, and that
tells which one is the newest, whatever the damaged one shows. After the last copy the numbers start
again at 0, so there is always a record that follows.

- Holds under C1 and C2, because no unit is programmed twice without an erase.
- Needs even less than C2. Each record has a sector of its own, so a cut in a program step may damage
  that whole sector. The proof still goes through with such a flash, and only those of L1 and L3 fail,
  since there a cut could take earlier marks along (the planted fault *A program step that is cut can
  damage its whole sector* in [faults.md](faults.md)).
- If record 2 shows garbage, and the other two do not show which one is the newest, a boot does
  nothing. After a complete `format` only unsteady reads can lead there, so the proofs say nothing
  about it. A test and the search look after it.
- Costs one erase of a mark sector for every copy and one for the request, `3n+1` for each swap.

## L3, two logs and a pointer

A log starts with its *base*, the number of copies that were done when it was opened. Each unit after
it is a mark for one more copy. A pointer in a third sector says which of the two logs counts.

```
         base  marks
log 0     0    0 0 ! . . . . .
log 1     3    0 0 0 . . . . .

pointer   set
```

The pointer is set, so log 1 counts. Its base is 3 and three marks follow, so six copies are done. Log
0 is the old one, with base 0 and two marks. Its third one was cut, and it reads as set. So the boot
after the cut has opened log 1 with base 3.

After a power-on the code cannot tell which units of a log had an attempt before the cut. So it never
writes on in the old log. It erases the other one, writes the progress into it as the new base, and
turns the pointer. While the pointer is being erased and written it can show anything, but at that
moment both logs are complete, and either answer is right. If a log is full, the next one is opened in
the same way.

- Holds under C1 and C2, because each boot and each request programs only units that it has erased
  itself.
- Whatever the three sectors hold, it means something. There is no state that the code cannot read.
- Costs two erases of a mark sector for a request and two for each boot that has work to do, however
  many copies the swap has, as long as one log has room for all marks. If not, every further log that
  has to be opened costs two more.

## With unsteady reads

Under C3 one cut breaks all three layouts, and in the same way. Among the steps of a request there is a
first one after which a boot goes to work. The power fails in this step.

1. At the next power-on the units that were hit show what they held before this step. So the boot finds
   nothing to do and changes nothing. As far as anybody can tell, no swap was asked for.
2. At the power-on after that they show what this step was to leave. So the boot goes to work, although
   nobody has asked again.

This holds not only for these layouts, but for all code that goes by nothing but what it reads, never
gives up, and changes nothing in a boot when nothing is due, not even after a request that was cut. For
such code more marks, a vote among copies or a checksum make no difference, because the flash shows
first the one state and then the other as a whole. It does not take many loose bits for that. In these
three layouts a single one is enough, whichever it is of the bits that the last step of a request
changes, if the others read as before this step (L1, and L3 if it erases the pointer) or as after it
(L2, and L3 if it programs the pointer). A test tries each of them.

Code whose boots write every time can stand more cuts in a row. For example, L3 loses an image after
two cuts instead of one if each boot writes to its logs ([a test](../model/test_model.py) of the
model). But [no code](proof.md#why-no-code-survives-unsteady-reads) stands every number of them.

With the three layouts it is more than an unwanted swap. They do not look at the images. So if the
application has begun to write another image to slot B in the meantime, slot A gets what there is of
it. A test plays this on the compiled library, and it does not have to know the layouts
([`sim/tests/unsteady_reads.rs`](../sim/tests/unsteady_reads.rs)).

## A swap that has to be confirmed

`Trial` in [`src/trial.rs`](../src/trial.rs) is L3 for a new image that is not trusted yet. The logs
count to `6n` instead of `3n`. The first `3n` copies exchange the images, and the other `3n` exchange
them again. A boot stops in the middle, and the new image can run.

```
copies   0 ............ 3n ............ 6n
         the exchange   |  the way back
                        the new image can run, once
```

From this moment on the way back is due. The device does not have to notice that something is wrong: if
the new image hangs and is reset, or if the power fails, the next boot goes on with the copies that are
due, and the old image is back. The new image prevents this with `confirm`. It opens the other log with
the base `6n`, which says that nothing is left to do. If the confirmation is cut, the pointer decides,
as with every other log: the image is still on trial, or it stays for good.

- Holds under C1 and C2, for the same reason as L3.
- Costs two erases of a mark sector for the confirmation. A way back costs as much as a boot that
  exchanges the images.
- A cut right after the last mark of the exchange uses the trial up. The next boot goes back without
  having started the new image, and the application can ask again.

To keep the marks for the way back behind those of the exchange is not new. embassy-boot does the same
(row 42 of [sources.md](sources.md)).

## The lowest version that may run

`Floor` in [`src/floor.rs`](../src/floor.rs) keeps one number that never goes down. It stands where L3
has the base of a log, in three sectors of its own, and no marks follow it. A higher number goes into
the log that does not count, and only when it is complete the pointer turns.

- Holds under C1 and C2, for the same reason as L3. Under C3 one cut is enough to make the number go
  down.
- Costs two erases each time the number is raised.

Together with `Trial` the boot loader uses it like this, at every power-on:

1. It calls `boot`. If that returns `OnTrial`, the new image is in slot A, and the old one waits in
   slot B. Otherwise there is no trial, and the image in slot A is kept.
2. It raises the number to the version of the image that is kept. On trial this is the old one in slot
   B. If this one does not pass its check any more, the number stays as it is.
3. It asks `allows` about the version of the image in slot A. If the answer is yes, it starts the
   image. If not, it restarts the device. As long as nothing else writes to the slots and the marks,
   this happens only on trial, and the next boot brings the old image back.

Two theorems in [`src/trial_theorems.rs`](../src/trial_theorems.rs) are about a boot loader that does
this:

- **It locks nobody out** (`any_updates`). In any life of a device the image that is kept always
  starts. An image on trial starts too, unless it is older. No image starts that is older than one that
  was kept before, also if that one had only just confirmed itself. In this life an image can confirm
  itself, write the next one and ask for a trial of it, all in one run. The versions can be any numbers
  below 4,294,967,295. An erased sector reads as this one, so it is no version, and an image that has
  it never starts.
- **No older image starts** than one that has started before without a trial (`whatever_is_written`).
  This holds whatever else is written to the flash between the power-ons, also to the slots and to the
  marks. Only the three sectors of the number must stay as the boot loader has left them.

So the number is worth as much as the protection of its sectors. An application that can write there
can lower it. And a version says something only if the boot loader has checked the image first, for
example with a signature that covers the version.

Other ways to use the number go wrong. The small model in [`model/updates.py`](../model/updates.py)
goes through these ([results.md](results.md#the-lowest-version-that-may-run)), and a test plays them on
the compiled code:

- If the boot loader raises the number to the version of a new image that is still on trial, the old
  one must not run any more when it comes back. The device is left with nothing that may start. The
  same happens if the new image raises the number itself, then confirms itself, and one cut hits
  between the two.
- If the boot loader raises the number only when nothing is on trial, it can stay behind for good. A
  device that restarts only for updates starts each time with a trial. Then an old image can come back.
- If it starts every image, whatever `allows` answers, an older one runs without any cut.

That such a number may not lock out an image that can still come back is a known rule. Android Verified
Boot says that it should be the largest one with which all bootable slots still boot (row 70 of
[sources.md](sources.md#practice)). Bergeron and Gorna have proved trials with a counter in Rocq, for
writes that are atomic and without copies, and also that the other order is wrong (row 25).

## What they cost

Sectors for the marks, and how often they are erased. For L3 one log has room for all marks. The erases
of the image sectors come on top and are the same for all three: `3n` for a swap, and at most one more
for each cut, if it hits a copy or its mark. A third of them goes to the scratch sector. What that
means for the life of a device stands under [Wear](contracts.md#wear).

| Price | L1 | L2 | L3 |
|---|---:|---:|---:|
| Sectors for the marks | 2 | 3 | 3 |
| Erases to prepare them once | 1 | 3 | 2 |
| Erases for each swap | 2 | `3n+1` | 4 |
| Erases for each cut during a boot, at most | 0 | 1 | 2 |

The theorem `one_update` in [`src/theorems.rs`](../src/theorems.rs) proves an upper bound for the sum,
with any number of cuts. For L1 and L2 it is higher than this table by one erase for each cut, since it
charges every cut the most expensive operation it could have hit.

A boot with nothing to do erases nothing.

Neither L2 nor L3 is presented as a new idea. An application note by Atmel lets places in EEPROM take
turns, each with a number, and finds the newest one after a reset where the next number does not follow
(row 51 of [sources.md](sources.md#practice)). That a boot does not write on in a log that a cut may
have hit is also the rule of a verified file system for flash: after a power cut it takes all blocks of
its log for full (row 22, section 7). Two banks that take turns are a common way to store records. The
paper on PoWER updates data in two versions, with a Boolean that says which one counts (row 18, section
4.2). wolfBoot can keep the journal of its swap in two sectors that take turns (row 46), and a pull
request for MCUboot, closed without a merge, had two banks for the swap status (row 41).

## The figure in words

The table in the figure of the [README](../README.md) says what is proved (a tick), what breaks (a
cross), and how many sectors with marks a boot erases that has work to do:

- **L1, marks and a flag.** Under C1 it is proved, and a boot erases no mark sector. Under C2 and C3
  one cut can lose an image.
- **L2, three records in turn.** Under C1 and C2 it is proved, with one erase for each copy. Under C3
  one cut can lose an image.
- **L3, two logs and a pointer.** Under C1 and C2 it is proved, with two erases. Under C3 one cut can
  lose an image.

For L3 this counts on a log with room for all marks. The three pictures below the table show how one
cut breaks L1 under C2, with images of one sector:

1. The power fails in the second of three marks. The first one is set, and the other two read as
   erased. Both slots hold the new image and the scratch sector the old one.
2. The next boot sets the second mark again, which is against C2, and then the third one, and the swap
   is done. Slot A holds the new image and slot B the old one. The second mark still reads as erased.
3. So the boot after that repeats the second copy, from slot B to slot A, and the new image is gone.

The last line of the figure says 419 lines of code, 479 to trust, 2,828 of proof, 37 seconds to verify,
and 156,033,293 states in one case. [results.md](results.md) explains these numbers.
