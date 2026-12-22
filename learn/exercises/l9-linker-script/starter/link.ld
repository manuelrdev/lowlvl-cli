ENTRY(_start)

MEMORY {
  FLASH (rx) : ORIGIN = 0x80000000, LENGTH = 64K
  /* TODO: RAM */
}

SECTIONS {
  .text : {
    KEEP(*(.init))
    *(.text*)
    *(.rodata*)
    . = ALIGN(4);
  } > FLASH

  /* TODO: .data, .bss, and the symbols for start.S */
}
