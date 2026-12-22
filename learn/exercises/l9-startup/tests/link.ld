ENTRY(_start)

MEMORY {
  FLASH (rx) : ORIGIN = 0x80000000, LENGTH = 64K
  RAM  (rwx) : ORIGIN = 0x80010000, LENGTH = 16K
}

SECTIONS {
  .text : {
    KEEP(*(.init))
    *(.text*)
    *(.rodata*)
    . = ALIGN(4);
  } > FLASH

  .data : {
    __data_start = .;
    *(.data*)
    . = ALIGN(4);
    __data_end = .;
  } > RAM AT > FLASH
  __data_load = LOADADDR(.data);

  .bss (NOLOAD) : {
    __bss_start = .;
    *(.bss*)
    *(COMMON)
    . = ALIGN(4);
    __bss_end = .;
  } > RAM

  .noinit (NOLOAD) : { *(.noinit.first) *(.noinit*) } > RAM

  __stack = ORIGIN(RAM) + LENGTH(RAM);
}
