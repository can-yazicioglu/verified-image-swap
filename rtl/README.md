# The library on a RISC-V core

`make core` does the search with images of one sector once more, but here the library is machine code
for a 32-bit RISC-V core (RV32IMC). The core is [PicoRV32](https://github.com/YosysHQ/picorv32), which
is written in Verilog, and [Verilator](https://www.veripool.org/verilator/) simulates it clock cycle by
clock cycle (RTL simulation). `rtl/build.sh` fetches the one file of the core and builds everything. So
the search also covers what the compiler makes of the library for this core, that 4 KB of RAM are
enough, and that nothing depends on what the RAM and the registers hold at the start.

```
sim/                       bench.cpp                          picorv32.v
the search, which   pipe   ROM, RAM, and the registers  bus   the core, which runs
plays the flash    <---->  of a flash controller       <--->  the program in program/
```

- Each time the power comes on, the program makes one call of the library: `format`, `boot`, `request`,
  or `confirm` for an image on trial. Its flash driver writes a command into the registers of the
  controller, and the search answers for the flash.
- If the power fails, the search says so instead. Then the core is thrown away where it stands, with
  its registers and its RAM. The next one starts with random bits in both, and so do the registers of
  the controller. So nothing but the flash can carry anything over a cut.
- Each case is then compared with the same case with the library that is compiled for this computer:
  every read, every erase and every program step of all runs, in the same order, the numbers of states,
  of runs and of cuts, and the smallest numbers of cuts where a layout breaks. All of them have to be
  the same.

[docs/results.md](../docs/results.md#on-a-risc-v-core) has the numbers.

## What this does not show

This is a simulation as well. `Floor` is not part of it. An error of the flash is always a power cut
here, so nothing is said about how the driver on the core passes one on. The controller answers at
once, so nothing is said about timing. The power fails only during, before and after an operation of
the flash. Between two operations a cut leaves the same in the flash as right before the second one,
and nothing else outlasts it. What a real core does while its supply is falling, for example a wild
write to the flash, is not simulated. A chip has to prevent that with a detector that resets the core
in time.
