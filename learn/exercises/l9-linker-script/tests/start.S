    .section .init
    .globl _start
_start:
    la   sp, __stack

    la   t0, __data_load
    la   t1, __data_start
    la   t2, __data_end
copy:
    bgeu t1, t2, clear
    lw   t3, 0(t0)
    sw   t3, 0(t1)
    addi t0, t0, 4
    addi t1, t1, 4
    j    copy

clear:
    la   t0, __bss_start
    la   t1, __bss_end
zero:
    bgeu t0, t1, run
    sw   zero, 0(t0)
    addi t0, t0, 4
    j    zero

run:
    call main
    ecall
