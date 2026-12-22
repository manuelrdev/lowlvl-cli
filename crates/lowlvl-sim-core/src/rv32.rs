// SPDX-License-Identifier: Apache-2.0
//! A deliberately small RV32I machine for the learning roadmap: the base
//! integer instruction set, RAM, a UART and one GPIO port. No CSRs, traps,
//! interrupts or extensions; `ecall` and `ebreak` stop the program.
//!
//! RAM and the UART sit where QEMU's `virt` board has them, so a program that
//! only prints also runs there.
//!
//! | Address       | What                                                    |
//! |---------------|---------------------------------------------------------|
//! | `0x1000_0000` | UART data: write to send, read to receive               |
//! | `0x1000_0005` | UART status: bit 0 = byte received, bit 5 = ready to send |
//! | `0x1001_0000` | GPIO output, `+4` input, `+8` direction (1 = output)    |
//! | `0x8000_0000` | 256 KiB of RAM (program, data and stack)                |

use crate::elf::{EM_RISCV, Elf};
use std::collections::VecDeque;

pub const RAM_BASE: u32 = 0x8000_0000;
pub const RAM_BYTES: usize = 256 * 1024;
pub const UART: u32 = 0x1000_0000;
pub const GPIO: u32 = 0x1001_0000;
const UART_LSR: u32 = UART + 5;
/// Output kept for the caller; a program that prints forever is cut off here.
const UART_MAX: usize = 1 << 20;

/// Why [`Rv32::run`] returned.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// `ecall`: the program ended; its result is in `a0`.
    Ecall,
    Ebreak,
    /// The cycle budget ran out (usually an endless loop).
    CycleLimit,
    /// An illegal instruction or a bad memory access.
    Fault(String),
}

pub struct Rv32 {
    x: [u32; 32],
    pub pc: u32,
    /// Instructions executed (this model takes one cycle for each).
    pub cycles: u64,
    ram: Vec<u8>,
    pub uart_out: Vec<u8>,
    uart_in: VecDeque<u8>,
    pub gpio_out: u32,
    pub gpio_in: u32,
    pub gpio_dir: u32,
}

impl Default for Rv32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Rv32 {
    pub fn new() -> Self {
        Self {
            x: [0; 32],
            pc: RAM_BASE,
            cycles: 0,
            ram: vec![0; RAM_BYTES],
            uart_out: Vec::new(),
            uart_in: VecDeque::new(),
            gpio_out: 0,
            gpio_in: 0,
            gpio_dir: 0,
        }
    }

    /// Load an ELF into a machine in its power-on state. The stack pointer is
    /// *not* set: that is the startup code's job, as on real hardware.
    pub fn load_elf(&mut self, bytes: &[u8]) -> Result<(), String> {
        let elf = Elf::parse(bytes)?;
        if elf.machine != EM_RISCV {
            return Err("ELF is not for RISC-V (e_machine ≠ 243)".into());
        }
        *self = Self::new();
        for seg in elf.segments.iter().filter(|s| !s.data.is_empty()) {
            let at = ram_index(seg.paddr, seg.data.len()).ok_or_else(|| {
                format!(
                    "program segment at {:#010x} is outside RAM ({RAM_BASE:#010x}, 256 KiB); check the linker script",
                    seg.paddr
                )
            })?;
            self.ram[at..at + seg.data.len()].copy_from_slice(seg.data);
        }
        self.pc = elf.entry;
        Ok(())
    }

    /// Register `x0`..`x31`.
    pub fn reg(&self, n: usize) -> u32 {
        self.x[n & 31]
    }

    fn set(&mut self, n: usize, v: u32) {
        if n != 0 {
            self.x[n] = v;
        }
    }

    /// RAM contents, for tests.
    pub fn memory(&self, addr: u32, len: usize) -> Option<&[u8]> {
        ram_index(addr, len).map(|i| &self.ram[i..i + len])
    }

    pub fn send_serial(&mut self, bytes: &[u8]) {
        self.uart_in.extend(bytes);
    }

    /// Run until the program stops or `limit` more cycles have passed.
    pub fn run(&mut self, limit: u64) -> Stop {
        let end = self.cycles.saturating_add(limit);
        while self.cycles < end {
            match self.step() {
                Ok(None) => {}
                Ok(Some(stop)) => return stop,
                Err(e) => return Stop::Fault(format!("{e} (pc = {:#010x})", self.pc)),
            }
        }
        Stop::CycleLimit
    }

    fn load(&mut self, addr: u32, size: u32) -> Result<u32, String> {
        if !addr.is_multiple_of(size) {
            return Err(format!("misaligned {size}-byte load at {addr:#010x}"));
        }
        if let Some(i) = ram_index(addr, size as usize) {
            return Ok((0..size as usize).fold(0, |v, k| v | (self.ram[i + k] as u32) << (8 * k)));
        }
        match addr {
            UART => Ok(self.uart_in.pop_front().unwrap_or(0) as u32),
            UART_LSR => Ok(0x20 | !self.uart_in.is_empty() as u32),
            _ if (UART..UART + 8).contains(&addr) => Ok(0),
            _ if size == 4 && addr == GPIO => Ok(self.gpio_out),
            _ if size == 4 && addr == GPIO + 4 => {
                // an output pin reads back the level it drives
                Ok(self.gpio_in & !self.gpio_dir | self.gpio_out & self.gpio_dir)
            }
            _ if size == 4 && addr == GPIO + 8 => Ok(self.gpio_dir),
            _ => Err(format!(
                "{size}-byte load from unmapped address {addr:#010x}"
            )),
        }
    }

    fn store(&mut self, addr: u32, size: u32, v: u32) -> Result<(), String> {
        if !addr.is_multiple_of(size) {
            return Err(format!("misaligned {size}-byte store at {addr:#010x}"));
        }
        if let Some(i) = ram_index(addr, size as usize) {
            for k in 0..size as usize {
                self.ram[i + k] = (v >> (8 * k)) as u8;
            }
            return Ok(());
        }
        match addr {
            UART => {
                if self.uart_out.len() < UART_MAX {
                    self.uart_out.push(v as u8);
                }
            }
            // the other 16550 registers are accepted and ignored
            _ if (UART..UART + 8).contains(&addr) => {}
            _ if size == 4 && addr == GPIO => self.gpio_out = v,
            _ if size == 4 && addr == GPIO + 8 => self.gpio_dir = v,
            _ => {
                return Err(format!(
                    "{size}-byte store to unmapped address {addr:#010x}"
                ));
            }
        }
        Ok(())
    }

    fn step(&mut self) -> Result<Option<Stop>, String> {
        let pc = self.pc;
        if !pc.is_multiple_of(4) {
            return Err("misaligned program counter".into());
        }
        let i = ram_index(pc, 4).ok_or("the program counter left RAM")?;
        let w = u32::from_le_bytes([
            self.ram[i],
            self.ram[i + 1],
            self.ram[i + 2],
            self.ram[i + 3],
        ]);
        let illegal = || format!("illegal or unsupported instruction {w:#010x}");
        let (rd, rs1, rs2) = (
            (w >> 7 & 31) as usize,
            (w >> 15 & 31) as usize,
            (w >> 20 & 31) as usize,
        );
        let (f3, f7) = (w >> 12 & 7, w >> 25);
        let (a, b) = (self.x[rs1], self.x[rs2]);
        let imm_i = (w as i32 >> 20) as u32;
        let mut next = pc.wrapping_add(4);
        match w & 0x7F {
            0x37 => self.set(rd, w & 0xFFFF_F000),                  // LUI
            0x17 => self.set(rd, pc.wrapping_add(w & 0xFFFF_F000)), // AUIPC
            0x6F => {
                let imm = (w as i32 >> 31 << 20) as u32
                    | w & 0x000F_F000
                    | (w >> 20 & 1) << 11
                    | (w >> 21 & 0x3FF) << 1;
                self.set(rd, next);
                next = pc.wrapping_add(imm);
            }
            0x67 if f3 == 0 => {
                self.set(rd, next);
                next = a.wrapping_add(imm_i) & !1;
            }
            0x63 => {
                let imm = (w as i32 >> 31 << 12) as u32
                    | (w >> 7 & 1) << 11
                    | (w >> 25 & 0x3F) << 5
                    | (w >> 8 & 0xF) << 1;
                let taken = match f3 {
                    0 => a == b,
                    1 => a != b,
                    4 => (a as i32) < b as i32,
                    5 => a as i32 >= b as i32,
                    6 => a < b,
                    7 => a >= b,
                    _ => return Err(illegal()),
                };
                if taken {
                    next = pc.wrapping_add(imm);
                }
            }
            0x03 => {
                let addr = a.wrapping_add(imm_i);
                let v = match f3 {
                    0 => self.load(addr, 1)? as i8 as u32,
                    1 => self.load(addr, 2)? as i16 as u32,
                    2 => self.load(addr, 4)?,
                    4 => self.load(addr, 1)?,
                    5 => self.load(addr, 2)?,
                    _ => return Err(illegal()),
                };
                self.set(rd, v);
            }
            0x23 if f3 < 3 => {
                let imm = (w as i32 >> 25 << 5) as u32 | w >> 7 & 31;
                self.store(a.wrapping_add(imm), 1 << f3, b)?;
            }
            op @ (0x13 | 0x33) => {
                let imm = op == 0x13;
                let shift = f3 == 1 || f3 == 5;
                // SUB and SRA/SRAI are the only encodings with bit 30 set
                let alt = match f7 {
                    0 => false,
                    0x20 if f3 == 5 || (!imm && f3 == 0) => true,
                    _ if imm && !shift => false,
                    _ => return Err(illegal()),
                };
                let b = if imm { imm_i } else { b };
                let v = match f3 {
                    0 if alt => a.wrapping_sub(b),
                    0 => a.wrapping_add(b),
                    1 => a << (b & 31),
                    2 => ((a as i32) < b as i32) as u32,
                    3 => (a < b) as u32,
                    4 => a ^ b,
                    5 if alt => (a as i32 >> (b & 31)) as u32,
                    5 => a >> (b & 31),
                    6 => a | b,
                    _ => a & b,
                };
                self.set(rd, v);
            }
            0x0F if f3 == 0 => {} // FENCE: one hart, nothing to order
            0x73 if w == 0x0000_0073 || w == 0x0010_0073 => {
                self.cycles += 1;
                self.pc = next;
                return Ok(Some(if w == 0x73 { Stop::Ecall } else { Stop::Ebreak }));
            }
            _ => return Err(illegal()),
        }
        self.pc = next;
        self.cycles += 1;
        Ok(None)
    }
}

fn ram_index(addr: u32, len: usize) -> Option<usize> {
    let i = addr.checked_sub(RAM_BASE)? as usize;
    (i.checked_add(len)? <= RAM_BYTES).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(elf: &[u8]) -> Rv32 {
        let mut m = Rv32::new();
        m.load_elf(elf).unwrap();
        m
    }

    fn words(code: &[u32]) -> Rv32 {
        let mut m = Rv32::new();
        for (i, w) in code.iter().enumerate() {
            m.ram[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
        }
        m
    }

    /// Every RV32I instruction, self-checked in assembly (see
    /// testdata/rv32-isa.S): `a0` is 0, or the number of the failed check.
    #[test]
    fn executes_every_base_instruction() {
        let mut m = machine(include_bytes!("../testdata/rv32-isa.elf"));
        assert_eq!(m.run(100_000), Stop::Ecall);
        assert_eq!(m.reg(10), 0, "failed check number");
        assert!(m.reg(17) >= 40, "all checks ran, not just some");
    }

    /// Compiled C with a stack, .data, .bss, recursion, UART and GPIO.
    #[test]
    fn runs_compiled_c_with_uart_and_gpio() {
        let elf = include_bytes!("../testdata/rv32-c.elf");
        let mut m = machine(elf);
        m.gpio_in = 0b101;
        m.send_serial(b"hi!");
        assert_eq!(m.run(200_000), Stop::Ecall);
        assert_eq!(String::from_utf8_lossy(&m.uart_out), "fib(15)=610\nHI!\n");
        assert_eq!(m.reg(10), 42);
        assert_eq!((m.gpio_dir, m.gpio_out), (0xF0, 0x50));
        let at = Elf::parse(elf).unwrap().symbol("result").unwrap();
        assert_eq!(m.memory(at, 4), Some(&610u32.to_le_bytes()[..]));
    }

    #[test]
    fn stops_are_reported_and_never_hang() {
        assert_eq!(words(&[0x0000_006F]).run(1000), Stop::CycleLimit); // j .
        assert_eq!(words(&[0x0010_0073]).run(1000), Stop::Ebreak);
        let fault = |code: &[u32], what: &str| match words(code).run(1000) {
            Stop::Fault(e) => assert!(e.contains(what), "{e}"),
            other => panic!("{other:?} instead of a fault: {what}"),
        };
        fault(&[0xFFFF_FFFF], "illegal");
        fault(&[0x0220_8033], "illegal"); // mul: the M extension is not RV32I
        fault(&[0x3000_1073], "illegal"); // csrrw
        fault(&[0x0000_2003], "unmapped address 0x00000000"); // lw x0, 0(x0)
        fault(&[0x0010_2003], "misaligned"); // lw x0, 1(x0)
        fault(&[0x0000_0067], "left RAM"); // jr x0
        assert!(Rv32::new().load_elf(b"\x7fELF").is_err());
        let avr = include_bytes!("../testdata/blink-serial.elf");
        assert!(Rv32::new().load_elf(avr).unwrap_err().contains("RISC-V"));
    }
}
