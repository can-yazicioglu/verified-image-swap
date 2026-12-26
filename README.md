# verified-image-swap

[![check](https://github.com/can-yazicioglu/verified-image-swap/actions/workflows/check.yml/badge.svg)](https://github.com/can-yazicioglu/verified-image-swap/actions/workflows/check.yml)

**What must flash memory promise before a firmware swap can survive every power cut?**

**Answer, proved for a model of flash: two promises are enough, if the code keeps its progress in the
[right way](docs/layouts.md#which-one-to-take).**

1. **Steady reads.** What a cut has hit may hold anything, but it reads the same every time until the
   next erase. A complete erase repairs it.
2. **No other damage.** Nothing else changes.

**But if what a cut has hit can show anything at every read, no code that relies on this flash alone
can do it.** None of the [six chip manuals](docs/contracts.md#what-manuals-say) that were read makes
the first promise, and at least four leave room for damage elsewhere.

**[Cut the power yourself](https://can-yazicioglu.github.io/verified-image-swap/)**: a web page runs
the compiled code on a simulated flash, and you try to lose an image.

Flash is erased in sectors and programmed in much smaller units. Firmware is usually built to run from
one fixed place in it, slot A. A new image arrives in slot B. To keep the old one as well, an update
can exchange the two, sector by sector, through a scratch sector, as [MCUboot][mcuboot] can. The
application asks for this (a request), and the boot loader does it at the next power-on (a boot). Each
sector takes three copies: A to scratch, B to A, scratch to B. After each copy the boot sets a mark, so
that the next boot can go on after a power cut. A way to keep the marks is a layout, and what flash
promises is a contract.

With the two promises and no more (contract C2), the Rust code in this repository survives any finite
number of cuts, if it keeps its marks in two logs, with a pointer to the one that counts (layout L3).
To survive means that the device starts again, that no image is lost, that the first boot without a cut
finishes the swap that was asked for, and that after it nothing moves until the next request. If each
read of a unit that was cut can show anything (contract C3), [no
code](docs/proof.md#why-no-code-survives-unsteady-reads) that relies on this flash alone survives every
number of cuts, whatever it reads, writes and checks. Both are proved, the second one even for a flash
that is kinder than C3. What lies in between is [left
open](docs/proof.md#why-no-code-survives-unsteady-reads). Without the second promise a cut could wipe
the whole flash.

<p>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/figures/answer-dark.svg">
  <img src="docs/figures/answer-light.svg" width="520" alt="Three layouts under three contracts, C1
    zero again, C2 one attempt and C3 unsteady reads. L1, marks and a flag, is proved under C1. L2,
    three records in turn, and L3, two logs and a pointer, are proved under C1 and C2. These cases
    have a tick. L1 under C2 and all three under C3 have a cross, since one cut can lose an image
    there. The lower half shows in three steps how one cut loses an image with L1 under C2. The next
    paragraph links to all of this in words.">
</picture>
</p>

Each tick is a [proof](docs/proof.md#the-statements) in [Verus](https://github.com/verus-lang/verus)
about the Rust code itself, and each cross is a [run](counterexamples) that can be replayed.
[docs/layouts.md](docs/layouts.md) explains the three layouts and has [the figure in
words](docs/layouts.md#the-figure-in-words).

## The three contracts

In all three, an erase turns a sector into ones, and then each unit can be programmed once. A mark
takes one unit. L1 sets it by writing zeros, and [boot loaders in
use](docs/layouts.md#l1-one-mark-per-copy-and-a-flag) keep similar marks.

- **C1, zero again,** adds a third promise: if a unit reads as erased after its programming was cut, it
  can still be set to zeros. L1 needs this. A boot goes on at the first mark that is not set, and if a
  cut has hit this one, it gets a second attempt. But several manuals ask for an erase first, or advise
  it.
- **C2, one attempt,** is the two promises and no more. With L1 one cut can now lose an image and leave
  [a mixture of the two](counterexamples/L1_C2_mixture.txt) in slot A, if the second attempt has no
  effect and the chip does not say so. (No manual that was read describes such a chip.) If the chip
  refuses it, the device may never start again. [Two small
  changes](docs/layouts.md#two-small-changes-do-not-save-l1) do not save L1. L2 and L3 hold. They write
  only to flash that was erased since the last power-on, and keep the old marks until the new ones are
  complete.
- **C3, unsteady reads,** is C2, but what a cut has hit can show something else at each read, until a
  complete erase. If a cut hits a request, the next boot can find nothing to do, and the one after it
  can start a swap, although nobody has asked again. By then the application may have half a new image
  in slot B, and all three layouts then copy this half to slot A ([a
  test](sim/tests/unsteady_reads.rs)).

Real parts have to [be tested](docs/contracts.md#testing-a-part) before a tick or a cross says anything
about them. [Power-fail tests of the file system JFFS][jffs] found unstable bits after erases that were
cut.

## How it was checked

- **Proofs.** They cover images of any size and content, any finite number of cuts, also during
  recovery, and any number of updates. The code cannot panic, no sum overflows, and no other sector
  changes. Nobody has to trust the code or its proof, only [what stands
  here](docs/proof.md#what-has-to-be-trusted): the tools, the flash and its driver, and
  [479 lines](docs/results.md#lines) with the model of flash and the statements. The theorems about any
  code have 166 more.
- **Power cuts on the compiled code.** On a simulated flash, a search follows what a cut before, during
  and after every erase and program step of a boot or a request can leave, from every state that
  earlier cuts and new images can lead to. The images have up to three sectors, and a few kinds of
  content stand for all that a cut can leave. The largest case has
  [156,033,293 states](docs/results.md#power-cuts-on-the-compiled-code). Many of them look the same to
  the library, so 940,702 runs cover them all.
- **A second program.** A model in Python, written from the same
  [specification](docs/specification.md), shares no code with the first one. The two agree in all 54
  cases, each with a layout, a contract and a size.
- **Planted faults** (mutation testing). Of [117 faults](docs/faults.md), put one at a time into code,
  statements, definitions and one proof, Verus refuses 116. The other one matters only with unsteady
  reads.

## Try it

This needs Linux on x86-64 (nothing else was tried), `make`, a C linker, Python 3.11 or newer,
[rustup](https://rustup.rs), and for the proofs `curl`, `unzip` and glibc 2.38 or newer, as in Ubuntu
24.04. The first runs fetch about 180 MB (Rust, a few crates and Verus) and take about 1.3 GB on the
disk, half of it in `~/.rustup`.

```sh
git clone https://github.com/can-yazicioglu/verified-image-swap
cd verified-image-swap
make demo
make verify
make check
```

`make demo` shows [step by step](results/demo.txt) how a cut loses an image. `make verify` checks the
proofs in about half a minute on two cores, and `make check` runs the tests and both searches in a few
minutes. To see a proof fail, delete the line `flash.erase(target)?;` in [src/copy.rs](src/copy.rs) and
run `make verify` again. `git checkout src/copy.rs` brings it back.

The library is `no_std`, without a heap and without `unsafe`. A boot with L3 takes [1,330 bytes of
code](docs/results.md#size-on-two-instruction-sets) on a 32-bit RISC-V core, with units of four bytes
and without the driver. [docs/contracts.md](docs/contracts.md#what-an-integrator-has-to-do) has an
example and says what the driver, the factory and the application have to make sure of.

## Limits

- The proofs are about a model of flash. Nothing here ran on hardware, and every cut is simulated. No
  boot loader in use was checked.
- The processor has to [stop in time](docs/contracts.md#the-supply) when the power fails. An attacker
  who only cuts the power, at moments of their choice, is covered as long as the flash keeps its
  promises for such cuts. Other faults and [wear](docs/contracts.md#wear) are left out.
- There are no signatures, no choice between images, no automatic way back to the old image, and no
  swap without a scratch sector.
- What lies between C2 and C3 is [left open](docs/proof.md#why-no-code-survives-unsteady-reads), for
  example C3 with a checksum that finds all garbage.
- All sectors have the same size. With L1 the marks for all sectors of an image must fit into [one
  sector](docs/contracts.md#sizes).

## Related work

This project compares sets of promises: for each of them and each layout a swap is proved, or a run
breaks it. What a disk must promise was [written down in 1979][disk]. For flash, the Rust interface
[`NorFlash`][nor] says that a write that was cut leaves the rest of the page unchanged, and the store
of [Wasefire][store] and the proof of [Flashix][flashix] make assumptions close to both promises. The
[tests of embassy-boot][embassy] run its swap on 19 models of flash and RRAM, cut the power, and count
the known ways to fail. [tardigrade][tardigrade] cuts the power of boot loaders in an emulator, also
while they recover.

Crash safety has been proved for storage on disks ([FSCQ][fscq], [VeriBetrKV][veri]) and in flash
([Flashix][flashix], [SCFTL][scftl]), for [transactions][cards] and [C code][tears] on smart cards, and
in Verus ([PoWER][power]). The wallet [PQ1][pq1] has a Verus model of counters in flash, and a [check
in TLA+][tla] that weaker promises break them. Proofs about boot loaders cover, for example, [the
erasure of secrets][secrets], [the choice of a slot][riot] and, with [atomic writes][atomic], [an
update][rocq]. See [docs/sources.md](docs/sources.md) for all sources.

## Folders

- [`src/`](src): The library with its proofs ([a boot in ten
  lines](docs/specification.md#3-mark-layouts))
- [`sim/`](sim), [`counterexamples/`](counterexamples): Power cuts on the compiled library, and runs in
  which something goes wrong
- [`model/`](model): The same search in Python
- [`firmware/`](firmware): The library built for two instruction sets
- [`page/`](page): The web page, built with `make page` (needs Node)
- [`faults/`](faults), [`tools/`](tools), [`results/`](results): Planted faults, scripts, and all
  numbers
- [`docs/`](docs): The [layouts](docs/layouts.md), the [contracts](docs/contracts.md), the
  [proof](docs/proof.md), the [results](docs/results.md), the [specification](docs/specification.md),
  the [planted faults](docs/faults.md), the [sources](docs/sources.md), what each
  [claim](docs/claims.md) rests on, and [third-party software](docs/third-party.md)

## Licence and citation

[MIT](LICENSE), by Can Yazıcıoğlu. To cite this work, use [CITATION.cff](CITATION.cff).

[mcuboot]: https://github.com/mcu-tools/mcuboot/blob/v2.5.0/docs/design.md
[jffs]: https://www.kernel.org/doc/ols/2001/jffs2.pdf
[disk]: https://bwlampson.site/21-CrashRecovery/WebPage.html
[nor]: https://github.com/rust-embedded-community/embedded-storage/blob/9ef12764fcf8f60edbc88920bbe7fb76b466e9ee/embedded-storage/src/nor_flash.rs
[store]: https://github.com/google/wasefire/blob/b26a69664ded0873a89a749ea711c2cd440469f5/crates/store/src/lib.rs
[fscq]: https://github.com/mit-pdos/fscq
[veri]: https://files.usenix.org/s3fs-public/cdn/osdi20-hance.pdf
[flashix]: https://kiv.isse.de/projects-v8/flash.html
[scftl]: https://yunshengtw.github.io/papers/scftl-osdi20.pdf
[cards]: https://rd.springer.com/content/pdf/10.1007/3-540-48119-2_21.pdf
[tears]: https://trustworthy.systems/publications/papers/Andronick_06.pdf
[power]: https://www.usenix.org/system/files/osdi25-leblanc.pdf
[pq1]: https://github.com/EthereumPhone/PQ1/blob/f2a6081414377f8056480b7e6f0abb0edee62504/contracts/verification/verus/src/lib.rs
[tla]: https://github.com/EthereumPhone/PQ1/tree/f2a6081414377f8056480b7e6f0abb0edee62504/contracts/verification/tla
[secrets]: https://doi.org/10.1145/3764860.3768324
[riot]: https://inria.hal.science/hal-03343002v1
[rocq]: https://arxiv.org/abs/2606.02651v3
[atomic]: https://github.com/vbergeron/encore-benchmarks/tree/5af2b9f068328f77b6268b7289a73d4c601d0b9b/workloads/w5_update
[tardigrade]: https://github.com/neilberkman/tardigrade/tree/c68b3c3fd99c883a631164d459febf7bdddcdee8
[embassy]: https://github.com/embassy-rs/embassy/tree/5d6862bcc2b428c63ebfbea0dd0fc40eff5cf64f/embassy-boot/tests/power_fail
