# Sources

Everything was read on 22 December 2026. For documents that change, the version is given, and for code
the commit.

## Manuals and measurements

| | Source | What it supports here |
|---|---|---|
| 1 | STMicroelectronics, [RM0351](https://www.st.com/resource/en/reference_manual/rm0351-stm32l47xxx-stm32l48xxx-stm32l49xxx-and-stm32l4axxx-advanced-armbased-32bit-mcus-stmicroelectronics.pdf), STM32L47x to L4Ax, Rev 11, pages 104 and 106 | Only zeros may be programmed over a double word that is not erased. The content is not guaranteed after a reset during an operation |
| 2 | STMicroelectronics, [RM0456](https://www.st.com/resource/en/reference_manual/rm0456-stm32u5-series-armbased-32bit-mcus-stmicroelectronics.pdf), STM32U5, Rev 7, pages 300, 304 and 305 | The same exception for zeros. After a write that a system reset has cut, the page must be erased first |
| 3 | STMicroelectronics, [RM0433](https://www.st.com/resource/en/reference_manual/rm0433-stm32h742-stm32h743753-and-stm32h750-value-line-advanced-armbased-32bit-mcus-stmicroelectronics.pdf), STM32H742 to H753, Rev 9, pages 161 and 173 | Programming a word that is not erased is advised against. The content is not guaranteed after a reset during an operation |
| 4 | Renesas, [RA6M4 User's Manual: Hardware](https://www.renesas.com/en/document/man/ra6m4-group-user-s-manual-hardware?r=1333976), Rev 1.60, page 1786 | No second program step without an erase. Data in an area where an operation was suspended is undefined and should not be read |
| 5 | Nordic Semiconductor, [nRF52840 Product Specification](https://docs.nordicsemi.com/r/bundle/ps_nrf52840/page/nvmc.html), chapter NVMC | Two writes to a word between erases. A page is undefined after an incomplete partial erase |
| 6 | Infineon, [XMC4500 Reference Manual](https://www.infineon.com/assets/row/public/documents/30/44/infineon-xmc4500-rm-v1.6-2016-um-en.pdf), V1.6, pages 8-31 and 8-32 | What a page can look like after a program step that was cut, up to reads that differ. One program step for each page. A cut erase can damage more than its sector |
| 7 | P. Poudel, B. Ray, A. Milenkovic, [Microcontroller Fingerprinting Using Partially Erased NOR Flash Memory Cells](https://par.nsf.gov/servlets/purl/10285910), ACM Transactions on Embedded Computing Systems 20(3), 2021 | Cells of a microcontroller that read differently from time to time after an erase that was stopped early |
| 8 | P. Poudel, B. Ray, A. Milenkovic, [Microcontroller TRNGs Using Perturbed States of NOR Flash Memory Cells](https://alexmilenkovich.github.io/publications/files/ppam_tc19.pdf), IEEE Transactions on Computers 68(2), 2019 | The same after program steps that were stopped early. The paper uses such cells as a source of random numbers |
| 9 | H.-W. Tseng, L. Grupp, S. Swanson, [Understanding the Impact of Power Loss on Flash Memory](https://cseweb.ucsd.edu//~swanson/papers/DAC2011PowerCut.pdf), DAC 2011 | A page that read well after a cut and showed errors later. Measured on NAND chips, not on microcontrollers |

## Earlier proofs

| | Source | What it supports here |
|---|---|---|
| 10 | A. Lattuada and others, [Verus: A Practical Foundation for Systems Verification](https://par.nsf.gov/servlets/purl/10630619), SOSP 2024 | The verifier. Section 4.2.5 describes a log for persistent memory with a proof of crash safety |
| 11 | H. LeBlanc and others, [PoWER Never Corrupts](https://www.usenix.org/system/files/osdi25-leblanc.pdf), OSDI 2025, and its [code](https://github.com/microsoft/verified-storage) at 876c277b | Crash safety as a precondition of each write, in Verus. Section 3.1 has the idea, section 4.1 bits that read differently each time |
| 12 | N. Gordon, C. Weinhold, [Applying Modern Verification Techniques to a Root-of-Trust Bootloader](https://www.barkhauseninstitut.org/fileadmin/user_upload/Publikationen/2025/202510_Gordon_PLOS_VerusBoot.pdf), PLOS 2025 | A boot loader checked with Verus, for the erasure of secrets. It leaves availability for later (section 3.1) |
| 13 | J. Pfähler and others, [Crash-Safe Refinement for a Verified Flash File System](https://www.sosy-lab.org/research/pub/2014-TR.Crash-Safe_Refinement_for_a_Verified_Flash_File_System.pdf), Report 2014-02, Universität Augsburg, and the [project page of Flashix](https://kiv.isse.de/projects-v8/flash.html) | A verified file system for flash. Power cuts are part of the model |
| 14 | D. Sabatier, P. Lartigue, [The Use of the B Formal Method for the Design and the Validation of the Transaction Mechanism for Smart Card Applications](https://rd.springer.com/content/pdf/10.1007/3-540-48119-2_21.pdf), FM 1999 | An update that is done in full or not at all when the card is pulled out, with arbitrary content in the buffer that was being written |
| 15 | Y.-S. Chang and others, [Determinizing Crash Behavior with a Verified Snapshot-Consistent Flash Translation Layer](https://yunshengtw.github.io/papers/scftl-osdi20.pdf), OSDI 2020 | Verified C code for flash in which pages can hold anything after a crash (section 5.1) |
| 16 | V. Bergeron, K. Gorna, [From Rocq to Metal](https://arxiv.org/pdf/2606.02651), arXiv:2606.02651v3, 2026, and its [code](https://github.com/vbergeron/encore-benchmarks) at 5af2b9f0, `workloads/w5_update` | A proof of a firmware update with two slots and a pointer. Each write is atomic, and swaps that copy images are left out |

## Practice

| | Source | What it supports here |
|---|---|---|
| 17 | [MCUboot](https://github.com/mcu-tools/mcuboot) at v2.5.0, `docs/design.md` and `sim/` | Swaps with status entries, and a simulator that stops before a flash operation. Torn writes came to the simulator after this release, with commit 476aba8c |
| 18 | MCUboot, [draft pull request 3059](https://github.com/mcu-tools/mcuboot/pull/3059), opened on 16 December 2026 | Two banks in turn, under discussion for the swap status |
| 19 | [embassy-boot](https://github.com/embassy-rs/embassy/tree/main/embassy-boot) at 5d6862bc | A Rust boot loader that swaps with progress marks |
| 20 | embassy, [issue 7235](https://github.com/embassy-rs/embassy/issues/7235), closed on 22 October 2026 | A cut during the erase of the progress marks could mix two images. Fixed on the main branch |
