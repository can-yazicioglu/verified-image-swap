# Results

`make results` makes all files in `results/` again, and from them the tables on this page and the
figure, but for the seconds. That takes about an hour on two cores, most of it for the planted faults.
The tests run with `make check`.

## Power cuts on the compiled code

Each case is a search with units of four bytes. It starts with two images in their slots and garbage
everywhere else, and `format` runs once, without a cut. Then the search follows everything that power
cuts can lead to: a cut before, during and after every erase and every program step, in a boot and in a
request, also in a boot that goes on after an earlier cut. After each boot that gets through the
application may write a new image to slot B. The search ends when nothing new turns up. (For file
systems FiSC crashes real code in many states, also once during the recovery. CrashMonkey and ACE try
all small workloads there, with a crash after each call that makes data durable, see rows 55 and 56 of
[sources.md](sources.md#what-storage-promises).)

- *States* are the different contents that the flash can have when the power comes on. This includes
  what no read can tell, for example whether a unit still takes a program step. A new image takes over
  the name of the old one, and what the scratch sector still holds of the old one counts as garbage. So
  the number of states stays finite.
- *Runs* are the times that the library was called, with and without a cut. For the two largest sizes
  they are far fewer than the states, see below. They stand in
  [`results/cuts.json`](../results/cuts.json). The column *cuts* that `make check` prints is something
  else: all ways to cut the runs that start in these states, most of which are worked out and not
  carried out.
- What a cut leaves in a mark: it can read as erased or as garbage, in the flag of L1 and the pointer
  of L3 also as zeros, and where the layout looks for a number also as each of these numbers. Garbage
  stands for all other contents, because the library makes no difference between them. After a cut
  program step a mark can also show what was being written. After a cut erase each mark of the sector
  is torn on its own.
- What a cut leaves in image data: it reads as erased or as garbage, or it shows what stood there or
  what was being written. After a cut erase the whole sector is torn in the same way. Here one garbage
  value is enough, because the library only copies image data and never decides anything by it.

The library runs from each state without a cut, and this run shows what a cut at any point leaves in
the flash. Then the same run is made again for each of these points, with a real cut, to see that the
library stops there. Three shortcuts save runs. A cut erase can leave very many different contents in a
sector of marks. States that differ only in these are run once, as long as the library does not look at
this sector, and counted in full. (Jaaru does the same for persistent memory: it tries what a crash can
have left only where the code reads, see row 62 of [sources.md](sources.md#what-storage-promises).) A
run is not cut again if the library has read the same and has done the same before. And in a case that
breaks the images are left out once it has lost one and shown the wrong order, because then only steps
that are not allowed are left to be found. In the largest case this leaves 67,524 runs with a real
cut. The tests repeat small sizes without shortcuts, with one real cut after the other, and count the
same numbers.

Both programs take the list of what a cut can leave from the same
[specification](specification.md#5-what-the-exhaustive-runs-explore-and-count), so a gap in it would be
in both. The proofs do not use this list.

For C1 and C2 the proofs cover what the search leaves out, and a test tries a part of it at random:
cuts in `format` and while the application writes to slot B, mark sectors that hold zeros or small
numbers before `format`, units of 1 to 32 bytes, images of up to six sectors, sectors in any place, and
torn units with any bytes, on 12,000 devices with 40 boots each
([`sim/tests/random_lives.rs`](../sim/tests/random_lives.rs)). With L2 a cut in a program step may
damage its whole sector there.

"L3, 3 × 10" stands for L3 with images of three sectors and ten units in each sector. Each of these 18
sizes is searched under each of the three contracts, which makes 54 cases. Under C3 all of them break,
and under C2 those of L1. The table has the others. Under C1 there are more states, because a unit that
reads as erased after a cut can still take zeros or not.

| Case | States under C1 | Runs under C1 | States under C2 | Runs under C2 |
|---|---:|---:|---:|---:|
| L1, 1 × 3 | 2,140 | 3,887 | breaks | breaks |
| L1, 2 × 6 | 34,060 | 57,951 | breaks | breaks |
| L1, 3 × 9 | 398,620 | 662,279 | breaks | breaks |
| L2, 1 × 1 | 732 | 3,858 | 522 | 3,426 |
| L2, 1 × 2 | 9,384 | 19,374 | 8,592 | 18,054 |
| L2, 2 × 1 | 1,956 | 16,368 | 1,440 | 15,324 |
| L2, 2 × 2 | 28,032 | 67,992 | 25,584 | 63,504 |
| L2, 3 × 1 | 3,720 | 43,566 | 2,790 | 41,694 |
| L2, 3 × 2 | 56,184 | 152,628 | 51,216 | 143,244 |
| L3, 1 × 2 | 18,549 | 19,589 | 17,501 | 18,889 |
| L3, 1 × 3 | 48,569 | 31,577 | 47,255 | 30,869 |
| L3, 1 × 4 | 106,175 | 39,064 | 103,853 | 38,356 |
| L3, 2 × 2 | 56,280 | 54,908 | 53,396 | 52,996 |
| L3, 2 × 3 | 166,150 | 100,376 | 162,250 | 98,432 |
| L3, 2 × 7 | 5,410,520 | 264,739 | 5,361,236 | 262,747 |
| L3, 3 × 2 | 112,155 | 104,891 | 106,679 | 101,263 |
| L3, 3 × 3 | 343,171 | 197,927 | 335,425 | 194,243 |
| L3, 3 × 10 | 156,033,293 | 940,702 | 155,257,367 | 936,850 |

The model in Python goes through the same 54 cases. It finds the same number of states in each of
these, and the same verdicts and numbers of cuts in the next table.

## When a layout breaks

The smallest number of power cuts until the library starts a program step that the contract does not
allow, until a boot returns with the images in the wrong order, and until it returns without two
complete images. It is the same for images of one, two and three sectors.

| Case | A step that is not allowed | The wrong order | An image is lost |
|---|---:|---:|---:|
| L1 under C2 | 1 | 1 | 1 |
| L1 under C3 | 1 | 1 | 1 |
| L2 under C3 | never | 1 | 1 |
| L3 under C3 | never | 1 | 1 |

The runs in [`counterexamples/`](../counterexamples) show the first and the last column step by step.
Both programs replay them.

## Erases and program steps

These are counted on the compiled code, for images of 32 sectors with 256 units in
each. An update is a request and a boot that carries it out, both without a cut, on a device that was
updated before. For the data sectors it needs 96 erases and 24,576 program
steps, and a boot after a cut needs 1 and 256. This is the same in all three
layouts. The marks come on top:

| Case | Erases | Program steps |
|---|---:|---:|
| L1, one update | 2 | 97 |
| L1, a boot after a cut | 0 | 1 |
| L2, one update | 97 | 97 |
| L2, a boot after a cut | 1 | 1 |
| L3, one update | 4 | 99 |
| L3, a boot after a cut | 2 | 3 |

The cut comes at the end of the last copy, before its mark is set. All that is
left for the next boot is this copy, and what it needs to get going again. After
a cut at another place it also makes the copies that are still missing, for the
price that they have in an update. This boot of L3 turns the pointer to log 1.
One that turns it back to log 0 needs one program step less.

## Size on two instruction sets

Bytes of code for a boot, and of routines that the compiler adds, such as copies in RAM and divisions.
The two targets are `riscv32imc-unknown-none-elf` (RISC-V) and `thumbv6m-none-eabi` (Thumb). The
programs have units of four bytes and slots that the compiler knows, and it was told to save space.
`make firmware` prints the same numbers, and it fails if a function that can panic is left. These
programs are built and never run.

| Target | L1 | L2 | L3 |
|---|---:|---:|---:|
| RISC-V, code | 358 | 842 | 932 |
| RISC-V, added | 0 | 0 | 398 |
| RISC-V, sum | 358 | 842 | 1,330 |
| Thumb, code | 292 | 688 | 784 |
| Thumb, added | 438 | 472 | 986 |
| Thumb, sum | 730 | 1,160 | 1,770 |

## Lines

| What | Lines |
|---|---:|
| Rust code that a normal build compiles, with all three layouts | 406 |
| Definitions, statements and stories that a reader has to trust, see [proof.md](proof.md) | 479 |
| All other statements and proofs, with the tests of the definitions in `src/witness.rs` | 2,232 |
| Definitions and statements of the [theorems about any code](proof.md#why-no-code-survives-unsteady-reads), also to be trusted | 166 |
| Their proofs, with a test of the definitions | 1,192 |

What is marked as trusted counts in the second row, also the few lines of it that a build compiles.
Comments, empty lines, imports, attributes, lines with `mod`, the first and last lines of traits,
`impl` and `verus!` blocks, and a semicolon on a line of its own are not counted. The kind of each line
comes from `line_count`, a tool in the source code of Verus. It takes a few attributes and semicolons
for a part of what stands beside them, and these few are counted.

## Time

Measured on 24 December 2026 on a virtual machine with two cores of an Intel Xeon at 2.1 GHz. No check
compares these numbers.

| What | Seconds |
|---|---:|
| Verus, which reports `182 verified, 0 errors` | 25 |
| The search on the compiled code, all 54 cases | 130 |
| The model in Python, the same 54 cases | 55 |

The model is faster because it works out what the program does only once for each content of the marks.
The other search runs the library for each content of the images as well.
