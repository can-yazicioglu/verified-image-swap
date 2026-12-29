/* The memories of the test bench. The program begins at address 0, where the core starts. */
MEMORY
{
    ROM : ORIGIN = 0x00000000, LENGTH = 64K
    RAM : ORIGIN = 0x20000000, LENGTH = 4K
}

ENTRY(start)
stack_top = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
    .text : { KEEP(*(.start)) *(.text .text.*) } > ROM
    .rodata : { *(.rodata .rodata.*) *(.srodata .srodata.*) } > ROM
    .data : { *(.data .data.*) *(.sdata .sdata.*) *(.bss .bss.*) *(.sbss .sbss.*) } > RAM
    /DISCARD/ : { *(.eh_frame*) *(.riscv.attributes) *(.comment) }
}

/* Nothing prepares variables before the program starts, so there must be none. */
ASSERT(SIZEOF(.data) == 0, "the program has variables in RAM")
