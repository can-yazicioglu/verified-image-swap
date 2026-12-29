# Specification of the swap and of the search for power cuts

The model in `model/` and the search in `sim/` were both written from this page, and share no code.
Every step is listed in the order in which it happens on the flash, so that the two can be compared
count by count. The library in `src/` does the same steps in the same order.

## 1. Flash

- `S` sectors, each with `U` write units. All sectors have the same size.
- A unit has a **content**, and it **takes** anything, only zeros or nothing: what may be programmed
  into it before the next erase. The code can read the content, but not what the unit takes.
- Special contents: ONES (all bits one), ZEROS (all bits zero). Everything else is some other
  content.
- `erase(s)`: afterwards every unit of sector `s` reads ONES and takes anything.
- `program(s, u, v)`: may be started if unit `u` of sector `s` takes `v`. Afterwards the unit reads `v`
  and takes nothing. No other unit changes.
- `read(s, u)`: gives the content.
- **Power cut.** The power can fail before, during and after every erase and every program step. Sectors
  and units that are not being written or erased stay as they are. RAM is lost.
  - before: the flash is as it was before the step
  - during `erase(s)`: every unit of `s` has any content (each unit on its own) and takes nothing
  - during `program(s, u, v)`: unit `u` has any content, and the contract says what it takes
  - after: the flash is as after the completed step

### Contracts

| Contract | What a unit takes after a cut during a program step on it | What a cut unit reads as |
|---|---|---|
| C1 | ZEROS if it reads ONES, otherwise nothing | any content, but the same at every read until the next erase or program step |
| C2 | nothing | as C1 |
| C3 | nothing | any content, and it can be another one at every read, until the next complete erase (then ONES) |

Under C3 a unit that was cut stays "shaky" until its sector is completely erased. An image with a shaky
unit is not complete, whatever this unit shows. Under C1 the step with zeros can be cut again, and then
the same line of the table counts again.

## 2. The two images and the scratch sector

- `n >= 1` sectors per image. Sectors `A[0..n)`, `B[0..n)` and one scratch sector `T`. All
  different, and different from the mark sectors.
- Copy `src` to `dst`: `erase(dst)`, then for `u = 0, 1, .., U-1`: `read(src, u)`,
  `program(dst, u, that content)`.
- The exchange has `3n` steps. Step number `k` (`0 <= k < 3n`), with `i = k / 3` and `r = k % 3`:
  - `r = 0`: copy `A[i]` to `T`
  - `r = 1`: copy `B[i]` to `A[i]`
  - `r = 2`: copy `T` to `B[i]`
- After step `k` is complete the marks record it (section 3). In sections 2 and 3 a step is such a copy,
  elsewhere it is an erase or a program step.

## 3. Mark layouts

Each layout has: `format`, `load`, `request`, `resume`, `advance`. `load` gives either *idle* or
*due with k steps done*.

The whole program:

```
boot():
    s = load()
    if s is idle: return NOTHING_TO_DO
    k = steps done
    resume(k)
    while k < 3n:
        copy step k
        advance(k)
        k = k + 1
    return SWAPPED

ask():
    s = load()
    if s is due: return ALREADY_DUE
    request()
    return ASKED
```

A call that returns NOTHING_TO_DO or ALREADY_DUE makes no erase and no program step. `advance(k)`
records that step `k` is complete.

### L1, one mark per step and a flag

Sectors `M` (marks, units `0..3n`, so `3n <= U`) and `F` (flag, unit 0). A mark or the flag counts
as **set** when it reads anything other than ONES.

- `format`: `erase(F)`.
- `load`: read `F[0]`. Not set: idle. Otherwise read `M[0], M[1], ..` up to the first mark that is
  not set (or up to `3n`). If all `3n` marks are set: idle. Otherwise due, and the index of the
  first mark that is not set is the number of steps done.
- `request`: read `F[0]`. If the flag is set: `erase(F)`, `erase(M)`. If not: `erase(M)`, `erase(F)`.
  Then `program(F, 0, ZEROS)`. (A cut during an erase of `F` can leave the flag looking set. While all
  marks are set, this means idle. While all are erased, it means due with no step done. But when the
  flag is not set, the marks can be garbage, so they have to be erased before the flag. It cannot be
  left as it is, because a cut may have hit it before.)
- `resume(k)`: nothing.
- `advance(k)`: `program(M, k, ZEROS)`.
- Reads: `load` reads as described. `request` reads `F[0]` again. `advance` reads nothing.

After a finished swap the flag stays set and all marks are set, which means idle. The marks are
erased only while the flag is not set. After `format` the flag is erased only while all marks are set
or all are erased.

### L2, three records in turn

Sectors `R[0], R[1], R[2]`, only unit 0 of each is used. A record is a number `p` with
`0 <= p <= 3n`: 0 means idle, any other `p` means due with `p - 1` steps done. `next(p) = p + 1`,
but `next(3n) = 0`. `prev(p) = p - 1`, but `prev(0) = 3n`. Sector indices count modulo 3.

- Reading: all three records are read once, `x[0], x[1], x[2]` in this order. Each is a number
  `<= 3n` or something else (invalid).
- Record `j` is **the newest** when `x[j]` is a number `<= 3n`, `x[j+2] = prev(x[j])`, and `x[j+1]`
  is not `next(x[j])`. Under C1 and C2 there is always exactly one, once `format` is complete.
- `load`: the newest record `p` says idle or due.
- `write_next`: with `j` the sector and `p` the number of the newest record: `erase(R[j+1])`,
  `program(R[j+1], 0, next(p))`.
- `format`: `erase(R[0])`, `erase(R[1])`, `erase(R[2])`, `program(R[2], 0, 3n)`,
  `program(R[0], 0, 0)`. The newest record is then 0 in sector 0, idle.
- `request`: `write_next`. `resume(k)`: nothing is erased or programmed. `advance(k)`: `write_next`.
  After the last step the record is 0 again, that is idle.
- Reads: `load` reads the three records. `request` and `resume` each read the three records again,
  to find the newest one, and `advance` relies on what is in RAM since then. This matters only when
  reads are not steady.
- Order of the test under all contracts: record 0 is the newest if it follows record 2 and record 1
  does not follow it. Otherwise record 1 is the newest if it follows record 0 and record 2 does not
  follow it. Otherwise record 2 is taken as the newest. If it holds no number up to `3n`, which
  cannot happen under C1 and C2, it is read as 0.

### L3, two logs and a pointer

Sectors `G[0], G[1]` (logs) and `H` (pointer, unit 0). `U >= 2`. In a log, unit 0 holds a number,
the **base**, and units `1..U` hold marks. A mark counts as set when it reads anything other than
ONES.

- The pointer: `H[0]` reads ZEROS means log 1 is current. Anything else means log 0 is current.
- `load`: read `H[0]`, then the base of the current log, then its marks `1, 2, ..` one after the
  other, up to the first one that is not set or to the end of the sector. Steps done = base + number
  of set marks. As soon as this reaches `3n`, no more marks are read: idle. If the base is not a
  number `< 3n`, no mark is read at all: idle.
- `open(k)`: let `c` be the current log and `o = 1 - c` the other one. `erase(G[o])`,
  `program(G[o], 0, k)`, `erase(H)`, and if `o = 1` also `program(H, 0, ZEROS)`. From now on `o` is
  current and its next free mark is unit 1.
- `format`: `erase(G[0])`, `erase(H)`. (An erased base is not a number `< 3n`, so this is idle.)
- `request`: `open(0)`.
- `resume(k)`: `open(k)`.
- `advance(k)`: if the current log still has a free mark: `program(G[c], next free mark, ZEROS)`.
  Otherwise `open(k + 1)`.
- Reads: `load` reads as described. `request` and `resume` each read `H[0]` again to find the
  current log. `advance` reads nothing, it relies on what is in RAM since then.

### Trial, a swap that has to be confirmed

The marks are those of L3 with `6n` steps in place of `3n`, everywhere in the rules above. Step `k`
with `k >= 3n` is the same copy as step `k - 3n`. So the first `3n` steps exchange the images, and the
other `3n` exchange them again.
```
boot():
    s = load()
    if s is idle: return NOTHING_TO_DO            (no erase, no program step)
    k = steps done
    end = 3n if k < 3n, otherwise 6n
    resume(k)
    while k < end:
        copy step k
        advance(k)
        k = k + 1
    return ON_TRIAL if end = 3n, otherwise WENT_BACK

ask():  as above

confirm():
    s = load()
    if s is not due with exactly 3n steps done: return NO_TRIAL      (no erase, no program step)
    open(6n)
    return CONFIRMED
```
- `open(6n)` starts a log whose base says that all steps are done, which is idle. Before that,
  `confirm` reads `H[0]` again to find the current log.

### Floor, the lowest version that may run

Three sectors of its own, also called `G[0], G[1], H`, with the rules of L3 and `2^32 - 1` in place of
`3n`. The base is the version, and no mark is ever set.
```
get():
    s = load()
    return 0 if s is idle, otherwise the steps done

allows(v):
    return get() <= v <= 2^32 - 2

raise(v):
    if v = 2^32 - 1 or v <= get(): return         (no erase, no program step)
    open(v)
```
- `format`: as in L3. The lowest version is then 0.
- `2^32 - 1` is no version, because an erased sector reads like that.
- `raise` reads `H[0]` again to find the current log.

### Updates, how Trial and Floor work together

The version of an image is the number in its first four bytes. This is one way to use the two, and no
part of the library.
```
the boot loader, at every power-on:
    tried = boot()
    kept = the version in slot B if tried is ON_TRIAL, otherwise the version in slot A
    raise(kept)
    if allows(the version in slot A): start the image in slot A
    otherwise: restart the device

the image in slot A, once it runs:
    if tried is ON_TRIAL: it may call confirm()
    if tried is not ON_TRIAL, or after this confirm():
        it may write a new image to slot B
        it may call ask()
```

## 4. The life of the device and what must hold

At every power-on the program calls `boot()`. If `boot()` returns, the application may write a new
image to slot B, or leave it as it is. After that it may call `ask()` once or not at all, and then the
power goes off and on again. The power can also be cut at any point of `boot()` and of `ask()`. There
is no limit on the number of cuts, boots, new images and requests.

Start: slot A holds image X, slot B holds image Y, both complete. `T` and the mark sectors hold
garbage. No unit takes anything. Then `format` runs once without a cut. The first power-on follows.

**A new image** is complete, and it has nothing in common with any image before it. It takes over the
name of the image that it replaces. So slot B holds after it what it held before, by name, and all units
of `T` that hold content with this name hold GARBAGE from then on. (The code only copies data, so this
stands for any new image.) The application writes one only if the `boot()` before it has left both
images complete. With Trial it also writes none after a `boot()` that returned ON_TRIAL, because slot B
holds the image to go back to.

What must hold (the order of the images is "XY" when A holds X and B holds Y, "YX" when it is the
other way round):

- **T1** When `boot()` returns SWAPPED, both slots hold complete images in the exchanged order.
- **T2** From every state that any sequence of cuts can leave behind, a `boot()` without a cut ends
  with both images complete, in the order that is due: exchanged if a request was completed,
  unchanged if none was made. If the request itself was cut, either of the two is right. When a
  `boot()` returns, such a request is settled: the order that the images have at this moment is the
  one that is due from then on, until the next request. If this `boot()` returns SWAPPED, only the
  exchanged order is right.
- **T3** Every call ends. A swap that was cut goes on with the first copy that has no mark.
- **T4** `boot()` in an idle state returns NOTHING_TO_DO and changes nothing. After a swap the next
  request is possible at once.
- **T5** No program step is started that the contract does not allow, and no sector outside the
  listed ones is touched.
- **T6** With Trial the application may call `ask()` or `confirm()` once after a `boot()` that returned,
  or do nothing. The *old order* is the one that the images had when nothing was due. In place of T1 and
  T2, each call that is not cut has one right answer and one effect:

  | The device is | `boot()` | `ask()` | `confirm()` |
  |---|---|---|---|
  | idle | NOTHING_TO_DO | ASKED, a trial is due | NO_TRIAL |
  | due | ON_TRIAL, the images are exchanged | ALREADY_DUE | NO_TRIAL |
  | on trial | WENT_BACK, idle in the old order | ALREADY_DUE | CONFIRMED, idle, and the order of now becomes the old order |

  Where no effect is named, nothing changes. A call that is cut has its effect or none.
- **T7** With Floor the device calls `get()` at every power-on and may then call `raise()` once. No
  `get()` gives less than one before it, or less than a `raise()` that got through. It gives 0 or a
  version that was asked for. A `raise()` that is cut counts in full or not at all.
- **T8** With Updates an image is *kept* if it runs without a trial, or once its `confirm()` has got
  through. No image runs whose version is lower than one that was kept before. And if `boot()` has not
  returned ON_TRIAL, the image in slot A may always run.

A layout is **broken** under a contract when one of these fails for some sequence of cuts.

- *forbidden-step after c cuts*: the smallest number of cuts after which the code starts a program
  step that the contract does not allow.
- *wrong-order after c cuts*: the smallest number of cuts after which a `boot()` returns and both
  images are complete in the two slots, but not in the order that is due.
- *image-lost after c cuts*: the smallest number of cuts after which a `boot()` returns and the two
  slots do not hold both images complete, in whatever order.

For the last two, a program step that the contract does not allow is carried out anyway. It leaves the
unit with any content (under C3 a shaky one), and then the unit takes nothing. A kind that cannot happen
is reported as such.

It is also broken when a request is refused after a `boot()` that has returned, or when `boot()`
says something that is not true: SWAPPED although nobody has asked, or NOTHING_TO_DO after it has
changed something. No number is given for these. After a request that was refused either order is right,
as after one that was cut.

## 5. What the exhaustive runs explore and count

Contents used for a torn unit, so that both programs count the same states:

- data units (`A`, `B`, `T`): during a program step: ONES, GARBAGE, or the content that was being
  written. During an erase the whole sector is torn in the same way: all units ONES, or all units
  GARBAGE, or every unit keeps its old content. (Data is only ever copied and never decides what the
  code does next, so one garbage value stands for all.)
- L1: units `0..3n` of `M`: each unit on its own ONES or GARBAGE. Units `3n..U` of `M` are never
  read: always GARBAGE. `F[0]`: ONES, ZEROS or GARBAGE. Other units of `F` are never read: always
  GARBAGE.
- L2: unit 0 of `R[j]`: ONES, GARBAGE (not a number `<= 3n`) or any number `0 <= p <= 3n`. Other
  units: always GARBAGE.
- L3: unit 0 of `G[c]`: ONES, GARBAGE (not a number `<= 3n`) or any number `0 <= b <= 3n`. Units
  `1..U`: each on its own ONES or GARBAGE. `H[0]`: ONES, ZEROS or GARBAGE. Other units of `H`:
  always GARBAGE. Trial: the same with `6n` in place of `3n`.
- During a program step on a mark unit the unit gets each of the contents listed for it, and also
  the content that was being written.
- In the compiled code a unit has four bytes here.

A **power-on state** is the full flash (what every unit holds, what it takes, and under C3 whether it
is shaky) at a moment when the power comes on. Two power-on states are the same when all of this is the
same. The count includes the state after `format`, the states after every cut (before, during, after
every step) and the states after every completed call and after every new image.

Counted for each layout, contract and size: the number of different power-on states, or if it breaks
the three smallest numbers of cuts.

Sizes: `n = 1, 2, 3`, with `U = 3n` for L1, `U = 1` and `2` for L2, `U = 3n + 1` (one log has
room for all marks of a swap) and `U = 2, 3` (a swap needs more than one log) for L3. For Trial
`U = 2, 3`, and with `n = 1` also `U = 7`.

Floor is searched on its own, with `U = 2, 3` and the versions 0 to 3. A base is torn as in L3 with
`3n = 3`. At every power-on the device reads the version and then raises it to 1, 2 or 3, or does not.
Counted are the different contents of the flash at a power-on, and all ways to cut a `raise()` that
starts there. For a broken cell it is the smallest number of cuts until a `get()` gives less than it
must, and until it gives more.

Updates is searched in `model/` only, call by call, because T6 and T7 say what a cut leaves of each
call. The versions of the two images at the start and of every new image are any of 1, 2 and 3. Four
other ways to use the number are searched as well:

1. The boot loader always raises it to the version in slot A, also on trial.
2. It raises it to the version in slot A, but not on trial.
3. It does what Updates says, and an image on trial calls `raise()` with its own version before
   `confirm()`.
4. It does what Updates says, but it starts every image, whatever `allows()` answers.

For each way the results are the smallest number of cuts until an image that is not on trial may not run,
and until one runs that is older than one that was kept.

## 6. Layouts that are known to be wrong

Both programs also search these layouts and have to find a failure in each of them.

1. L1 without the flag, under C1: `load` looks at the marks only, a swap is due unless all marks are
   set, `request` is just `erase(M)`.
2. L1 where `request` always starts with `erase(F)`, also when the flag is not set, under C1.
3. L1 where `request` erases the flag only when it is set, under C1. Then a cut during that erase can
   leave a flag that is not set and takes nothing.
4. L2 with two sectors instead of three.
5. L3 where `resume` goes on in the current log instead of opening the other one, under C2.
6. L1 where the last mark that is set counts, whatever stands before it, under C2. The copies done are
   the index of this mark plus one. Under C1 the search finds no failure for images of one and two
   sectors.

The model alone also searches L1 with one more mark, `M[3n]`, which says that the whole swap is
complete. It is set after the last copy, and then nothing is due, whatever the other marks show. If all
other marks are set and this one is not, `boot` sets it and makes no copy. Under C2 one cut is still
enough for a step that is not allowed and for the wrong order, but an image is lost only after two.
Under C1 the search finds no failure. Both are for images of one and two sectors.

The model also has to reject three versions of L1 under C1 that do not say or do what T1 and T4 ask
for: a `boot()` with nothing to do that returns SWAPPED, one that has exchanged the images and returns
NOTHING_TO_DO, and one with nothing to do that erases the scratch sector.

## 7. Written runs (counterexample files)

A counterexample is a text file in UTF-8 that can be read and replayed. A line feed ends a line, and
blanks, tabs and carriage returns at its two ends do not count. Lines that start with `#` and empty
lines are comments. First the case, then one block for each time the power comes on.

```
# One power cut breaks L1 when a unit gets only one attempt.
layout L1
contract C2
n 1
U 3
failure forbidden-step

power on
  boot returns NOTHING_TO_DO
  ask returns ASKED
power on
  boot is cut during step 5, program M[0] ZEROS, leaves ONES
power on
  boot starts step 5, program M[0] ZEROS, not allowed
```

- `n` is at most 60, and `U` at most 65,536.
- Before the first `power on` stands what section 4 says: garbage everywhere, then `format` without
  a cut.
- Steps are erases and program steps. They are counted from 1 within one call of `boot` or `ask`.
  Reads are not counted.
- `failure` is `forbidden-step`, `wrong-order` or `image-lost`. The search writes files for
  `forbidden-step` and `image-lost`, and the web page for `wrong-order` too. A file ends with the first
  failure. Only in a `forbidden-step` file is a step that is not allowed a failure.
- The lines of a block stand in the order in which they come true, first those of `boot`, then those
  of the other call. Between the two there can be the line `new image in B`. `CALL` is `boot`, `ask` or
  `confirm`:
  - `CALL returns RESULT` with `RESULT` one of the words in capitals in section 3
  - `CALL is cut before step N, OPERATION`
  - `CALL is cut during step N, OPERATION, leaves CONTENTS`
  - `CALL is cut after step N, OPERATION`
  - `CALL starts step N, OPERATION, not allowed` (the last line of a `forbidden-step` file)
  - `CALL goes on after step N, OPERATION, not allowed, leaves CONTENTS` (not in a `forbidden-step`
    file: the step is carried out and leaves this. The same call goes on, so another line for the
    same call follows.)
  - `read N of CALL, H[0], shows CONTENT` (only under C3: what a read of a shaky unit gives. Reads
    are counted from 1 within the call, and only reads of shaky units are listed.)
  - `lost A[0]` (last line of an `image-lost` file: a slot sector that is wrong at the end)
- `OPERATION` is `erase NAME` or `program NAME[UNIT] CONTENT`.
- Numbers are written with the digits 0 to 9, without a sign and without zeros in front.
- `CONTENT` is `ONES`, `ZEROS`, `GARBAGE`, a number up to `3n` (with Trial up to `6n`), or for the
  data `X[i][u]` or `Y[i][u]`, with `i` below `n` and `u` below `U`: unit `u` of sector `i` of the
  image that was in slot A or B at the start, or of the new image that has taken over its name.
  `CONTENTS` is one content for a program step and one for each unit of the sector for an erase. Zeros
  are written as `0` in a unit that holds a number, and as `ZEROS` everywhere else.
- Sector names: `A[i]`, `B[i]`, `T`, `M`, `F`, `R[j]`, `G[c]`, `H`. The unit follows in its own
  brackets, as in `A[0][2]` or `M[0]`.
