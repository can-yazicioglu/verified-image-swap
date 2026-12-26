# What the README says, and what it rests on

`make claims` checks this page. Every sentence of the README stands here word for word, and every
sentence of the section that puts its figure into words. Only the badge, the headings and the block
with the commands are left out. The second column says what a sentence rests on:

- **results/...** is a value in this file. It is compared with the file and with the sentence.
- **proof** is a function that Verus has accepted. All of them are in
  [results/proofs.json](../results/proofs.json).
- **source** is a row of [sources.md](sources.md).
- **fault** is a planted fault that went as expected, see [faults.md](faults.md).
- **file** is the place where it can be seen.
- **make** is a command that shows it.
- **why** is a reason in words, for an explanation, a limit or an instruction.

Every number that a sentence writes in digits has to stand in the second column too. The words in the
figure itself are drawn by [tools/figure.py](../tools/figure.py). Its numbers come from `results/`, but
for the 25 seconds and the prices in erases, which are typed in.

## The question and the answer

| What the README says | What it rests on |
|---|---|
| What must flash memory promise before a firmware swap can survive every power cut? | why: the question |
| Answer, proved for a model of flash: two promises are enough, if the code keeps its progress in the right way. Steady reads. What a cut has hit may hold anything, but it reads the same every time until the next erase. A complete erase repairs it. No other damage. Nothing else changes. But if what a cut has hit can show anything at every read, no code that relies on this flash alone can do it. | proof one_update<br>proof any_life<br>proof no_code_survives_unsteady_reads<br>proof cut_erase_leaves_anything<br>proof cut_program_step_leaves_anything<br>fault "The flash does not promise steady reads of a unit that was cut"<br>fault "The flash does not promise that an erase that is cut leaves the other sectors alone"<br>file [src/flash.rs](../src/flash.rs)<br>file [src/model.rs](../src/model.rs) |
| None of the six chip manuals that were read makes the first promise, and at least four leave room for damage elsewhere. | [source 1](sources.md#manuals-and-measurements), which leaves room<br>[source 2](sources.md#manuals-and-measurements)<br>[source 3](sources.md#manuals-and-measurements), which leaves room<br>[source 4](sources.md#manuals-and-measurements), which leaves room<br>[source 5](sources.md#manuals-and-measurements)<br>[source 6](sources.md#manuals-and-measurements), which leaves room and says that reads may differ<br>file [docs/contracts.md](../docs/contracts.md) |
| Flash is erased in sectors and programmed in much smaller units. Firmware is usually built to run from one fixed place in it, slot A. A new image arrives in slot B. To keep the old one as well, an update can exchange the two, sector by sector, through a scratch sector, as MCUboot can. The application asks for this (a request), and the boot loader does it at the next power-on (a boot). Each sector takes three copies: A to scratch, B to A, scratch to B. After each copy the boot sets a mark, so that the next boot can go on after a power cut. A way to keep the marks is a layout, and what flash promises is a contract. | [source 40](sources.md#practice), with the reason under "Image slots" and the exchange under "Swap using scratch"<br>[source 46](sources.md#practice)<br>file [src/slots.rs](../src/slots.rs)<br>file [src/flash.rs](../src/flash.rs)<br>file [docs/layouts.md](../docs/layouts.md)<br>file [docs/contracts.md](../docs/contracts.md) |
| With the two promises and no more (contract C2), the Rust code in this repository survives any finite number of cuts, if it keeps its marks in two logs, with a pointer to the one that counts (layout L3). To survive means that the device starts again, that no image is lost, that the first boot without a cut finishes the swap that was asked for, and that after it nothing moves until the next request. | proof one_update<br>proof any_life<br>proof boot<br>file [src/marks/two_logs.rs](../src/marks/two_logs.rs)<br>file [docs/proof.md](../docs/proof.md) |
| If each read of a unit that was cut can show anything (contract C3), no code that relies on this flash alone survives every number of cuts, whatever it reads, writes and checks. Both are proved, the second one even for a flash that is kinder than C3. What lies in between is left open. Without the second promise a cut could wipe the whole flash. | proof one_update<br>proof any_life<br>proof no_code_survives_unsteady_reads<br>file [src/unsteady.rs](../src/unsteady.rs)<br>why: without the second promise nothing says what is left of the images, and [the page on the proof](proof.md#why-no-code-survives-unsteady-reads) says why the theorem holds under C3 too, and what is known of the cases in between |

## The figure

| What the README says | What it rests on |
|---|---|
| Three layouts under three contracts, C1 zero again, C2 one attempt and C3 unsteady reads. L1, marks and a flag, is proved under C1. L2, three records in turn, and L3, two logs and a pointer, are proved under C1 and C2. These cases have a tick. L1 under C2 and all three under C3 have a cross, since one cut can lose an image there. | proof one_update<br>proof any_life<br>`results/summary.json cuts_until_failure.L1 under C2.image_lost = 1`<br>`results/summary.json cuts_until_failure.L1 under C3.image_lost = 1`<br>`results/summary.json cuts_until_failure.L2 under C3.image_lost = 1`<br>`results/summary.json cuts_until_failure.L3 under C3.image_lost = 1` |
| The lower half shows in three steps how one cut loses an image with L1 under C2. The next paragraph links to all of this in words. | file [tools/figure.py](../tools/figure.py)<br>file [counterexamples/L1_C2_image-lost.txt](../counterexamples/L1_C2_image-lost.txt)<br>file [docs/layouts.md](../docs/layouts.md) |
| Each tick is a proof in Verus about the Rust code itself, and each cross is a run that can be replayed. docs/layouts.md explains the three layouts and has the figure in words. | proof one_update<br>proof any_life<br>file [sim/Cargo.toml](../sim/Cargo.toml)<br>file [counterexamples/L1_C2_image-lost.txt](../counterexamples/L1_C2_image-lost.txt)<br>file [counterexamples/L1_C3_image-lost.txt](../counterexamples/L1_C3_image-lost.txt)<br>file [counterexamples/L2_C3_image-lost.txt](../counterexamples/L2_C3_image-lost.txt)<br>file [counterexamples/L3_C3_image-lost.txt](../counterexamples/L3_C3_image-lost.txt)<br>file [docs/layouts.md](../docs/layouts.md) |
| Cut the power yourself: a web page runs the compiled code on a simulated flash, and you try to lose an image. | file [page/src/lib.rs](../page/src/lib.rs)<br>file [page/page.js](../page/page.js)<br>make page |

This is [the figure in words](layouts.md#the-figure-in-words):

| What the page says | What it rests on |
|---|---|
| The table in the figure of the README says what is proved (a tick), what breaks (a cross), and how many sectors with marks a boot erases that has work to do: | file [tools/figure.py](../tools/figure.py) |
| L1, marks and a flag. Under C1 it is proved, and a boot erases no mark sector. Under C2 and C3 one cut can lose an image. | proof one_update<br>fault "The table says that L1 holds under C2"<br>file [src/marks/flag_and_marks.rs](../src/marks/flag_and_marks.rs)<br>`results/summary.json cuts_until_failure.L1 under C2.image_lost = 1`<br>`results/summary.json cuts_until_failure.L1 under C3.image_lost = 1` |
| L2, three records in turn. Under C1 and C2 it is proved, with one erase for each copy. Under C3 one cut can lose an image. | proof one_update<br>file [src/marks/rotating_records.rs](../src/marks/rotating_records.rs)<br>`results/summary.json cuts_until_failure.L2 under C3.image_lost = 1` |
| L3, two logs and a pointer. Under C1 and C2 it is proved, with two erases. Under C3 one cut can lose an image. | proof one_update<br>file [src/marks/two_logs.rs](../src/marks/two_logs.rs)<br>`results/summary.json cuts_until_failure.L3 under C3.image_lost = 1` |
| For L3 this counts on a log with room for all marks. | file [src/marks/two_logs.rs](../src/marks/two_logs.rs)<br>file [results/cost.txt](../results/cost.txt) |
| The three pictures below the table show how one cut breaks L1 under C2, with images of one sector: The power fails in the second of three marks. The first one is set, and the other two read as erased. Both slots hold the new image and the scratch sector the old one. The next boot sets the second mark again, which is against C2, and then the third one, and the swap is done. Slot A holds the new image and slot B the old one. The second mark still reads as erased. So the boot after that repeats the second copy, from slot B to slot A, and the new image is gone. | file [counterexamples/L1_C2_image-lost.txt](../counterexamples/L1_C2_image-lost.txt)<br>make demo |
| The last line of the figure says 406 lines of code, 479 to trust, 2,232 of proof, 25 seconds to verify, and 156,033,293 states in one case. results.md explains these numbers. | `results/summary.json lines.compiled = 406`<br>`results/summary.json lines.trusted = 479`<br>`results/summary.json lines.statements_and_proofs = 2,232`<br>`results/summary.json most_states = 156,033,293`<br>why: Verus took 25 seconds, see results.md<br>file [docs/results.md](../docs/results.md) |

## The three contracts

| What the README says | What it rests on |
|---|---|
| In all three, an erase turns a sector into ones, and then each unit can be programmed once. A mark takes one unit. L1 sets it by writing zeros, and boot loaders in use keep similar marks. | [source 42](sources.md#practice)<br>[source 40](sources.md#practice)<br>file [src/flash.rs](../src/flash.rs)<br>file [src/marks/units.rs](../src/marks/units.rs)<br>file [src/marks/flag_and_marks.rs](../src/marks/flag_and_marks.rs)<br>file [docs/specification.md](../docs/specification.md) |
| C1, zero again, adds a third promise: if a unit reads as erased after its programming was cut, it can still be set to zeros. | file [src/model.rs](../src/model.rs)<br>fault "C1 lets zeros go over a unit after an erase that was cut" |
| L1 needs this. A boot goes on at the first mark that is not set, and if a cut has hit this one, it gets a second attempt. | file [src/marks/flag_and_marks.rs](../src/marks/flag_and_marks.rs)<br>fault "The table says that L1 holds under C2" |
| But several manuals ask for an erase first, or advise it. | file [docs/contracts.md](../docs/contracts.md)<br>[source 2](sources.md#manuals-and-measurements), which asks for it after a write that a system reset has cut<br>[source 3](sources.md#manuals-and-measurements), which advises it<br>[source 4](sources.md#manuals-and-measurements)<br>[source 6](sources.md#manuals-and-measurements), with an exception for its marker |
| C2, one attempt, is the two promises and no more. | file [src/model.rs](../src/model.rs) |
| With L1 one cut can now lose an image and leave a mixture of the two in slot A, if the second attempt has no effect and the chip does not say so. (No manual that was read describes such a chip.) If the chip refuses it, the device may never start again. | `results/summary.json cuts_until_failure.L1 under C2.image_lost = 1`<br>[source 2](sources.md#manuals-and-measurements), which leaves open whether the chip says so<br>file [counterexamples/L1_C2_image-lost.txt](../counterexamples/L1_C2_image-lost.txt)<br>file [counterexamples/L1_C2_mixture.txt](../counterexamples/L1_C2_mixture.txt)<br>file [docs/layouts.md](../docs/layouts.md)<br>file [sim/tests/sizes_and_places.rs](../sim/tests/sizes_and_places.rs)<br>why: its test `l1_gets_stuck_if_the_chip_refuses_a_second_attempt` cuts a boot in each mark |
| Two small changes do not save L1. | file [docs/layouts.md](../docs/layouts.md)<br>file [sim/tests/broken_layouts.rs](../sim/tests/broken_layouts.rs)<br>why: its test `the_last_mark_does_not_save_l1` searches one of the changes<br>file [model/test_model.py](../model/test_model.py)<br>why: its test `test_a_mark_for_the_whole_swap_does_not_save_l1` searches another one |
| L2 and L3 hold. They write only to flash that was erased since the last power-on, and keep the old marks until the new ones are complete. | proof one_update<br>proof any_life<br>fault "The table says that L1 holds under C2"<br>file [src/marks/rotating_records.rs](../src/marks/rotating_records.rs)<br>file [src/marks/two_logs.rs](../src/marks/two_logs.rs) |
| C3, unsteady reads, is C2, but what a cut has hit can show something else at each read, until a complete erase. If a cut hits a request, the next boot can find nothing to do, and the one after it can start a swap, although nobody has asked again. By then the application may have half a new image in slot B, and all three layouts then copy this half to slot A (a test). | `results/summary.json cuts_until_failure.L1 under C3.image_lost = 1`<br>`results/summary.json cuts_until_failure.L2 under C3.image_lost = 1`<br>`results/summary.json cuts_until_failure.L3 under C3.image_lost = 1`<br>file [counterexamples](../counterexamples)<br>file [sim/tests/unsteady_reads.rs](../sim/tests/unsteady_reads.rs) |
| Real parts have to be tested before a tick or a cross says anything about them. | file [docs/contracts.md](../docs/contracts.md)<br>why: no manual that was read makes both promises |
| Power-fail tests of the file system JFFS found unstable bits after erases that were cut. | [source 11](sources.md#manuals-and-measurements), page 7 |

## How it was checked

| What the README says | What it rests on |
|---|---|
| Proofs. They cover images of any size and content, any finite number of cuts, also during recovery, and any number of updates. | proof one_update<br>proof any_life<br>file [src/theorems.rs](../src/theorems.rs) |
| The code cannot panic, no sum overflows, and no other sector changes. | proof boot<br>proof request<br>proof any_life |
| Nobody has to trust the code or its proof, only what stands here: the tools, the flash and its driver, and 479 lines with the model of flash and the statements. The theorems about any code have 166 more. | `results/summary.json lines.trusted = 479`<br>`results/summary.json lines.any_code_trusted = 166`<br>file [docs/proof.md](../docs/proof.md)<br>file [tools/check_trusted.py](../tools/check_trusted.py) |
| Power cuts on the compiled code. On a simulated flash, a search follows what a cut before, during and after every erase and program step of a boot or a request can leave, from every state that earlier cuts and new images can lead to. | file [sim/src/case.rs](../sim/src/case.rs)<br>file [sim/src/torn.rs](../sim/src/torn.rs)<br>file [sim/src/search/mod.rs](../sim/src/search/mod.rs)<br>file [sim/src/search/real_cuts.rs](../sim/src/search/real_cuts.rs)<br>file [docs/results.md](../docs/results.md) |
| The images have up to three sectors, and a few kinds of content stand for all that a cut can leave. The largest case has 156,033,293 states. Many of them look the same to the library, so 940,702 runs cover them all. | file [sim/src/case.rs](../sim/src/case.rs)<br>file [sim/src/torn.rs](../sim/src/torn.rs)<br>`results/summary.json most_states = 156,033,293`<br>`results/summary.json runs_for_them = 940,702`<br>file [docs/results.md](../docs/results.md)<br>why: this page says why these kinds are enough, and how states are counted without a run |
| A second program. A model in Python, written from the same specification, shares no code with the first one. The two agree in all 54 cases, each with a layout, a contract and a size. | file [docs/specification.md](../docs/specification.md)<br>file [model/](../model/)<br>file [tools/report.py](../tools/report.py)<br>`results/summary.json cases = 54`<br>why: tools/report.py compares the number of states if a layout holds, and the numbers of cuts if it breaks |
| Planted faults (mutation testing). Of 117 faults, put one at a time into code, statements, definitions and one proof, Verus refuses 116. The other one matters only with unsteady reads. | `results/summary.json faults.planted = 117`<br>`results/summary.json faults.refused_by_the_proof = 116`<br>fault "Garbage in all three records counts as a number of steps"<br>file [docs/faults.md](../docs/faults.md) |

## Try it

| What the README says | What it rests on |
|---|---|
| This needs Linux on x86-64 (nothing else was tried), make, a C linker, Python 3.11 or newer, rustup, and for the proofs curl, unzip and glibc 2.38 or newer, as in Ubuntu 24.04. The first runs fetch about 180 MB (Rust, a few crates and Verus) and take about 1.3 GB on the disk, half of it in ~/.rustup. | file [rust-toolchain.toml](../rust-toolchain.toml)<br>file [tools/get-verus.sh](../tools/get-verus.sh)<br>why: the solver in this Verus asks for version 2.38 of glibc, and Ubuntu 24.04 has 2.39<br>why: the scripts use tomllib, which came with Python 3.11<br>why: the files of Rust for Linux have 135 MB together, the one of Verus has 40 MB, and a list and the crates have 2 MB, which makes about 180 MB<br>why: on Linux, after `make demo`, `make verify` and `make check`, Rust takes 652 MB, `target/` 484 MB and `.verus/` 158 MB, together 1.3 GB |
| make demo shows step by step how a cut loses an image. make verify checks the proofs in about half a minute on two cores, and make check runs the tests and both searches in a few minutes. | make demo<br>make verify<br>make check<br>file [results/demo.txt](../results/demo.txt)<br>file [docs/results.md](../docs/results.md) |
| To see a proof fail, delete the line flash.erase(target)?; in src/copy.rs and run make verify again. git checkout src/copy.rs brings it back. | fault "The target is not erased"<br>make verify |
| The library is no_std, without a heap and without unsafe. | file [src/lib.rs](../src/lib.rs)<br>make firmware |
| A boot with L3 takes 1,330 bytes of code on a 32-bit RISC-V core, with units of four bytes and without the driver. docs/contracts.md has an example and says what the driver, the factory and the application have to make sure of. | `results/summary.json size.riscv32imc-unknown-none-elf.L3.together = 1,330`<br>file [firmware/src/main.rs](../firmware/src/main.rs)<br>file [docs/contracts.md](../docs/contracts.md) |

## Limits

| What the README says | What it rests on |
|---|---|
| The proofs are about a model of flash. Nothing here ran on hardware, and every cut is simulated. No boot loader in use was checked. | why: a limit |
| The processor has to stop in time when the power fails. An attacker who only cuts the power, at moments of their choice, is covered as long as the flash keeps its promises for such cuts. Other faults and wear are left out. | proof any_life<br>why: it holds for cuts at any moments, and the rest is a limit, with details in docs/contracts.md<br>file [docs/contracts.md](../docs/contracts.md) |
| There are no signatures, no choice between images, no automatic way back to the old image, and no swap without a scratch sector. | why: a limit |
| What lies between C2 and C3 is left open, for example C3 with a checksum that finds all garbage. | why: a limit, and docs/proof.md says what is known about it<br>file [docs/proof.md](../docs/proof.md) |
| All sectors have the same size. With L1 the marks for all sectors of an image must fit into one sector. | file [src/flash.rs](../src/flash.rs)<br>file [src/marks/flag_and_marks.rs](../src/marks/flag_and_marks.rs)<br>file [src/theorems.rs](../src/theorems.rs) |

## Related work

| What the README says | What it rests on |
|---|---|
| This project compares sets of promises: for each of them and each layout a swap is proved, or a run breaks it. | file [src/theorems.rs](../src/theorems.rs)<br>file [docs/results.md](../docs/results.md) |
| What a disk must promise was written down in 1979. | [source 52](sources.md#what-storage-promises), a report of June 1979 |
| For flash, the Rust interface NorFlash says that a write that was cut leaves the rest of the page unchanged, and the store of Wasefire and the proof of Flashix make assumptions close to both promises. | [source 60](sources.md#what-storage-promises)<br>[source 61](sources.md#what-storage-promises)<br>[source 21](sources.md#earlier-proofs), in the assumptions of the project page |
| The tests of embassy-boot run its swap on 19 models of flash and RRAM, cut the power, and count the known ways to fail. tardigrade cuts the power of boot loaders in an emulator, also while they recover. | [source 42](sources.md#practice), with the constant COUNT = 19 in zoo.rs<br>[source 44](sources.md#practice) |
| Crash safety has been proved for storage on disks (FSCQ, VeriBetrKV) and in flash (Flashix, SCFTL), for transactions and C code on smart cards, and in Verus (PoWER). | [source 28](sources.md#earlier-proofs)<br>[source 59](sources.md#what-storage-promises)<br>[source 21](sources.md#earlier-proofs)<br>[source 24](sources.md#earlier-proofs)<br>[source 23](sources.md#earlier-proofs)<br>[source 33](sources.md#earlier-proofs)<br>[source 18](sources.md#earlier-proofs) |
| The wallet PQ1 has a Verus model of counters in flash, and a check in TLA+ that weaker promises break them. | [source 27](sources.md#earlier-proofs) |
| Proofs about boot loaders cover, for example, the erasure of secrets, the choice of a slot and, with atomic writes, an update. | [source 19](sources.md#earlier-proofs)<br>[source 20](sources.md#earlier-proofs)<br>[source 25](sources.md#earlier-proofs) |
| See docs/sources.md for all sources. | file [docs/sources.md](../docs/sources.md) |

## Folders and licence

| What the README says | What it rests on |
|---|---|
| src/: The library with its proofs (a boot in ten lines) | file [src/swap.rs](../src/swap.rs)<br>file [docs/specification.md](../docs/specification.md) |
| sim/, counterexamples/: Power cuts on the compiled library, and runs in which something goes wrong | file [sim/src/main.rs](../sim/src/main.rs)<br>file [counterexamples](../counterexamples) |
| model/: The same search in Python | file [model/search.py](../model/search.py) |
| firmware/: The library built for two instruction sets | file [firmware/src/main.rs](../firmware/src/main.rs) |
| page/: The web page, built with make page (needs Node) | file [page/index.html](../page/index.html)<br>make page |
| faults/, tools/, results/: Planted faults, scripts, and all numbers | file [faults/faults.toml](../faults/faults.toml)<br>file [tools](../tools)<br>file [results](../results) |
| docs/: The layouts, the contracts, the proof, the results, the specification, the planted faults, the sources, what each claim rests on, and third-party software | file [docs/layouts.md](../docs/layouts.md)<br>file [docs/contracts.md](../docs/contracts.md)<br>file [docs/proof.md](../docs/proof.md)<br>file [docs/results.md](../docs/results.md)<br>file [docs/specification.md](../docs/specification.md)<br>file [docs/faults.md](../docs/faults.md)<br>file [docs/sources.md](../docs/sources.md)<br>file [docs/claims.md](../docs/claims.md)<br>file [docs/third-party.md](../docs/third-party.md) |
| MIT, by Can Yazıcıoğlu. | file [LICENSE](../LICENSE) |
| To cite this work, use CITATION.cff. | file [CITATION.cff](../CITATION.cff) |
