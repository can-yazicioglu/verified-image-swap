# Third-party software

None of these programs is part of this repository. They are fetched when they are needed, at the
versions given here, but for Node and Verilator, which have to be there.

| Name | Version | Licence | Used for |
|---|---|---|---|
| [Rust](https://www.rust-lang.org) | 1.100.1 | MIT or Apache-2.0 | everything in Rust |
| [Verus](https://github.com/verus-lang/verus), with its library `vstd` | 0.2026.12.20.7c69201 | MIT | `make verify`, `make faults` |
| [Z3](https://github.com/Z3Prover/z3) | 4.16.0, comes with Verus | MIT | `make verify`, `make faults` |
| [Node](https://nodejs.org) | 18 or newer, not fetched | MIT | `make page`, which tests the page without a browser, and `make faults` |
| `line_count`, a tool in the source code of Verus | commit 7c69201d | MIT | `make lines`, which builds it with the crates in the `Cargo.lock` of Verus |
| [verus_builtin_macros](https://crates.io/crates/verus_builtin_macros) | 0.0.0-2026-12-20-0236 | MIT | removes the proofs from the code when it is compiled |
| [verus_syn](https://crates.io/crates/verus_syn), [verus_prettyplease](https://crates.io/crates/verus_prettyplease) | 0.0.0-2026-12-06-0432 | MIT or Apache-2.0 | needed by the crate above, at build time only |
| [syn](https://crates.io/crates/syn), [quote](https://crates.io/crates/quote), [proc-macro2](https://crates.io/crates/proc-macro2) | see `Cargo.lock` | MIT or Apache-2.0 | as above |
| [unicode-ident](https://crates.io/crates/unicode-ident) | see `Cargo.lock` | (MIT or Apache-2.0) and Unicode-3.0 | as above |
| [synstructure](https://crates.io/crates/synstructure), [convert_case](https://crates.io/crates/convert_case) | see `Cargo.lock` | MIT | as above |

`make core` also needs a compiler for C++ and two programs for hardware:

| Name | Version | Licence | Used for |
|---|---|---|---|
| [PicoRV32](https://github.com/YosysHQ/picorv32) | commit ef203c2b, one file, checked by its SHA-256 | ISC | the core |
| [Verilator](https://www.veripool.org/verilator/) | 5.020, from Ubuntu 24.04 | LGPL-3.0 or Artistic-2.0 | turns the core into a program |

`make lines` warns of crates that were yanked. They stand in the `Cargo.lock` of Verus, which only
`line_count` uses. The compiled library contains none of the crates. The web page hands out compiled
parts of the standard library of Rust, and beside them the file of copyright notices that comes with
Rust. The model in `model/` and the scripts in `tools/` use the standard library of Python only.
