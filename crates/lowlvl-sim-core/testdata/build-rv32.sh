#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Rebuild the RV32I test programs: RISCV_GCC=/path/to/riscv32-esp-elf-gcc sh build-rv32.sh
set -eu
cd "$(dirname "$0")"
cc=${RISCV_GCC:-riscv32-esp-elf-gcc}
for src in rv32-isa.S rv32-c.c; do
    "$cc" -march=rv32i -mabi=ilp32 -mno-relax -Os -ffreestanding -fno-builtin -nostdlib -Wall -Wextra \
        -Wl,--build-id=none -Wl,--no-warn-rwx-segments -T rv32.ld "$src" -o "${src%.*}.elf"
done
