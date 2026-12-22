#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Rebuild the bare-metal AVR test programs: AVR_GCC=/path/to/avr-gcc sh build-avr.sh
set -eu
cd "$(dirname "$0")"
for src in buses.c watchdog.c; do
    "${AVR_GCC:-avr-gcc}" -mmcu=atmega328p -DF_CPU=16000000UL -std=gnu11 -Os -Wall -Wextra -s "$src" -o "${src%.c}.elf"
done
chmod 644 buses.elf watchdog.elf
