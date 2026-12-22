// SPDX-License-Identifier: Apache-2.0
//! A pure-Rust ATmega328P (Arduino UNO R3 / Nano) at 16 MHz.
//!
//! Runs real compiled firmware (Intel HEX or ELF) with the peripherals the
//! Arduino core and common libraries use: GPIO ports B/C/D with pull-ups,
//! Timer0/1/2 (normal, CTC and PWM modes, compare/overflow interrupts),
//! USART0 with real byte timing, the 10-bit ADC (voltages come from the
//! circuit solver), INT0/INT1, pin-change interrupts, a TWI (I2C) master
//! talking to virtual I2C devices, an SPI master with virtual SPI devices, the
//! watchdog and the 1 KiB EEPROM.

pub mod cpu;
pub mod load;

use cpu::{Op, PtrMode, decode};
use std::collections::VecDeque;

pub const CLOCK_HZ: u64 = 16_000_000;
pub const FLASH_BYTES: usize = 32 * 1024;
const DATA_BYTES: usize = 0x900;
const RAMEND: u16 = 0x8FF;
const EEPROM_BYTES: usize = 1024;

// SREG bits
const C: u8 = 0;
const Z: u8 = 1;
const N: u8 = 2;
const V: u8 = 3;
const S: u8 = 4;
const H: u8 = 5;
const T: u8 = 6;
const I: u8 = 7;

// Data-space addresses of the registers we model.
const PINB: usize = 0x23;
const PINC: usize = 0x26;
const PIND: usize = 0x29;
const TIFR0: usize = 0x35;
const TIFR1: usize = 0x36;
const TIFR2: usize = 0x37;
const PCIFR: usize = 0x3B;
const EIFR: usize = 0x3C;
const EIMSK: usize = 0x3D;
const EECR: usize = 0x3F;
const EEDR: usize = 0x40;
const EEARL: usize = 0x41;
const TCCR0A: usize = 0x44;
const TCCR0B: usize = 0x45;
const TCNT0: usize = 0x46;
const OCR0A: usize = 0x47;
const OCR0B: usize = 0x48;
const SPCR: usize = 0x4C;
const SPSR: usize = 0x4D;
const SPDR: usize = 0x4E;
const MCUSR: usize = 0x54;
const SPL: usize = 0x5D;
const SPH: usize = 0x5E;
const SREG: usize = 0x5F;
const WDTCSR: usize = 0x60;
const PCICR: usize = 0x68;
const EICRA: usize = 0x69;
const PCMSK0: usize = 0x6B;
const TIMSK0: usize = 0x6E;
const TIMSK1: usize = 0x6F;
const TIMSK2: usize = 0x70;
const ADCL: usize = 0x78;
const ADCH: usize = 0x79;
const ADCSRA: usize = 0x7A;
const ADCSRB: usize = 0x7B;
const ADMUX: usize = 0x7C;
const TCCR1A: usize = 0x80;
const TCCR1B: usize = 0x81;
const TCNT1L: usize = 0x84;
const TCNT1H: usize = 0x85;
const ICR1L: usize = 0x86;
const ICR1H: usize = 0x87;
const OCR1AL: usize = 0x88;
const OCR1AH: usize = 0x89;
const OCR1BL: usize = 0x8A;
const OCR1BH: usize = 0x8B;
const TCCR2A: usize = 0xB0;
const TCCR2B: usize = 0xB1;
const TCNT2: usize = 0xB2;
const OCR2A: usize = 0xB3;
const OCR2B: usize = 0xB4;
const TWSR: usize = 0xB9;
const TWDR: usize = 0xBB;
const TWCR: usize = 0xBC;
const UCSR0A: usize = 0xC0;
const UCSR0B: usize = 0xC1;
const UBRR0L: usize = 0xC4;
const UDR0: usize = 0xC6;

/// Interrupt vector numbers.
mod vec {
    pub const INT0: u8 = 1;
    pub const PCINT0: u8 = 3;
    pub const WDT: u8 = 6;
    pub const TIMER2_COMPA: u8 = 7;
    pub const TIMER2_COMPB: u8 = 8;
    pub const TIMER2_OVF: u8 = 9;
    pub const TIMER1_COMPA: u8 = 11;
    pub const TIMER1_COMPB: u8 = 12;
    pub const TIMER1_OVF: u8 = 13;
    pub const TIMER0_COMPA: u8 = 14;
    pub const TIMER0_COMPB: u8 = 15;
    pub const TIMER0_OVF: u8 = 16;
    pub const SPI_STC: u8 = 17;
    pub const USART_RX: u8 = 18;
    pub const USART_UDRE: u8 = 19;
    pub const USART_TX: u8 = 20;
    pub const ADC: u8 = 21;
    pub const TWI: u8 = 24;
}

/// Arduino pin numbering: D0–D7 = PD0–7, D8–D13 = PB0–5, A0–A5 (D14–D19) = PC0–5.
pub const PINS: usize = 20;

fn pin_port(pin: usize) -> (usize, u8) {
    match pin {
        0..=7 => (PIND, pin as u8),
        8..=13 => (PINB, (pin - 8) as u8),
        _ => (PINC, (pin - 14) as u8),
    }
}

/// Arduino pin of a port/bit, if it is broken out.
fn port_pin(port: usize, bit: u8) -> Option<usize> {
    let pin = match port {
        PIND => bit as usize,
        PINB if bit < 6 => 8 + bit as usize,
        PINC if bit < 6 => 14 + bit as usize,
        _ => return None,
    };
    Some(pin)
}

/// How a pin is being driven right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinDrive {
    /// Input; `pullup` = internal 20–50 kΩ pull-up enabled.
    Input { pullup: bool },
    /// Output at a fixed level.
    Output(bool),
    /// Hardware PWM with this duty cycle (0..=1) and frequency.
    Pwm { duty: f32, hz: f32 },
}

/// An I2C peripheral on the simulated bus.
pub trait I2cDevice: Send {
    fn address(&self) -> u8;
    /// Start of a transfer addressed to this device; `read` = SLA+R.
    fn start(&mut self, _read: bool) {}
    /// A byte written by the master; return `true` to ACK.
    fn write(&mut self, byte: u8) -> bool;
    /// The next byte for the master.
    fn read(&mut self) -> u8;
    fn stop(&mut self) {}
    /// Lets the simulation downcast to the concrete device for rendering.
    fn as_any(&self) -> &dyn std::any::Any;
    /// Take over the register state of the device this one replaces (its
    /// readings changed while the sketch runs).
    fn inherit(&mut self, _old: &dyn I2cDevice) {}
}

/// An SPI peripheral with its own chip-select pin (active low).
pub trait SpiDevice: Send {
    /// Chip select went low (`true`) or high.
    fn select(&mut self, _on: bool) {}
    /// Exchange one byte. `mode` is the SPI mode (0–3) of the master.
    fn transfer(&mut self, byte: u8, mode: u8) -> u8;
}

struct SpiSlot {
    cs: usize,
    selected: bool,
    dev: Box<dyn SpiDevice>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum TwiPhase {
    #[default]
    Idle,
    Address,
    Write,
    Read,
}

struct Timer {
    /// Cycles accumulated toward the next prescaled tick.
    acc: u32,
    /// Counting down (phase-correct modes, upper half).
    down: bool,
}

/// The whole microcontroller.
pub struct Atmega328p {
    pub flash: Vec<u16>,
    ops: Vec<Op>,
    data: Vec<u8>,
    eeprom: Vec<u8>,
    pub pc: u32,
    pub cycles: u64,
    /// The instruction after SEI/RETI runs before any interrupt.
    irq_hold: bool,
    sleeping: bool,
    timers: [Timer; 3],
    timer1_temp: u8,
    /// Externally driven pin levels (from the circuit), for input pins.
    ext_level: [bool; PINS],
    /// Analog voltages on A0–A7, in volts (A6 and A7: Nano only).
    pub analog: [f32; 8],
    pub vcc: f32,
    pub aref: f32,
    adc_done_at: Option<u64>,
    usart_tx_free_at: u64,
    usart_rx: VecDeque<u8>,
    usart_rx_next: u64,
    /// Bytes transmitted by USART0 since the last [`take_serial`](Self::take_serial).
    tx_out: Vec<u8>,
    /// Pin edges `(cycle, pin, level)` since the last drain (capped).
    edges: Vec<(u64, u8, bool)>,
    last_out: [PinDrive; PINS],
    /// A pin's drive changed since [`take_drive_changed`](Self::take_drive_changed).
    drive_changed: bool,
    /// Stop [`run_until`](Self::run_until) at the first changed drive from
    /// this cycle on, so that a scope sees the circuit right at the edge.
    pub stop_from: u64,
    i2c: Vec<Box<dyn I2cDevice>>,
    twi_phase: TwiPhase,
    twi_dev: Option<usize>,
    twi_started: bool,
    /// Bytes clocked out over SPI.
    pub spi_out: Vec<u8>,
    spi: Vec<SpiSlot>,
    /// Watchdog: when it was last reset, and until when WDTCSR is unlocked.
    wdt_from: u64,
    wdt_unlocked_until: u64,
    /// How often the watchdog has reset the program.
    pub wdt_resets: u32,
    pub fault: Option<String>,
    pcint_last: [u8; 3],
}

const NO_DRIVE: PinDrive = PinDrive::Input { pullup: false };

impl Default for Atmega328p {
    fn default() -> Self {
        Self::new()
    }
}

impl Atmega328p {
    pub fn new() -> Self {
        let mut m = Self {
            flash: vec![0xFFFF; FLASH_BYTES / 2],
            ops: Vec::new(),
            data: vec![0; DATA_BYTES],
            eeprom: vec![0xFF; EEPROM_BYTES],
            pc: 0,
            cycles: 0,
            irq_hold: false,
            sleeping: false,
            timers: std::array::from_fn(|_| Timer {
                acc: 0,
                down: false,
            }),
            timer1_temp: 0,
            ext_level: [false; PINS],
            analog: [0.0; 8],
            vcc: 5.0,
            aref: 5.0,
            adc_done_at: None,
            usart_tx_free_at: 0,
            usart_rx: VecDeque::new(),
            usart_rx_next: 0,
            tx_out: Vec::new(),
            edges: Vec::new(),
            last_out: [NO_DRIVE; PINS],
            drive_changed: false,
            stop_from: u64::MAX,
            i2c: Vec::new(),
            twi_phase: TwiPhase::Idle,
            twi_dev: None,
            twi_started: false,
            spi_out: Vec::new(),
            spi: Vec::new(),
            wdt_from: 0,
            wdt_unlocked_until: 0,
            wdt_resets: 0,
            fault: None,
            pcint_last: [0; 3],
        };
        m.decode_all();
        m.reset();
        m
    }

    /// Load a program image (byte address 0 = word 0) and reset.
    pub fn load(&mut self, image: &[u8]) -> Result<(), String> {
        if image.len() > FLASH_BYTES {
            return Err(format!(
                "program is {} bytes; the ATmega328P has {FLASH_BYTES}",
                image.len()
            ));
        }
        self.flash.fill(0xFFFF);
        for (i, pair) in image.chunks(2).enumerate() {
            let lo = pair[0] as u16;
            let hi = *pair.get(1).unwrap_or(&0xFF) as u16;
            self.flash[i] = lo | hi << 8;
        }
        self.decode_all();
        self.reset();
        Ok(())
    }

    fn decode_all(&mut self) {
        let n = self.flash.len();
        self.ops = (0..n)
            .map(|i| decode(self.flash[i], self.flash[(i + 1) % n]))
            .collect();
    }

    /// Power-on reset (flash and EEPROM are kept).
    pub fn reset(&mut self) {
        self.data.fill(0);
        self.data[MCUSR] = 1; // PORF
        self.cycles = 0;
        self.usart_tx_free_at = 0;
        self.usart_rx_next = 0;
        self.usart_rx.clear();
        self.tx_out.clear();
        self.edges.clear();
        self.wdt_from = 0;
        self.wdt_unlocked_until = 0;
        self.wdt_resets = 0;
        self.fault = None;
        self.restart();
    }

    /// Reset by the watchdog: registers return to their defaults, SRAM and
    /// time carry on. As on the real chip the watchdog stays on, at its
    /// shortest timeout, until the program turns it off.
    fn watchdog_reset(&mut self) {
        let flags = self.data[MCUSR] | 0x08; // WDRF
        self.data[..0x100].fill(0);
        self.data[MCUSR] = flags;
        self.data[WDTCSR] = 0x08; // WDE
        self.wdt_from = self.cycles;
        self.wdt_unlocked_until = 0;
        self.wdt_resets = self.wdt_resets.saturating_add(1);
        self.restart();
    }

    /// What every kind of reset does.
    fn restart(&mut self) {
        self.pc = 0;
        self.irq_hold = false;
        self.sleeping = false;
        for t in &mut self.timers {
            t.acc = 0;
            t.down = false;
        }
        self.set_sp(RAMEND);
        self.data[UCSR0A] = 0x20; // UDRE0
        self.adc_done_at = None;
        self.last_out = [NO_DRIVE; PINS];
        self.drive_changed = true;
        self.twi_phase = TwiPhase::Idle;
        self.twi_dev = None;
        self.twi_started = false;
        self.refresh_pins();
    }

    // ---------------------------------------------------------------- pins

    /// Set the level the circuit drives onto a pin (seen when it is an input).
    pub fn set_input(&mut self, pin: usize, high: bool) {
        if pin >= PINS || self.ext_level[pin] == high {
            return;
        }
        let was = self.ext_level[pin];
        self.ext_level[pin] = high;
        self.refresh_pins();
        // INT0 = D2, INT1 = D3
        if pin == 2 || pin == 3 {
            let n = pin - 2;
            let mode = (self.data[EICRA] >> (2 * n)) & 3;
            let fire = match mode {
                1 => was != high,
                2 => was && !high,
                3 => !was && high,
                _ => false,
            };
            if fire {
                self.data[EIFR] |= 1 << n;
            }
        }
    }

    pub fn pin_drive(&self, pin: usize) -> PinDrive {
        if pin >= PINS {
            return PinDrive::Input { pullup: false };
        }
        if let Some(pwm) = self.pwm(pin) {
            return pwm;
        }
        let (port, bit) = pin_port(pin);
        let ddr = self.data[port + 1] >> bit & 1 != 0;
        let out = self.data[port + 2] >> bit & 1 != 0;
        if ddr {
            PinDrive::Output(out)
        } else {
            PinDrive::Input { pullup: out }
        }
    }

    /// PWM output on the six timer pins when a compare output mode is set.
    fn pwm(&self, pin: usize) -> Option<PinDrive> {
        let (timer, channel) = match pin {
            6 => (0, 0),
            5 => (0, 1),
            9 => (1, 0),
            10 => (1, 1),
            11 => (2, 0),
            3 => (2, 1),
            _ => return None,
        };
        let (port, bit) = pin_port(pin);
        if self.data[port + 1] >> bit & 1 == 0 {
            return None;
        }
        let tccra = self.data[[TCCR0A, TCCR1A, TCCR2A][timer]];
        let com = (tccra >> (6 - 2 * channel)) & 3;
        if com < 2 {
            return None;
        }
        let (wgm, top, phase) = self.timer_mode(timer);
        if !matches!(wgm, Wgm::Fast | Wgm::Phase) || top == 0 {
            return None;
        }
        let ocr = match (timer, channel) {
            (0, 0) => self.data[OCR0A] as u32,
            (0, _) => self.data[OCR0B] as u32,
            (1, 0) => self.word(OCR1AL) as u32,
            (1, _) => self.word(OCR1BL) as u32,
            (_, 0) => self.data[OCR2A] as u32,
            _ => self.data[OCR2B] as u32,
        };
        let mut duty = if phase {
            ocr.min(top) as f32 / top as f32
        } else {
            (ocr.min(top) + 1) as f32 / (top + 1) as f32
        };
        if com == 3 {
            duty = 1.0 - duty;
        }
        let presc = self.prescaler(timer).max(1) as f32;
        let period = if phase { 2 * top } else { top + 1 } as f32;
        Some(PinDrive::Pwm {
            duty,
            hz: CLOCK_HZ as f32 / presc / period,
        })
    }

    /// Recompute PINx from DDR/PORT and external levels; record edges.
    fn refresh_pins(&mut self) {
        for port in [PINB, PINC, PIND] {
            let ddr = self.data[port + 1];
            let out = self.data[port + 2];
            let mut v = 0u8;
            for bit in 0..8 {
                let level = if ddr >> bit & 1 != 0 {
                    out >> bit & 1 != 0
                } else if let Some(pin) = port_pin(port, bit) {
                    self.ext_level[pin]
                } else {
                    out >> bit & 1 != 0
                };
                v |= (level as u8) << bit;
            }
            let old = self.data[port];
            self.data[port] = v;
            self.pin_changes(port, old, v);
        }
        for pin in 0..PINS {
            let d = self.pin_drive(pin);
            if d != self.last_out[pin] {
                let level = matches!(d, PinDrive::Output(true));
                let was = matches!(self.last_out[pin], PinDrive::Output(true));
                if level != was && self.edges.len() < 65536 {
                    self.edges.push((self.cycles, pin as u8, level));
                }
                self.last_out[pin] = d;
                self.drive_changed = true;
            }
        }
        for slot in &mut self.spi {
            let on = self.last_out[slot.cs] == PinDrive::Output(false);
            if on != slot.selected {
                slot.selected = on;
                slot.dev.select(on);
            }
        }
    }

    fn pin_changes(&mut self, port: usize, old: u8, new: u8) {
        let n = match port {
            PINB => 0,
            PINC => 1,
            _ => 2,
        };
        let changed = (old ^ new) & self.data[PCMSK0 + n];
        if changed != 0 && self.pcint_last[n] != new {
            self.data[PCIFR] |= 1 << n;
        }
        self.pcint_last[n] = new;
    }

    /// Drain USART0 output.
    pub fn take_serial(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.tx_out)
    }

    /// Queue bytes for USART0 reception.
    pub fn send_serial(&mut self, bytes: &[u8]) {
        let room = 4096usize.saturating_sub(self.usart_rx.len());
        self.usart_rx.extend(bytes.iter().take(room));
    }

    /// Drain recorded output edges `(cycle, pin, level)`.
    pub fn take_edges(&mut self) -> Vec<(u64, u8, bool)> {
        std::mem::take(&mut self.edges)
    }

    /// Has any pin's drive (level, direction, pull-up, PWM) changed since
    /// the last call? The circuit has to be solved again if so.
    pub fn take_drive_changed(&mut self) -> bool {
        std::mem::take(&mut self.drive_changed)
    }

    pub fn i2c(&self) -> &[Box<dyn I2cDevice>] {
        &self.i2c
    }

    /// Replace the I2C bus; a transfer in progress continues with the
    /// device now at its address.
    pub fn set_i2c(&mut self, devs: Vec<Box<dyn I2cDevice>>) -> Vec<Box<dyn I2cDevice>> {
        let addr = self.twi_dev.map(|d| self.i2c[d].address());
        let old = std::mem::replace(&mut self.i2c, devs);
        self.twi_dev = addr.and_then(|a| self.i2c.iter().position(|d| d.address() == a));
        old
    }

    /// Connect an SPI device whose chip select is Arduino pin `cs`.
    pub fn attach_spi(&mut self, cs: usize, dev: Box<dyn SpiDevice>) {
        if cs < PINS {
            self.spi.push(SpiSlot {
                cs,
                selected: false,
                dev,
            });
            self.refresh_pins();
        }
    }

    /// Data space (registers, I/O and SRAM) without read side effects.
    pub fn peek(&self, addr: usize, len: usize) -> Option<&[u8]> {
        self.data.get(addr..addr.checked_add(len)?)
    }

    pub fn eeprom(&self) -> &[u8] {
        &self.eeprom
    }

    // ------------------------------------------------------------ registers

    #[inline]
    fn r(&self, n: u8) -> u8 {
        self.data[n as usize]
    }

    #[inline]
    fn set_r(&mut self, n: u8, v: u8) {
        self.data[n as usize] = v;
    }

    #[inline]
    fn rw(&self, n: u8) -> u16 {
        self.data[n as usize] as u16 | (self.data[n as usize + 1] as u16) << 8
    }

    #[inline]
    fn set_rw(&mut self, n: u8, v: u16) {
        self.data[n as usize] = v as u8;
        self.data[n as usize + 1] = (v >> 8) as u8;
    }

    fn word(&self, lo: usize) -> u16 {
        self.data[lo] as u16 | (self.data[lo + 1] as u16) << 8
    }

    fn sp(&self) -> u16 {
        self.word(SPL)
    }

    fn set_sp(&mut self, v: u16) {
        self.data[SPL] = v as u8;
        self.data[SPH] = (v >> 8) as u8;
    }

    #[inline]
    fn flag(&self, b: u8) -> bool {
        self.data[SREG] >> b & 1 != 0
    }

    #[inline]
    fn set_flag(&mut self, b: u8, on: bool) {
        if on {
            self.data[SREG] |= 1 << b;
        } else {
            self.data[SREG] &= !(1 << b);
        }
    }

    fn push(&mut self, v: u8) {
        let sp = self.sp();
        self.write(sp, v);
        self.set_sp(sp.wrapping_sub(1));
    }

    fn pop(&mut self) -> u8 {
        let sp = self.sp().wrapping_add(1);
        self.set_sp(sp);
        self.read(sp)
    }

    fn push_pc(&mut self, pc: u32) {
        self.push(pc as u8);
        self.push((pc >> 8) as u8);
    }

    fn pop_pc(&mut self) -> u32 {
        let hi = self.pop() as u32;
        let lo = self.pop() as u32;
        hi << 8 | lo
    }

    // --------------------------------------------------------- data memory

    /// Read data space, with I/O side effects.
    pub fn read(&mut self, addr: u16) -> u8 {
        let a = addr as usize;
        if a >= DATA_BYTES {
            return 0;
        }
        match a {
            UDR0 => {
                let v = self.data[UDR0];
                self.data[UCSR0A] &= !0x80; // RXC0
                v
            }
            TCNT1L => {
                self.timer1_temp = self.data[TCNT1H];
                self.data[TCNT1L]
            }
            ICR1L | OCR1AL | OCR1BL => {
                self.timer1_temp = self.data[a + 1];
                self.data[a]
            }
            TCNT1H | ICR1H | OCR1AH | OCR1BH => self.timer1_temp,
            SPSR => {
                // reading SPSR then SPDR clears SPIF
                self.data[SPSR]
            }
            SPDR => {
                self.data[SPSR] &= !0x80;
                self.data[SPDR]
            }
            _ => self.data[a],
        }
    }

    /// Write data space, with I/O side effects.
    pub fn write(&mut self, addr: u16, v: u8) {
        let a = addr as usize;
        if a >= DATA_BYTES {
            return;
        }
        if !(0x20..0x100).contains(&a) {
            self.data[a] = v;
            return;
        }
        match a {
            PINB | PINC | PIND => {
                // writing 1 toggles PORTx
                self.data[a + 2] ^= v;
                self.refresh_pins();
            }
            _ if (0x24..=0x2B).contains(&a) => {
                self.data[a] = v;
                self.refresh_pins();
            }
            TIFR0 | TIFR1 | TIFR2 | PCIFR | EIFR => self.data[a] &= !v,
            OCR0A | OCR0B | OCR2A | OCR2B => {
                self.data[a] = v;
                self.refresh_pins();
            }
            TCCR0A | TCCR0B | TCCR1A | TCCR1B | TCCR2A | TCCR2B => {
                self.data[a] = v;
                self.refresh_pins();
            }
            TCNT1H | ICR1H | OCR1AH | OCR1BH => self.timer1_temp = v,
            TCNT1L | ICR1L | OCR1AL | OCR1BL => {
                self.data[a] = v;
                self.data[a + 1] = self.timer1_temp;
                self.refresh_pins();
            }
            EECR => self.eeprom_control(v),
            ADCSRA => {
                // ADIF (bit 4) is cleared by writing 1
                let adif = if v & 0x10 != 0 {
                    0
                } else {
                    self.data[ADCSRA] & 0x10
                };
                self.data[ADCSRA] = (v & !0x10) | adif;
                if v & 0x80 == 0 {
                    // switched off: a running conversion is dropped
                    self.adc_done_at = None;
                    self.data[ADCSRA] &= !0x40;
                } else if v & 0x40 != 0 && self.adc_done_at.is_none() {
                    let presc = 1u64 << (v & 7).max(1);
                    self.adc_done_at = Some(self.cycles + 13 * presc);
                }
            }
            UDR0 => {
                if self.data[UCSR0B] & 0x08 != 0 {
                    self.tx_out.push(v);
                    if self.tx_out.len() > 1 << 20 {
                        self.tx_out.drain(..1 << 19);
                    }
                }
                self.data[UCSR0A] &= !0x20; // UDRE0 busy
                self.usart_tx_free_at = self.cycles + self.usart_byte_cycles();
            }
            UCSR0A => {
                // TXC0 (bit 6) cleared by writing 1; U2X0/MPCM0 writable
                let mut cur = self.data[UCSR0A];
                if v & 0x40 != 0 {
                    cur &= !0x40;
                }
                self.data[UCSR0A] = (cur & !0x03) | (v & 0x03);
            }
            SPDR => {
                // MISO idles high when no device is selected
                self.data[SPDR] = 0xFF;
                if self.data[SPCR] & 0x40 != 0 {
                    let mode = self.data[SPCR] >> 2 & 3;
                    for slot in self.spi.iter_mut().filter(|s| s.selected) {
                        self.data[SPDR] &= slot.dev.transfer(v, mode);
                    }
                    if self.spi_out.len() < 1 << 16 {
                        self.spi_out.push(v);
                    }
                    self.data[SPSR] |= 0x80;
                }
            }
            WDTCSR => self.watchdog_control(v),
            TWCR => self.twi_control(v),
            TWDR => self.data[TWDR] = v,
            _ => self.data[a] = v,
        }
    }

    /// WDE can only be cleared, and the timeout only changed, within four
    /// cycles of writing WDCE and WDE together.
    fn watchdog_control(&mut self, v: u8) {
        const WDIF: u8 = 0x80;
        const WDE: u8 = 0x08;
        const WDCE: u8 = 0x10;
        const TIMEOUT: u8 = 0x27;
        let cur = self.data[WDTCSR];
        if cur & (WDE | 0x40) == 0 {
            self.wdt_from = self.cycles; // it was off
        }
        let mut next = cur & WDIF & !v | v & 0x40;
        if v & WDCE == 0 && self.cycles <= self.wdt_unlocked_until {
            next |= v & (WDE | TIMEOUT);
            self.wdt_unlocked_until = 0;
        } else {
            next |= (cur | v) & WDE | cur & TIMEOUT;
            if v & (WDCE | WDE) == WDCE | WDE {
                self.wdt_unlocked_until = self.cycles + 4;
            }
        }
        if self.data[MCUSR] & 0x08 != 0 {
            next |= WDE; // WDRF holds the watchdog on until it is cleared
        }
        self.data[WDTCSR] = next;
    }

    /// 2048 periods of the 128 kHz watchdog oscillator (16 ms), times 2^WDP.
    fn watchdog_tick(&mut self) {
        let c = self.data[WDTCSR];
        if c & 0x48 == 0 {
            return;
        }
        let wdp = (c & 7 | c >> 2 & 8).min(9);
        if self.cycles - self.wdt_from < (2048 * CLOCK_HZ / 128_000) << wdp {
            return;
        }
        self.wdt_from = self.cycles;
        if c & 0x40 != 0 {
            self.data[WDTCSR] |= 0x80; // interrupt first
        } else {
            self.watchdog_reset();
        }
    }

    fn usart_byte_cycles(&self) -> u64 {
        let ubrr = (self.word(UBRR0L) & 0x0FFF) as u64 + 1;
        let div = if self.data[UCSR0A] & 0x02 != 0 { 8 } else { 16 };
        10 * div * ubrr
    }

    fn eeprom_control(&mut self, v: u8) {
        let addr = (self.word(EEARL) as usize) % EEPROM_BYTES;
        if v & 0x01 != 0 {
            self.data[EEDR] = self.eeprom[addr];
            self.cycles += 4;
        }
        if v & 0x02 != 0 && self.data[EECR] & 0x04 != 0 {
            self.eeprom[addr] = self.data[EEDR];
        }
        self.data[EECR] = v & 0x3C & !0x02;
    }

    fn twi_control(&mut self, v: u8) {
        // TWINT is cleared by writing 1; everything else is stored.
        let cur = self.data[TWCR];
        let mut next = (v & !0x80) | (cur & 0x80);
        if v & 0x80 != 0 {
            next &= !0x80;
        }
        self.data[TWCR] = next;
        if v & 0x80 == 0 || v & 0x04 == 0 {
            return;
        }
        let status;
        if v & 0x20 != 0 {
            status = if self.twi_started { 0x10 } else { 0x08 };
            self.twi_started = true;
            self.twi_phase = TwiPhase::Address;
        } else if v & 0x10 != 0 {
            if let Some(d) = self.twi_dev.take() {
                self.i2c[d].stop();
            }
            self.twi_started = false;
            self.twi_phase = TwiPhase::Idle;
            self.data[TWCR] &= !0x10;
            return;
        } else {
            let byte = self.data[TWDR];
            status = match self.twi_phase {
                TwiPhase::Address => {
                    let addr = byte >> 1;
                    let read = byte & 1 != 0;
                    if let Some(d) = self.twi_dev.take() {
                        self.i2c[d].stop();
                    }
                    self.twi_dev = self.i2c.iter().position(|d| d.address() == addr);
                    match self.twi_dev {
                        Some(d) => {
                            self.i2c[d].start(read);
                            self.twi_phase = if read {
                                TwiPhase::Read
                            } else {
                                TwiPhase::Write
                            };
                            if read { 0x40 } else { 0x18 }
                        }
                        None => {
                            self.twi_phase = TwiPhase::Idle;
                            if read { 0x48 } else { 0x20 }
                        }
                    }
                }
                TwiPhase::Write => match self.twi_dev {
                    Some(d) if self.i2c[d].write(byte) => 0x28,
                    _ => 0x30,
                },
                TwiPhase::Read => {
                    let ack = v & 0x40 != 0;
                    self.data[TWDR] = self.twi_dev.map(|d| self.i2c[d].read()).unwrap_or(0xFF);
                    if ack { 0x50 } else { 0x58 }
                }
                TwiPhase::Idle => 0xF8,
            };
        }
        self.data[TWSR] = (self.data[TWSR] & 0x03) | status;
        self.data[TWCR] |= 0x80;
    }

    // ---------------------------------------------------------------- timers

    fn prescaler(&self, t: usize) -> u32 {
        let cs = self.data[[TCCR0B, TCCR1B, TCCR2B][t]] & 7;
        if t == 2 {
            [0, 1, 8, 32, 64, 128, 256, 1024][cs as usize]
        } else {
            [0, 1, 8, 64, 256, 1024, 0, 0][cs as usize]
        }
    }

    /// (waveform kind, TOP, phase-correct)
    fn timer_mode(&self, t: usize) -> (Wgm, u32, bool) {
        if t == 1 {
            let wgm = (self.data[TCCR1A] & 3) | ((self.data[TCCR1B] >> 1) & 0x0C);
            let icr = self.word(ICR1L) as u32;
            let ocra = self.word(OCR1AL) as u32;
            return match wgm {
                0 => (Wgm::Normal, 0xFFFF, false),
                1 => (Wgm::Phase, 0xFF, true),
                2 => (Wgm::Phase, 0x1FF, true),
                3 => (Wgm::Phase, 0x3FF, true),
                4 => (Wgm::Ctc, ocra, false),
                5 => (Wgm::Fast, 0xFF, false),
                6 => (Wgm::Fast, 0x1FF, false),
                7 => (Wgm::Fast, 0x3FF, false),
                8 | 10 => (Wgm::Phase, icr, true),
                9 | 11 => (Wgm::Phase, ocra, true),
                12 => (Wgm::Ctc, icr, false),
                14 => (Wgm::Fast, icr, false),
                15 => (Wgm::Fast, ocra, false),
                _ => (Wgm::Normal, 0xFFFF, false),
            };
        }
        let (a, b, ocra) = if t == 0 {
            (TCCR0A, TCCR0B, self.data[OCR0A] as u32)
        } else {
            (TCCR2A, TCCR2B, self.data[OCR2A] as u32)
        };
        let wgm = (self.data[a] & 3) | ((self.data[b] >> 1) & 4);
        match wgm {
            1 => (Wgm::Phase, 0xFF, true),
            2 => (Wgm::Ctc, ocra, false),
            3 => (Wgm::Fast, 0xFF, false),
            5 => (Wgm::Phase, ocra, true),
            7 => (Wgm::Fast, ocra, false),
            _ => (Wgm::Normal, 0xFF, false),
        }
    }

    fn tick_timers(&mut self, cycles: u32) {
        for t in 0..3 {
            let presc = self.prescaler(t);
            if presc == 0 {
                continue;
            }
            let acc = self.timers[t].acc + cycles;
            let ticks = acc / presc;
            self.timers[t].acc = acc % presc;
            for _ in 0..ticks {
                self.timer_tick(t);
            }
        }
    }

    fn timer_tick(&mut self, t: usize) {
        let (wgm, top, phase) = self.timer_mode(t);
        let (cnt, tifr, ocra, ocrb) = match t {
            0 => (
                self.data[TCNT0] as u32,
                TIFR0,
                self.data[OCR0A] as u32,
                self.data[OCR0B] as u32,
            ),
            1 => (
                self.word(TCNT1L) as u32,
                TIFR1,
                self.word(OCR1AL) as u32,
                self.word(OCR1BL) as u32,
            ),
            _ => (
                self.data[TCNT2] as u32,
                TIFR2,
                self.data[OCR2A] as u32,
                self.data[OCR2B] as u32,
            ),
        };
        let max = if t == 1 { 0xFFFF } else { 0xFF };
        let mut next;
        if phase {
            let down = self.timers[t].down;
            if down {
                next = cnt.saturating_sub(1);
                if next == 0 {
                    self.timers[t].down = false;
                    self.data[tifr] |= 0x01; // TOV at BOTTOM
                }
            } else {
                next = cnt + 1;
                if next >= top {
                    next = top;
                    self.timers[t].down = true;
                }
            }
        } else {
            let wrap_at = match wgm {
                Wgm::Normal => max,
                _ => top,
            };
            if cnt >= wrap_at {
                next = 0;
                if wgm != Wgm::Ctc {
                    self.data[tifr] |= 0x01;
                }
            } else {
                next = cnt + 1;
            }
        }
        if next == ocra {
            self.data[tifr] |= 0x02;
        }
        if next == ocrb {
            self.data[tifr] |= 0x04;
        }
        // Timer1 mode 12 (CTC on ICR1) sets ICF1 at TOP
        if t == 1 && next == 0 && wgm == Wgm::Ctc && (self.data[TCCR1B] >> 3) & 3 == 3 {
            self.data[tifr] |= 0x20;
        }
        match t {
            0 => self.data[TCNT0] = next as u8,
            1 => {
                self.data[TCNT1L] = next as u8;
                self.data[TCNT1H] = (next >> 8) as u8;
            }
            _ => self.data[TCNT2] = next as u8,
        }
    }

    fn tick_peripherals(&mut self, cycles: u32) {
        self.tick_timers(cycles);
        self.watchdog_tick();
        if let Some(at) = self.adc_done_at
            && self.cycles >= at
        {
            self.adc_done_at = None;
            let ch = (self.data[ADMUX] & 0x0F) as usize;
            let refv = match self.data[ADMUX] >> 6 {
                3 => 1.1,
                1 => self.vcc,
                _ => self.aref,
            };
            let v = match ch {
                0..=7 => self.analog[ch],
                8 => 0.314, // temperature sensor, about 25 °C
                14 => 1.1,
                _ => 0.0,
            };
            let raw = ((v / refv).clamp(0.0, 1.0) * 1023.0).round() as u16;
            let val = if self.data[ADMUX] & 0x20 != 0 {
                raw << 6
            } else {
                raw
            };
            self.data[ADCL] = val as u8;
            self.data[ADCH] = (val >> 8) as u8;
            self.data[ADCSRA] |= 0x10;
            let presc = 1u64 << (self.data[ADCSRA] & 7).max(1);
            if self.data[ADCSRA] & 0xA0 == 0xA0 && self.data[ADCSRB] & 7 == 0 {
                // free running: the next conversion starts right away
                self.adc_done_at = Some(at + 13 * presc);
            } else {
                self.data[ADCSRA] &= !0x40;
            }
        }
        if self.data[UCSR0A] & 0x20 == 0 && self.cycles >= self.usart_tx_free_at {
            self.data[UCSR0A] |= 0x60; // UDRE0 + TXC0
        }
        if self.data[UCSR0B] & 0x10 != 0
            && self.data[UCSR0A] & 0x80 == 0
            && self.cycles >= self.usart_rx_next
            && let Some(b) = self.usart_rx.pop_front()
        {
            self.data[UDR0] = b;
            self.data[UCSR0A] |= 0x80;
            self.usart_rx_next = self.cycles + self.usart_byte_cycles();
        }
    }

    /// The highest-priority (lowest-numbered) pending, enabled interrupt.
    fn pending_interrupt(&self) -> Option<u8> {
        let d = &self.data;
        let checks: [(u8, bool); 19] = [
            (vec::INT0, d[EIFR] & d[EIMSK] & 1 != 0),
            (vec::INT0 + 1, d[EIFR] & d[EIMSK] & 2 != 0),
            (vec::PCINT0, d[PCIFR] & d[PCICR] & 1 != 0),
            (vec::PCINT0 + 1, d[PCIFR] & d[PCICR] & 2 != 0),
            (vec::PCINT0 + 2, d[PCIFR] & d[PCICR] & 4 != 0),
            (vec::WDT, d[WDTCSR] & 0xC0 == 0xC0),
            (vec::TIMER2_COMPA, d[TIFR2] & d[TIMSK2] & 2 != 0),
            (vec::TIMER2_COMPB, d[TIFR2] & d[TIMSK2] & 4 != 0),
            (vec::TIMER2_OVF, d[TIFR2] & d[TIMSK2] & 1 != 0),
            (vec::TIMER1_COMPA, d[TIFR1] & d[TIMSK1] & 2 != 0),
            (vec::TIMER1_COMPB, d[TIFR1] & d[TIMSK1] & 4 != 0),
            (vec::TIMER1_OVF, d[TIFR1] & d[TIMSK1] & 1 != 0),
            (vec::TIMER0_COMPA, d[TIFR0] & d[TIMSK0] & 2 != 0),
            (vec::TIMER0_COMPB, d[TIFR0] & d[TIMSK0] & 4 != 0),
            (vec::TIMER0_OVF, d[TIFR0] & d[TIMSK0] & 1 != 0),
            (vec::SPI_STC, d[SPSR] & 0x80 != 0 && d[SPCR] & 0x80 != 0),
            (
                vec::USART_RX,
                d[UCSR0A] & 0x80 != 0 && d[UCSR0B] & 0x80 != 0,
            ),
            (
                vec::USART_UDRE,
                d[UCSR0A] & 0x20 != 0 && d[UCSR0B] & 0x20 != 0,
            ),
            (
                vec::USART_TX,
                d[UCSR0A] & 0x40 != 0 && d[UCSR0B] & 0x40 != 0,
            ),
        ];
        if let Some((v, _)) = checks.iter().find(|(_, on)| *on) {
            return Some(*v);
        }
        if d[ADCSRA] & 0x18 == 0x18 {
            return Some(vec::ADC);
        }
        if d[TWCR] & 0x81 == 0x81 {
            return Some(vec::TWI);
        }
        None
    }

    /// Clear the flag that hardware clears when the vector is taken.
    fn ack_interrupt(&mut self, v: u8) {
        let d = &mut self.data;
        match v {
            1 | 2 => d[EIFR] &= !(1 << (v - 1)),
            3..=5 => d[PCIFR] &= !(1 << (v - 3)),
            vec::WDT => {
                d[WDTCSR] &= !0x80;
                if d[WDTCSR] & 0x08 != 0 {
                    d[WDTCSR] &= !0x40; // the next timeout resets
                }
            }
            vec::TIMER2_COMPA => d[TIFR2] &= !2,
            vec::TIMER2_COMPB => d[TIFR2] &= !4,
            vec::TIMER2_OVF => d[TIFR2] &= !1,
            vec::TIMER1_COMPA => d[TIFR1] &= !2,
            vec::TIMER1_COMPB => d[TIFR1] &= !4,
            vec::TIMER1_OVF => d[TIFR1] &= !1,
            vec::TIMER0_COMPA => d[TIFR0] &= !2,
            vec::TIMER0_COMPB => d[TIFR0] &= !4,
            vec::TIMER0_OVF => d[TIFR0] &= !1,
            vec::USART_TX => d[UCSR0A] &= !0x40,
            vec::ADC => d[ADCSRA] &= !0x10,
            vec::SPI_STC => d[SPSR] &= !0x80,
            _ => {}
        }
    }

    // -------------------------------------------------------------- execute

    /// Run until at least `cycles` more clock cycles have elapsed.
    pub fn run(&mut self, cycles: u64) {
        let end = self.cycles + cycles;
        while self.cycles < end && self.fault.is_none() {
            self.step();
        }
    }

    /// Run up to clock cycle `end`, but stop early (`false`) before the
    /// firmware samples a pin while a drive change is still unsolved, so
    /// that the caller can solve the circuit and feed the inputs first.
    pub fn run_until(&mut self, end: u64) -> bool {
        while self.cycles < end && self.fault.is_none() {
            if self.drive_changed
                && (self.cycles >= self.stop_from
                    || self.adc_done_at.is_some()
                    || self.samples_pins())
            {
                return false;
            }
            self.step();
        }
        true
    }

    /// Does the next instruction read PINB, PINC or PIND?
    fn samples_pins(&self) -> bool {
        let addr = match self.ops[self.pc as usize % self.ops.len()] {
            Op::In(_, a) | Op::Sbic(a, _) | Op::Sbis(a, _) => a as usize + 0x20,
            Op::Lds(_, a) => a as usize,
            Op::Ldd(_, y, q) => self.rw(if y { 28 } else { 30 }) as usize + q as usize,
            Op::Ld(_, p, PtrMode::PreDec) => self.rw(p).wrapping_sub(1) as usize,
            Op::Ld(_, p, _) => self.rw(p) as usize,
            _ => return false,
        };
        matches!(addr, PINB | PINC | PIND)
    }

    /// Execute one instruction (or take one interrupt).
    pub fn step(&mut self) {
        if self.flag(I)
            && !self.irq_hold
            && let Some(v) = self.pending_interrupt()
        {
            self.sleeping = false;
            self.ack_interrupt(v);
            self.set_flag(I, false);
            self.push_pc(self.pc);
            self.pc = 2 * v as u32;
            self.cycles += 4;
            self.tick_peripherals(4);
            return;
        }
        self.irq_hold = false;
        if self.sleeping {
            self.cycles += 4;
            self.tick_peripherals(4);
            return;
        }
        let pc = self.pc as usize % self.ops.len();
        let op = self.ops[pc];
        let used = self.exec(op);
        self.cycles += used as u64;
        self.tick_peripherals(used);
    }

    fn skip(&mut self) -> u32 {
        let next = self.ops[self.pc as usize % self.ops.len()];
        self.pc += next.words();
        1 + next.words()
    }

    fn ptr(&mut self, reg: u8, mode: PtrMode) -> u16 {
        let mut p = self.rw(reg);
        match mode {
            PtrMode::Plain => {}
            PtrMode::PostInc => self.set_rw(reg, p.wrapping_add(1)),
            PtrMode::PreDec => {
                p = p.wrapping_sub(1);
                self.set_rw(reg, p);
            }
        }
        p
    }

    fn add_flags(&mut self, a: u8, b: u8, r: u8) {
        let (a7, b7, r7) = (a >> 7 & 1, b >> 7 & 1, r >> 7 & 1);
        let (a3, b3, r3) = (a >> 3 & 1, b >> 3 & 1, r >> 3 & 1);
        self.set_flag(H, (a3 & b3 | b3 & !r3 | !r3 & a3) & 1 != 0);
        let v = (a7 & b7 & !r7 | !a7 & !b7 & r7) & 1 != 0;
        self.set_flag(V, v);
        self.set_flag(N, r7 != 0);
        self.set_flag(S, (r7 != 0) ^ v);
        self.set_flag(Z, r == 0);
        self.set_flag(C, (a7 & b7 | b7 & !r7 | !r7 & a7) & 1 != 0);
    }

    /// Flags for `a - b - carry = r`; `keep_z` for CPC/SBC/SBCI.
    fn sub_flags(&mut self, a: u8, b: u8, r: u8, keep_z: bool) {
        let (a7, b7, r7) = (a >> 7 & 1, b >> 7 & 1, r >> 7 & 1);
        let (a3, b3, r3) = (a >> 3 & 1, b >> 3 & 1, r >> 3 & 1);
        self.set_flag(H, (!a3 & b3 | b3 & r3 | r3 & !a3) & 1 != 0);
        let v = (a7 & !b7 & !r7 | !a7 & b7 & r7) & 1 != 0;
        self.set_flag(V, v);
        self.set_flag(N, r7 != 0);
        self.set_flag(S, (r7 != 0) ^ v);
        if keep_z {
            if r != 0 {
                self.set_flag(Z, false);
            }
        } else {
            self.set_flag(Z, r == 0);
        }
        self.set_flag(C, (!a7 & b7 | b7 & r7 | r7 & !a7) & 1 != 0);
    }

    fn logic_flags(&mut self, r: u8) {
        self.set_flag(V, false);
        self.set_flag(N, r & 0x80 != 0);
        self.set_flag(S, r & 0x80 != 0);
        self.set_flag(Z, r == 0);
    }

    fn shift_flags(&mut self, r: u8, c: bool) {
        let n = r & 0x80 != 0;
        self.set_flag(C, c);
        self.set_flag(N, n);
        self.set_flag(Z, r == 0);
        self.set_flag(V, n ^ c);
        self.set_flag(S, (n ^ c) ^ n);
    }

    fn mul_result(&mut self, r: u16, carry_bit: bool) {
        self.set_rw(0, r);
        self.set_flag(C, carry_bit);
        self.set_flag(Z, r == 0);
    }

    fn branch(&mut self, k: i8) -> u32 {
        self.pc = (self.pc as i32 + k as i32) as u32;
        2
    }

    /// Execute `op` at `self.pc`; returns cycles used.
    fn exec(&mut self, op: Op) -> u32 {
        let pc0 = self.pc;
        self.pc += op.words();
        match op {
            Op::Nop => 1,
            Op::Movw(d, r) => {
                let v = self.rw(r);
                self.set_rw(d, v);
                1
            }
            Op::Muls(d, r) => {
                let p = (self.r(d) as i8 as i16 * self.r(r) as i8 as i16) as u16;
                self.mul_result(p, p & 0x8000 != 0);
                2
            }
            Op::Mulsu(d, r) => {
                let p = (self.r(d) as i8 as i16 * self.r(r) as i16) as u16;
                self.mul_result(p, p & 0x8000 != 0);
                2
            }
            Op::Fmul(d, r) => {
                let p = self.r(d) as u16 * self.r(r) as u16;
                self.mul_result(p << 1, p & 0x8000 != 0);
                2
            }
            Op::Fmuls(d, r) => {
                let p = (self.r(d) as i8 as i16 * self.r(r) as i8 as i16) as u16;
                self.mul_result(p << 1, p & 0x8000 != 0);
                2
            }
            Op::Fmulsu(d, r) => {
                let p = (self.r(d) as i8 as i16 * self.r(r) as i16) as u16;
                self.mul_result(p << 1, p & 0x8000 != 0);
                2
            }
            Op::Mul(d, r) => {
                let p = self.r(d) as u16 * self.r(r) as u16;
                self.mul_result(p, p & 0x8000 != 0);
                2
            }
            Op::Add(d, r) | Op::Adc(d, r) => {
                let c = matches!(op, Op::Adc(..)) && self.flag(C);
                let (a, b) = (self.r(d), self.r(r));
                let res = a.wrapping_add(b).wrapping_add(c as u8);
                self.add_flags(a, b, res);
                self.set_r(d, res);
                1
            }
            Op::Sub(d, r) | Op::Sbc(d, r) | Op::Cp(d, r) | Op::Cpc(d, r) => {
                let carry = matches!(op, Op::Sbc(..) | Op::Cpc(..));
                let c = carry && self.flag(C);
                let (a, b) = (self.r(d), self.r(r));
                let res = a.wrapping_sub(b).wrapping_sub(c as u8);
                self.sub_flags(a, b, res, carry);
                if matches!(op, Op::Sub(..) | Op::Sbc(..)) {
                    self.set_r(d, res);
                }
                1
            }
            Op::Subi(d, k) | Op::Sbci(d, k) | Op::Cpi(d, k) => {
                let carry = matches!(op, Op::Sbci(..));
                let c = carry && self.flag(C);
                let a = self.r(d);
                let res = a.wrapping_sub(k).wrapping_sub(c as u8);
                self.sub_flags(a, k, res, carry);
                if !matches!(op, Op::Cpi(..)) {
                    self.set_r(d, res);
                }
                1
            }
            Op::Cpse(d, r) => {
                if self.r(d) == self.r(r) {
                    self.skip()
                } else {
                    1
                }
            }
            Op::And(d, r) | Op::Andi(d, r) => {
                let b = if matches!(op, Op::And(..)) {
                    self.r(r)
                } else {
                    r
                };
                let res = self.r(d) & b;
                self.logic_flags(res);
                self.set_r(d, res);
                1
            }
            Op::Or(d, r) | Op::Ori(d, r) => {
                let b = if matches!(op, Op::Or(..)) {
                    self.r(r)
                } else {
                    r
                };
                let res = self.r(d) | b;
                self.logic_flags(res);
                self.set_r(d, res);
                1
            }
            Op::Eor(d, r) => {
                let res = self.r(d) ^ self.r(r);
                self.logic_flags(res);
                self.set_r(d, res);
                1
            }
            Op::Mov(d, r) => {
                let v = self.r(r);
                self.set_r(d, v);
                1
            }
            Op::Ldi(d, k) => {
                self.set_r(d, k);
                1
            }
            Op::Ldd(d, y, q) => {
                let base = self.rw(if y { 28 } else { 30 });
                let v = self.read(base.wrapping_add(q as u16));
                self.set_r(d, v);
                2
            }
            Op::Std(r, y, q) => {
                let base = self.rw(if y { 28 } else { 30 });
                let v = self.r(r);
                self.write(base.wrapping_add(q as u16), v);
                2
            }
            Op::Lds(d, k) => {
                let v = self.read(k);
                self.set_r(d, v);
                2
            }
            Op::Sts(r, k) => {
                let v = self.r(r);
                self.write(k, v);
                2
            }
            Op::Ld(d, ptr, mode) => {
                let a = self.ptr(ptr, mode);
                let v = self.read(a);
                self.set_r(d, v);
                2
            }
            Op::St(r, ptr, mode) => {
                // the stored value is read before the pointer changes
                let v = self.r(r);
                let a = self.ptr(ptr, mode);
                self.write(a, v);
                2
            }
            Op::Lpm(d, inc) => {
                let z = self.rw(30);
                let w = self.flash[(z as usize >> 1) % self.flash.len()];
                let v = if z & 1 != 0 { (w >> 8) as u8 } else { w as u8 };
                self.set_r(d, v);
                if inc {
                    self.set_rw(30, z.wrapping_add(1));
                }
                3
            }
            Op::Push(r) => {
                let v = self.r(r);
                self.push(v);
                2
            }
            Op::Pop(d) => {
                let v = self.pop();
                self.set_r(d, v);
                2
            }
            Op::Com(d) => {
                let res = !self.r(d);
                self.logic_flags(res);
                self.set_flag(C, true);
                self.set_r(d, res);
                1
            }
            Op::Neg(d) => {
                let a = self.r(d);
                let res = 0u8.wrapping_sub(a);
                self.sub_flags(0, a, res, false);
                self.set_r(d, res);
                1
            }
            Op::Swap(d) => {
                let v = self.r(d);
                self.set_r(d, v.rotate_left(4));
                1
            }
            Op::Inc(d) => {
                let res = self.r(d).wrapping_add(1);
                let v = res == 0x80;
                self.set_flag(V, v);
                self.set_flag(N, res & 0x80 != 0);
                self.set_flag(S, (res & 0x80 != 0) ^ v);
                self.set_flag(Z, res == 0);
                self.set_r(d, res);
                1
            }
            Op::Dec(d) => {
                let res = self.r(d).wrapping_sub(1);
                let v = res == 0x7F;
                self.set_flag(V, v);
                self.set_flag(N, res & 0x80 != 0);
                self.set_flag(S, (res & 0x80 != 0) ^ v);
                self.set_flag(Z, res == 0);
                self.set_r(d, res);
                1
            }
            Op::Asr(d) => {
                let a = self.r(d);
                let res = (a >> 1) | (a & 0x80);
                self.shift_flags(res, a & 1 != 0);
                self.set_r(d, res);
                1
            }
            Op::Lsr(d) => {
                let a = self.r(d);
                let res = a >> 1;
                self.shift_flags(res, a & 1 != 0);
                self.set_r(d, res);
                1
            }
            Op::Ror(d) => {
                let a = self.r(d);
                let res = (a >> 1) | ((self.flag(C) as u8) << 7);
                self.shift_flags(res, a & 1 != 0);
                self.set_r(d, res);
                1
            }
            Op::Bset(s) => {
                self.set_flag(s, true);
                if s == I {
                    self.irq_hold = true;
                }
                1
            }
            Op::Bclr(s) => {
                self.set_flag(s, false);
                1
            }
            Op::Ret => {
                self.pc = self.pop_pc();
                4
            }
            Op::Reti => {
                self.pc = self.pop_pc();
                self.set_flag(I, true);
                self.irq_hold = true;
                4
            }
            Op::Sleep => {
                if self.data[0x53] & 1 != 0 {
                    self.sleeping = true;
                }
                1
            }
            Op::Wdr => {
                self.wdt_from = self.cycles;
                1
            }
            Op::Break | Op::Spm => 1,
            Op::Ijmp => {
                self.pc = self.rw(30) as u32;
                2
            }
            Op::Icall => {
                self.push_pc(self.pc);
                self.pc = self.rw(30) as u32;
                3
            }
            Op::Jmp(k) => {
                self.pc = k;
                3
            }
            Op::Call(k) => {
                self.push_pc(self.pc);
                self.pc = k;
                4
            }
            Op::Rjmp(k) => {
                self.pc = (self.pc as i32 + k as i32) as u32 & 0x3FFF;
                2
            }
            Op::Rcall(k) => {
                self.push_pc(self.pc);
                self.pc = (self.pc as i32 + k as i32) as u32 & 0x3FFF;
                3
            }
            Op::Adiw(d, k) => {
                let a = self.rw(d);
                let res = a.wrapping_add(k as u16);
                let (ah7, r15) = (a >> 15 & 1 != 0, res >> 15 & 1 != 0);
                let v = !ah7 && r15;
                self.set_flag(V, v);
                self.set_flag(N, r15);
                self.set_flag(S, r15 ^ v);
                self.set_flag(Z, res == 0);
                self.set_flag(C, !r15 && ah7);
                self.set_rw(d, res);
                2
            }
            Op::Sbiw(d, k) => {
                let a = self.rw(d);
                let res = a.wrapping_sub(k as u16);
                let (ah7, r15) = (a >> 15 & 1 != 0, res >> 15 & 1 != 0);
                let v = ah7 && !r15;
                self.set_flag(V, v);
                self.set_flag(N, r15);
                self.set_flag(S, r15 ^ v);
                self.set_flag(Z, res == 0);
                self.set_flag(C, r15 && !ah7);
                self.set_rw(d, res);
                2
            }
            Op::Cbi(a, b) | Op::Sbi(a, b) => {
                let addr = a as u16 + 0x20;
                let set = matches!(op, Op::Sbi(..));
                if matches!(addr as usize, PINB | PINC | PIND) {
                    // SBI on PINx toggles one bit only
                    if set {
                        self.write(addr, 1 << b);
                    }
                } else if matches!(addr as usize, TIFR0 | TIFR1 | TIFR2 | PCIFR | EIFR) {
                    if set {
                        self.write(addr, 1 << b);
                    }
                } else {
                    let v = self.data[addr as usize];
                    let v = if set { v | 1 << b } else { v & !(1 << b) };
                    self.write(addr, v);
                }
                2
            }
            Op::Sbic(a, b) | Op::Sbis(a, b) => {
                let v = self.read(a as u16 + 0x20);
                let set = v >> b & 1 != 0;
                if set == matches!(op, Op::Sbis(..)) {
                    self.skip()
                } else {
                    1
                }
            }
            Op::In(d, a) => {
                let v = self.read(a as u16 + 0x20);
                self.set_r(d, v);
                1
            }
            Op::Out(a, r) => {
                let v = self.r(r);
                self.write(a as u16 + 0x20, v);
                1
            }
            Op::Brbs(b, k) => {
                if self.flag(b) {
                    self.branch(k)
                } else {
                    1
                }
            }
            Op::Brbc(b, k) => {
                if !self.flag(b) {
                    self.branch(k)
                } else {
                    1
                }
            }
            Op::Bld(d, b) => {
                let t = self.flag(T);
                let v = self.r(d);
                self.set_r(d, if t { v | 1 << b } else { v & !(1 << b) });
                1
            }
            Op::Bst(d, b) => {
                let bit = self.r(d) >> b & 1 != 0;
                self.set_flag(T, bit);
                1
            }
            Op::Sbrc(r, b) | Op::Sbrs(r, b) => {
                let set = self.r(r) >> b & 1 != 0;
                if set == matches!(op, Op::Sbrs(..)) {
                    self.skip()
                } else {
                    1
                }
            }
            Op::Invalid(w) => {
                if w == 0xFFFF {
                    self.fault = Some(format!(
                        "execution reached erased flash at 0x{:04X} (no program loaded?)",
                        pc0 * 2
                    ));
                } else {
                    self.fault = Some(format!(
                        "unsupported instruction 0x{w:04X} at 0x{:04X}",
                        pc0 * 2
                    ));
                }
                1
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wgm {
    Normal,
    Ctc,
    Fast,
    Phase,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(words: &[u16]) -> Atmega328p {
        let mut m = Atmega328p::new();
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        m.load(&bytes).unwrap();
        m
    }

    #[test]
    fn arithmetic_flags() {
        // ldi r16,0x7F ; ldi r17,1 ; add r16,r17 ; rjmp .-2
        let mut m = program(&[0xE70F, 0xE011, 0x0F01, 0xCFFF]);
        m.step();
        m.step();
        m.step();
        assert_eq!(m.r(16), 0x80);
        assert!(m.flag(V) && m.flag(N) && !m.flag(C) && !m.flag(Z));
        // ldi r16,5 ; subi r16,5 -> Z
        let mut m = program(&[0xE005, 0x5005, 0xCFFF]);
        m.step();
        m.step();
        assert!(m.flag(Z) && !m.flag(C));
        // ldi r16,0 ; subi r16,1 -> C, N
        let mut m = program(&[0xE000, 0x5001, 0xCFFF]);
        m.step();
        m.step();
        assert_eq!(m.r(16), 0xFF);
        assert!(m.flag(C) && m.flag(N));
    }

    #[test]
    fn call_ret_and_stack() {
        // rcall .+2 ; rjmp .-2 (loop) ; ... ; ldi r20,42 ; ret
        let mut m = program(&[0xD001, 0xCFFF, 0xE24A, 0x9508]);
        m.step();
        assert_eq!(m.pc, 2);
        assert_eq!(m.sp(), RAMEND - 2);
        m.step();
        m.step();
        assert_eq!(m.r(20), 42);
        assert_eq!(m.pc, 1);
        assert_eq!(m.sp(), RAMEND);
    }

    #[test]
    fn gpio_output_and_toggle() {
        // sbi DDRB,5 ; sbi PORTB,5 ; sbi PINB,5 ; rjmp .-2
        let mut m = program(&[0x9A25, 0x9A2D, 0x9A1D, 0xCFFF]);
        m.step();
        m.step();
        assert_eq!(m.pin_drive(13), PinDrive::Output(true));
        m.step();
        assert_eq!(m.pin_drive(13), PinDrive::Output(false));
        let edges = m.take_edges();
        assert_eq!(edges.len(), 2);
        assert_eq!((edges[0].1, edges[0].2), (13, true));
    }

    #[test]
    fn input_pullup_and_external_level() {
        // sbi PORTD,2 (pull-up on D2) ; in r16,PIND ; rjmp .-2
        let mut m = program(&[0x9A5A, 0xB109, 0xCFFF]);
        m.step();
        assert_eq!(m.pin_drive(2), PinDrive::Input { pullup: true });
        m.set_input(2, true);
        m.step();
        assert_eq!(m.r(16) & 0x04, 0x04);
    }
}

#[cfg(test)]
mod firmware_tests {
    use super::*;

    /// `testdata/blink-serial.ino` compiled by arduino-cli for arduino:avr:uno.
    fn blink() -> Atmega328p {
        let image = load::parse_hex(include_str!("../../testdata/blink-serial.hex")).unwrap();
        let mut m = Atmega328p::new();
        m.load(&image).unwrap();
        m
    }

    #[test]
    fn runs_compiled_blink_and_usart_firmware() {
        let mut m = blink();
        m.analog[0] = 2.5;
        // 1.05 s of simulated time
        m.run(CLOCK_HZ * 105 / 100);
        assert_eq!(m.fault, None);
        let text = String::from_utf8_lossy(&m.take_serial()).to_string();
        assert!(text.starts_with("lowlvl-sim ready\r\n"), "{text:?}");
        assert!(text.contains("blink 1\r\n"), "{text:?}");
        assert!(
            text.contains("a0 512\r\n") || text.contains("a0 511\r\n"),
            "{text:?}"
        );
        // 100 ms on / 100 ms off: about five rising edges per second on D13
        let rises: Vec<u64> = m
            .take_edges()
            .into_iter()
            .filter(|e| e.1 == 13 && e.2)
            .map(|e| e.0)
            .collect();
        assert!((4..=6).contains(&rises.len()), "{rises:?}");
        let period_ms = (rises[2] - rises[1]) as f64 * 1000.0 / CLOCK_HZ as f64;
        assert!(
            (195.0..=215.0).contains(&period_ms),
            "period {period_ms} ms"
        );
        // analogWrite(9, 128) = Timer1 phase-correct 8-bit PWM at ~490 Hz
        match m.pin_drive(9) {
            PinDrive::Pwm { duty, hz } => {
                assert!((duty - 128.0 / 255.0).abs() < 0.01, "{duty}");
                assert!((hz - 490.2).abs() < 1.0, "{hz}");
            }
            d => panic!("D9 not PWM: {d:?}"),
        }
    }

    #[test]
    fn spi_and_i2c_firmware_reads_the_same_sensor() {
        // testdata/buses.c: chip id and raw temperature over both buses
        let elf = include_bytes!("../../testdata/buses.elf");
        let mut m = Atmega328p::new();
        m.load(&load::parse_elf(elf).unwrap()).unwrap();
        let dev = || crate::devices::bme280(0x77, 24.0, 45.0, 1013.25);
        let raw = &dev().regs[0xFA..0xFD];
        let raw = (raw[0] as u32) << 12 | (raw[1] as u32) << 4 | raw[2] as u32 >> 4;
        let id = dev().regs[0xD0];
        m.set_i2c(vec![Box::new(dev())]);
        m.attach_spi(10, Box::new(crate::devices::SpiRegisters::new(dev())));
        m.run(CLOCK_HZ / 20);
        assert_eq!(
            String::from_utf8_lossy(&m.take_serial()),
            // the last line: wrong SPI mode, then chip select left high
            format!("I2C {id:x} {raw:x}\nSPI {id:x} {raw:x}\nBAD ff ff\n")
        );
    }

    #[test]
    fn watchdog_resets_a_hung_program_and_keeps_sram() {
        // testdata/watchdog.c: feeds it for a while, then hangs once
        let elf = include_bytes!("../../testdata/watchdog.elf");
        let mut m = Atmega328p::new();
        m.load(&load::parse_elf(elf).unwrap()).unwrap();
        m.run(CLOCK_HZ / 10);
        assert_eq!(m.wdt_resets, 0, "a fed watchdog stays quiet");
        m.run(CLOCK_HZ / 2);
        assert_eq!(m.wdt_resets, 1);
        assert_eq!(
            String::from_utf8_lossy(&m.take_serial()),
            "power-on\nhang\nwatchdog 1\n"
        );
        assert!(m.fault.is_none());
    }

    #[test]
    fn usart_receive_reaches_the_sketch() {
        let mut m = blink();
        m.run(CLOCK_HZ / 10);
        m.send_serial(b"x");
        m.run(CLOCK_HZ / 2);
        let text = String::from_utf8_lossy(&m.take_serial()).to_string();
        assert!(text.contains("echo x\r\n"), "{text:?}");
    }

    #[test]
    fn emulation_speed_is_at_least_real_time() {
        let mut m = blink();
        let t = std::time::Instant::now();
        m.run(CLOCK_HZ);
        let secs = t.elapsed().as_secs_f64();
        // debug builds are ~10x slower; release must beat real time
        let limit = if cfg!(debug_assertions) { 20.0 } else { 1.0 };
        assert!(secs < limit, "1 s of firmware took {secs:.2} s");
    }
}
