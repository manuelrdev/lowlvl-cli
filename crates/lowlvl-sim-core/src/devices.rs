// SPDX-License-Identifier: Apache-2.0
//! Behavioural models of actuators, displays and I2C sensors.

use crate::avr::{I2cDevice, SpiDevice};
use std::any::Any;

// ------------------------------------------------------------------ servo

/// Hobby-servo angle for a pulse width: `min_us..max_us` → 0–180°.
pub fn servo_angle(pulse_us: f64, min_us: f64, max_us: f64) -> f32 {
    if max_us <= min_us {
        return 90.0;
    }
    (((pulse_us - min_us) / (max_us - min_us)).clamp(0.0, 1.0) * 180.0) as f32
}

/// Measures high-pulse widths from edges (seconds).
#[derive(Debug, Default, Clone)]
pub struct PulseMeter {
    rise: Option<f64>,
    pub width_us: Option<f64>,
    pub period_us: Option<f64>,
    last_rise: Option<f64>,
    pub last_edge: f64,
}

impl PulseMeter {
    pub fn edge(&mut self, t: f64, high: bool) {
        self.last_edge = t;
        if high {
            if let Some(prev) = self.last_rise {
                self.period_us = Some((t - prev) * 1e6);
            }
            self.rise = Some(t);
            self.last_rise = Some(t);
        } else if let Some(r) = self.rise.take() {
            self.width_us = Some((t - r) * 1e6);
        }
    }

    /// Frequency of the waveform, if it is still toggling.
    pub fn hz(&self, now: f64) -> Option<f32> {
        let p = self.period_us?;
        (p > 0.0 && (now - self.last_edge) * 1e6 < 4.0 * p.max(20_000.0)).then(|| (1e6 / p) as f32)
    }
}

// ------------------------------------------------------------------ motors

/// Average voltages an H-bridge channel puts on its two outputs, for the
/// duty cycles of its inputs and of its enable pin.
pub fn hbridge(in1: f32, in2: f32, enable: f32, vm: f32) -> (f32, f32) {
    let v = enable.clamp(0.0, 1.0) * vm.max(0.0);
    (in1.clamp(0.0, 1.0) * v, in2.clamp(0.0, 1.0) * v)
}

/// Unipolar stepper (28BYJ-48 on a ULN2003): half-step position counter.
#[derive(Debug, Default, Clone)]
pub struct Stepper {
    phase: Option<usize>,
    /// Half-steps from the start (positive = clockwise).
    pub half_steps: i64,
}

/// Half-step coil patterns IN1..IN4.
const HALF: [[bool; 4]; 8] = [
    [true, false, false, false],
    [true, true, false, false],
    [false, true, false, false],
    [false, true, true, false],
    [false, false, true, false],
    [false, false, true, true],
    [false, false, false, true],
    [true, false, false, true],
];

impl Stepper {
    pub fn update(&mut self, coils: [bool; 4]) {
        let Some(p) = HALF.iter().position(|c| *c == coils) else {
            return;
        };
        if let Some(prev) = self.phase {
            let delta = (p as i64 - prev as i64).rem_euclid(8);
            self.half_steps += match delta {
                0 => 0,
                1..=3 => delta,
                4 => 0,
                _ => delta - 8,
            };
        }
        self.phase = Some(p);
    }

    pub fn degrees(&self, steps_per_rev: f32) -> f32 {
        let per_rev = (steps_per_rev * 2.0).max(1.0);
        (self.half_steps as f32 / per_rev * 360.0).rem_euclid(360.0)
    }
}

// ------------------------------------------------------------------ HD44780

/// HD44780 character LCD controller (16×2), 4- or 8-bit bus.
#[derive(Debug, Clone)]
pub struct Hd44780 {
    pub ddram: [u8; 128],
    pub cgram: [u8; 64],
    addr: usize,
    cg: bool,
    increment: bool,
    pub display_on: bool,
    pub cursor: bool,
    four_bit: bool,
    pending: Option<u8>,
}

impl Default for Hd44780 {
    fn default() -> Self {
        Self {
            ddram: [b' '; 128],
            cgram: [0; 64],
            addr: 0,
            cg: false,
            increment: true,
            display_on: false,
            cursor: false,
            four_bit: false,
            pending: None,
        }
    }
}

impl Hd44780 {
    /// Latch on the falling edge of E. `data` holds D7..D0 (D3..D0 unused in 4-bit mode).
    pub fn strobe(&mut self, rs: bool, data: u8) {
        let byte = if self.four_bit {
            let nib = data >> 4;
            match self.pending.take() {
                None => {
                    self.pending = Some(nib);
                    return;
                }
                Some(hi) => hi << 4 | nib,
            }
        } else {
            data
        };
        if rs {
            self.write_data(byte);
        } else {
            self.command(byte);
        }
    }

    fn command(&mut self, c: u8) {
        if c & 0x80 != 0 {
            self.cg = false;
            self.addr = (c & 0x7F) as usize;
        } else if c & 0x40 != 0 {
            self.cg = true;
            self.addr = (c & 0x3F) as usize;
        } else if c & 0x20 != 0 {
            let four = c & 0x10 == 0;
            if four != self.four_bit {
                self.four_bit = four;
                self.pending = None;
            }
        } else if c & 0x10 != 0 {
            // cursor/display shift: not shown
        } else if c & 0x08 != 0 {
            self.display_on = c & 0x04 != 0;
            self.cursor = c & 0x02 != 0;
        } else if c & 0x04 != 0 {
            self.increment = c & 0x02 != 0;
        } else if c & 0x02 != 0 {
            self.addr = 0;
            self.cg = false;
        } else if c & 0x01 != 0 {
            self.ddram = [b' '; 128];
            self.addr = 0;
            self.cg = false;
            self.increment = true;
        }
    }

    fn write_data(&mut self, b: u8) {
        if self.cg {
            self.cgram[self.addr & 0x3F] = b & 0x1F;
            self.addr = (self.addr + 1) & 0x3F;
        } else {
            self.ddram[self.addr & 0x7F] = b;
            self.addr = if self.increment {
                self.addr + 1
            } else {
                self.addr.wrapping_sub(1)
            } & 0x7F;
        }
    }

    /// The two visible 16-character lines.
    pub fn lines(&self) -> [String; 2] {
        let line = |base: usize| {
            (0..16)
                .map(|i| match self.ddram[base + i] {
                    0..=7 => '▒',
                    b @ 0x20..=0x7E => b as char,
                    _ => '?',
                })
                .collect()
        };
        [line(0x00), line(0x40)]
    }
}

// ------------------------------------------------------------------ WS2812

/// Decodes WS2812 ("NeoPixel") bit timing from edges with cycle timestamps.
#[derive(Debug, Clone, Default)]
pub struct Ws2812 {
    bits: Vec<bool>,
    rise: Option<f64>,
    last_fall: f64,
    pub pixels: Vec<[u8; 3]>,
    pub count: usize,
}

impl Ws2812 {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            pixels: vec![[0; 3]; count],
            ..Default::default()
        }
    }

    pub fn edge(&mut self, t: f64, high: bool) {
        if high {
            if t - self.last_fall > 50e-6 {
                self.latch();
            }
            self.rise = Some(t);
        } else if let Some(r) = self.rise.take() {
            let width = t - r;
            if width < 5e-6 && self.bits.len() < 24 * 1024 {
                self.bits.push(width > 0.55e-6);
            }
            self.last_fall = t;
        }
    }

    /// Change the strip length, keeping the pixels that remain.
    pub fn resize(&mut self, count: usize) {
        self.count = count;
        self.pixels.resize(count, [0; 3]);
    }

    /// Show pending bits once the line has been low long enough.
    pub fn idle(&mut self, now: f64) {
        if now - self.last_fall > 50e-6 {
            self.latch();
        }
    }

    fn latch(&mut self) {
        if self.bits.len() < 24 {
            self.bits.clear();
            return;
        }
        for (i, chunk) in self
            .bits
            .as_chunks::<24>()
            .0
            .iter()
            .take(self.count)
            .enumerate()
        {
            let byte = |k: usize| {
                chunk[k * 8..k * 8 + 8]
                    .iter()
                    .fold(0u8, |a, b| a << 1 | *b as u8)
            };
            // GRB on the wire
            self.pixels[i] = [byte(1), byte(0), byte(2)];
        }
        self.bits.clear();
    }

    /// Set pixels directly (virtual-HAL boards send colors, not bits).
    pub fn set(&mut self, i: usize, rgb: [u8; 3]) {
        if let Some(p) = self.pixels.get_mut(i) {
            *p = rgb;
        }
    }
}

// ------------------------------------------------------------------ SSD1306

/// SSD1306 128×64 OLED controller on I2C.
#[derive(Debug, Clone)]
pub struct Ssd1306 {
    pub addr: u8,
    /// 8 pages × 128 columns; bit n of a byte is row `page*8 + n`.
    pub gddram: Vec<u8>,
    pub on: bool,
    pub inverted: bool,
    control: Option<u8>,
    args: Vec<u8>,
    need: usize,
    cmd: u8,
    col: (u8, u8, u8),
    page: (u8, u8, u8),
    horizontal: bool,
}

impl Ssd1306 {
    pub fn new(addr: u8) -> Self {
        Self {
            addr,
            gddram: vec![0; 1024],
            on: false,
            inverted: false,
            control: None,
            args: Vec::new(),
            need: 0,
            cmd: 0,
            col: (0, 0, 127),
            page: (0, 0, 7),
            horizontal: false,
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> bool {
        x < 128 && y < 64 && self.gddram[(y / 8) * 128 + x] >> (y % 8) & 1 != 0
    }

    fn command(&mut self, b: u8) {
        if self.need > 0 {
            self.args.push(b);
            self.need -= 1;
            if self.need == 0 {
                self.finish();
            }
            return;
        }
        self.cmd = b;
        self.args.clear();
        self.need = match b {
            0x20 | 0x81 | 0x8D | 0xA8 | 0xD3 | 0xD5 | 0xD9 | 0xDA | 0xDB => 1,
            0x21 | 0x22 => 2,
            0x26 | 0x27 => 6,
            0x29 | 0x2A => 5,
            0xA3 => 2,
            _ => 0,
        };
        if self.need == 0 {
            self.finish();
        }
    }

    fn finish(&mut self) {
        let a = &self.args;
        match self.cmd {
            0x20 => self.horizontal = a[0] & 3 == 0,
            0x21 => self.col = (a[0] & 127, a[0] & 127, a[1] & 127),
            0x22 => self.page = (a[0] & 7, a[0] & 7, a[1] & 7),
            0xAE => self.on = false,
            0xAF => self.on = true,
            0xA6 => self.inverted = false,
            0xA7 => self.inverted = true,
            0x00..=0x0F => self.col.0 = (self.col.0 & 0xF0) | (self.cmd & 0x0F),
            0x10..=0x1F => self.col.0 = (self.col.0 & 0x0F) | ((self.cmd & 0x0F) << 4),
            0xB0..=0xB7 => self.page.0 = self.cmd & 7,
            _ => {}
        }
    }

    fn data(&mut self, b: u8) {
        let i = self.page.0 as usize * 128 + self.col.0 as usize % 128;
        self.gddram[i % 1024] = b;
        if self.col.0 >= self.col.2 {
            self.col.0 = self.col.1;
            if self.horizontal {
                self.page.0 = if self.page.0 >= self.page.2 {
                    self.page.1
                } else {
                    self.page.0 + 1
                };
            }
        } else {
            self.col.0 += 1;
        }
    }
}

impl I2cDevice for Ssd1306 {
    fn address(&self) -> u8 {
        self.addr
    }
    fn start(&mut self, _read: bool) {
        self.control = None;
    }
    fn write(&mut self, byte: u8) -> bool {
        match self.control {
            None => self.control = Some(byte),
            Some(c) => {
                if c & 0x40 != 0 {
                    self.data(byte);
                } else {
                    self.command(byte);
                }
                // Co bit clear: the rest of the transfer is the same kind
                if c & 0x80 != 0 {
                    self.control = None;
                }
            }
        }
        true
    }
    fn read(&mut self) -> u8 {
        if self.on { 0x03 } else { 0x43 }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------------ register devices

/// A device with an 8-bit register pointer (most I2C sensors).
#[derive(Debug, Clone)]
pub struct RegisterDevice {
    pub addr: u8,
    pub regs: Vec<u8>,
    ptr: u8,
    first: bool,
}

impl RegisterDevice {
    pub fn new(addr: u8) -> Self {
        Self {
            addr,
            regs: vec![0; 256],
            ptr: 0,
            first: true,
        }
    }
}

impl I2cDevice for RegisterDevice {
    fn address(&self) -> u8 {
        self.addr
    }
    fn start(&mut self, read: bool) {
        self.first = !read;
    }
    fn write(&mut self, byte: u8) -> bool {
        if self.first {
            self.ptr = byte;
            self.first = false;
        } else {
            self.regs[self.ptr as usize] = byte;
            self.ptr = self.ptr.wrapping_add(1);
        }
        true
    }
    fn read(&mut self) -> u8 {
        let v = self.regs[self.ptr as usize];
        self.ptr = self.ptr.wrapping_add(1);
        v
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn inherit(&mut self, old: &dyn I2cDevice) {
        // the BME280's settings (the only plain register device): the new
        // readings stay, what the sketch configured is kept
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            for reg in [0xF2, 0xF4, 0xF5] {
                self.regs[reg] = o.regs[reg];
            }
            (self.ptr, self.first) = (o.ptr, o.first);
        }
    }
}

/// A register device on SPI, with the BME280's protocol: the first byte is the
/// register (bit 7 set = read, clear = write), and reads advance by
/// themselves. Works in SPI modes 0 and 3; other modes read as `0xFF`.
#[derive(Debug, Clone)]
pub struct SpiRegisters {
    pub dev: RegisterDevice,
    /// The register the next byte belongs to; `None` before the first byte.
    reg: Option<(u8, bool)>,
}

impl SpiRegisters {
    pub fn new(dev: RegisterDevice) -> Self {
        Self { dev, reg: None }
    }
}

impl SpiDevice for SpiRegisters {
    fn select(&mut self, _on: bool) {
        self.reg = None;
    }
    fn transfer(&mut self, byte: u8, mode: u8) -> u8 {
        if mode != 0 && mode != 3 {
            return 0xFF;
        }
        match self.reg {
            None => {
                self.reg = Some((byte | 0x80, byte & 0x80 != 0));
                0xFF
            }
            Some((reg, true)) => {
                self.reg = Some((reg.wrapping_add(1), true));
                self.dev.regs[reg as usize]
            }
            Some((reg, false)) => {
                // writes come in register, value pairs
                self.dev.regs[reg as usize] = byte;
                self.reg = None;
                0xFF
            }
        }
    }
}

/// MPU6050 accelerometer and gyroscope at a fixed attitude. The data
/// registers follow the full-scale ranges the sketch selects.
#[derive(Debug, Clone)]
pub struct Mpu6050 {
    pub dev: RegisterDevice,
    accel: [f32; 3],
    gyro: [f32; 3],
    temp_c: f32,
}

impl Mpu6050 {
    /// `accel` in g, `gyro` in °/s.
    pub fn new(addr: u8, accel: [f32; 3], gyro: [f32; 3], temp_c: f32) -> Self {
        let mut d = Self {
            dev: RegisterDevice::new(addr),
            accel,
            gyro,
            temp_c,
        };
        d.power_on();
        d
    }

    fn power_on(&mut self) {
        self.dev.regs.fill(0);
        self.dev.regs[0x6B] = 0x40; // asleep
        self.refresh();
    }

    fn refresh(&mut self) {
        let r = &mut self.dev.regs;
        r[0x75] = 0x68; // WHO_AM_I
        // ±2/4/8/16 g and ±250/500/1000/2000 °/s full scale
        let gyro_scale = 131.0 / (1 << ((r[0x1B] >> 3) & 3)) as f32;
        let accel_scale = 16384.0 / (1 << ((r[0x1C] >> 3) & 3)) as f32;
        let mut put = |reg: usize, v: f32| {
            let v = v.round().clamp(-32768.0, 32767.0) as i16;
            [r[reg], r[reg + 1]] = v.to_be_bytes();
        };
        for i in 0..3 {
            put(0x3B + 2 * i, self.accel[i] * accel_scale);
            put(0x43 + 2 * i, self.gyro[i] * gyro_scale);
        }
        put(0x41, (self.temp_c - 36.53) * 340.0);
    }
}

impl I2cDevice for Mpu6050 {
    fn address(&self) -> u8 {
        self.dev.addr
    }
    fn start(&mut self, read: bool) {
        self.dev.start(read);
    }
    fn write(&mut self, byte: u8) -> bool {
        let reg = (!self.dev.first).then_some(self.dev.ptr);
        self.dev.write(byte);
        match reg {
            // PWR_MGMT_1.DEVICE_RESET clears itself with everything else
            Some(0x6B) if byte & 0x80 != 0 => self.power_on(),
            Some(_) => self.refresh(),
            None => {}
        }
        true
    }
    fn read(&mut self) -> u8 {
        self.dev.read()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn inherit(&mut self, old: &dyn I2cDevice) {
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            self.dev = o.dev.clone();
            self.refresh();
        }
    }
}

/// SparkFun Qwiic Ultrasonic: two bytes of distance in millimetres.
#[derive(Debug, Clone)]
pub struct QwiicSonar {
    pub addr: u8,
    pub mm: u16,
    idx: u8,
}

impl QwiicSonar {
    pub fn new(addr: u8, cm: f32) -> Self {
        Self {
            addr,
            mm: (cm * 10.0).clamp(0.0, 65535.0) as u16,
            idx: 0,
        }
    }
}

impl I2cDevice for QwiicSonar {
    fn address(&self) -> u8 {
        self.addr
    }
    fn start(&mut self, _read: bool) {
        self.idx = 0;
    }
    fn write(&mut self, _byte: u8) -> bool {
        true
    }
    fn read(&mut self) -> u8 {
        let b = if self.idx == 0 {
            (self.mm >> 8) as u8
        } else {
            self.mm as u8
        };
        self.idx = self.idx.saturating_add(1);
        b
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ------------------------------------------------------------------ BME280

/// Calibration constants from the Bosch BME280 datasheet example.
struct Calib {
    t: [i64; 3],
    p: [i64; 9],
    h1: i64,
    h2: i64,
    h3: i64,
    h4: i64,
    h5: i64,
    h6: i64,
}

const CAL: Calib = Calib {
    t: [27504, 26435, -1000],
    p: [36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000],
    h1: 75,
    h2: 362,
    h3: 0,
    h4: 313,
    h5: 50,
    h6: 30,
};

fn bme_t_fine(adc_t: i64) -> i64 {
    let v1 = (((adc_t >> 3) - (CAL.t[0] << 1)) * CAL.t[1]) >> 11;
    let v2 = (((((adc_t >> 4) - CAL.t[0]) * ((adc_t >> 4) - CAL.t[0])) >> 12) * CAL.t[2]) >> 14;
    v1 + v2
}

/// Pressure in Pa (datasheet 64-bit integer formula).
fn bme_pressure(adc_p: i64, t_fine: i64) -> f64 {
    let p = &CAL.p;
    let mut v1 = t_fine - 128000;
    let mut v2 = v1 * v1 * p[5];
    v2 += (v1 * p[4]) << 17;
    v2 += p[3] << 35;
    v1 = ((v1 * v1 * p[2]) >> 8) + ((v1 * p[1]) << 12);
    v1 = (((1i64 << 47) + v1) * p[0]) >> 33;
    if v1 == 0 {
        return 0.0;
    }
    let mut pr = 1048576 - adc_p;
    pr = (((pr << 31) - v2) * 3125) / v1;
    let v1 = (p[8] * (pr >> 13) * (pr >> 13)) >> 25;
    let v2 = (p[7] * pr) >> 19;
    pr = ((pr + v1 + v2) >> 8) + (p[6] << 4);
    pr as f64 / 256.0
}

fn bme_humidity(adc_h: i64, t_fine: i64) -> f64 {
    let mut v = t_fine - 76800;
    v = ((((adc_h << 14) - (CAL.h4 << 20) - (CAL.h5 * v)) + 16384) >> 15)
        * (((((((v * CAL.h6) >> 10) * (((v * CAL.h3) >> 11) + 32768)) >> 10) + 2097152) * CAL.h2
            + 8192)
            >> 14);
    v -= ((((v >> 15) * (v >> 15)) >> 7) * CAL.h1) >> 4;
    v = v.clamp(0, 419430400);
    (v >> 12) as f64 / 1024.0
}

/// Find the raw ADC value whose compensated reading is closest to `target`
/// (every compensation formula is monotonic in its raw input).
fn invert(target: f64, lo: i64, hi: i64, rising: bool, f: impl Fn(i64) -> f64) -> i64 {
    let (mut lo, mut hi) = (lo, hi);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if (f(mid) < target) == rising {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if (f(lo) - target).abs() <= (f(hi) - target).abs() {
        lo
    } else {
        hi
    }
}

/// BME280 registers that read back as the given conditions.
pub fn bme280(addr: u8, temp_c: f32, humidity: f32, pressure_hpa: f32) -> RegisterDevice {
    let mut d = RegisterDevice::new(addr);
    d.regs[0xD0] = 0x60; // chip id
    let t16 = |d: &mut RegisterDevice, reg: usize, v: i64| {
        d.regs[reg] = v as u8;
        d.regs[reg + 1] = (v >> 8) as u8;
    };
    for (i, v) in CAL.t.iter().enumerate() {
        t16(&mut d, 0x88 + 2 * i, *v);
    }
    for (i, v) in CAL.p.iter().enumerate() {
        t16(&mut d, 0x8E + 2 * i, *v);
    }
    d.regs[0xA1] = CAL.h1 as u8;
    t16(&mut d, 0xE1, CAL.h2);
    d.regs[0xE3] = CAL.h3 as u8;
    d.regs[0xE4] = (CAL.h4 >> 4) as u8;
    d.regs[0xE5] = ((CAL.h4 & 0xF) | ((CAL.h5 & 0xF) << 4)) as u8;
    d.regs[0xE6] = (CAL.h5 >> 4) as u8;
    d.regs[0xE7] = CAL.h6 as u8;
    let adc_t = invert(temp_c as f64 * 100.0, 0, 1 << 20, true, |a| {
        ((bme_t_fine(a) * 5 + 128) >> 8) as f64
    });
    let t_fine = bme_t_fine(adc_t);
    let adc_p = invert(pressure_hpa as f64 * 100.0, 0, 1 << 20, false, |a| {
        bme_pressure(a, t_fine)
    });
    let adc_h = invert(humidity as f64, 0, 1 << 16, true, |a| {
        bme_humidity(a, t_fine)
    });
    let put20 = |d: &mut RegisterDevice, reg: usize, v: i64| {
        d.regs[reg] = (v >> 12) as u8;
        d.regs[reg + 1] = (v >> 4) as u8;
        d.regs[reg + 2] = ((v & 0xF) << 4) as u8;
    };
    put20(&mut d, 0xF7, adc_p);
    put20(&mut d, 0xFA, adc_t);
    d.regs[0xFD] = (adc_h >> 8) as u8;
    d.regs[0xFE] = adc_h as u8;
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servo_pulse_widths_map_to_angles() {
        assert_eq!(servo_angle(1000.0, 1000.0, 2000.0), 0.0);
        assert_eq!(servo_angle(1500.0, 1000.0, 2000.0), 90.0);
        assert_eq!(servo_angle(2000.0, 1000.0, 2000.0), 180.0);
        assert_eq!(servo_angle(2500.0, 1000.0, 2000.0), 180.0);
        let mut m = PulseMeter::default();
        m.edge(0.0, true);
        m.edge(0.0015, false);
        m.edge(0.020, true);
        assert!((m.width_us.unwrap() - 1500.0).abs() < 1e-6);
        assert!((m.hz(0.021).unwrap() - 50.0).abs() < 0.01);
    }

    #[test]
    fn hbridge_and_stepper() {
        assert_eq!(hbridge(1.0, 0.0, 1.0, 9.0), (9.0, 0.0));
        assert_eq!(hbridge(0.0, 1.0, 0.5, 9.0), (0.0, 4.5));
        // both inputs high brakes: no voltage across the motor
        assert_eq!(hbridge(1.0, 1.0, 1.0, 9.0), (9.0, 9.0));
        // speed control on an input instead of the enable pin
        assert_eq!(hbridge(0.25, 0.0, 1.0, 8.0), (2.0, 0.0));
        let mut s = Stepper::default();
        // full-step clockwise: 4 steps = 8 half-steps
        for c in [
            [true, true, false, false],
            [false, true, true, false],
            [false, false, true, true],
            [true, false, false, true],
            [true, true, false, false],
        ] {
            s.update(c);
        }
        assert_eq!(s.half_steps, 8);
        assert!((s.degrees(2048.0) - 8.0 / 4096.0 * 360.0).abs() < 1e-4);
        s.update([true, false, false, true]);
        assert_eq!(s.half_steps, 6, "reverse");
    }

    #[test]
    fn hd44780_four_bit_init_and_text() {
        let mut lcd = Hd44780::default();
        let nib = |lcd: &mut Hd44780, rs: bool, n: u8| lcd.strobe(rs, n << 4);
        for n in [0x3, 0x3, 0x3, 0x2] {
            nib(&mut lcd, false, n);
        }
        let byte = |lcd: &mut Hd44780, rs: bool, b: u8| {
            lcd.strobe(rs, b & 0xF0);
            lcd.strobe(rs, b << 4);
        };
        for c in [0x28, 0x0C, 0x06, 0x01] {
            byte(&mut lcd, false, c);
        }
        for b in b"Hello" {
            byte(&mut lcd, true, *b);
        }
        byte(&mut lcd, false, 0xC0);
        for b in b"lowlvl" {
            byte(&mut lcd, true, *b);
        }
        assert!(lcd.display_on);
        assert_eq!(lcd.lines()[0], "Hello           ");
        assert_eq!(lcd.lines()[1], "lowlvl          ");
    }

    #[test]
    fn ws2812_bits_decode_to_colors() {
        let mut w = Ws2812::new(2);
        let mut t = 1e-3;
        // pixel 0 = GRB (0x10, 0xFF, 0x00) → red 0xFF, green 0x10
        for byte in [0x10u8, 0xFF, 0x00, 0, 0, 0x80] {
            for i in (0..8).rev() {
                let one = byte >> i & 1 != 0;
                w.edge(t, true);
                t += if one { 0.8e-6 } else { 0.4e-6 };
                w.edge(t, false);
                t += 0.45e-6;
            }
        }
        w.idle(t + 100e-6);
        assert_eq!(w.pixels[0], [0xFF, 0x10, 0x00]);
        assert_eq!(w.pixels[1], [0, 0, 0x80]);
    }

    #[test]
    fn ssd1306_horizontal_addressing() {
        let mut o = Ssd1306::new(0x3C);
        o.start(false);
        for b in [0x00, 0xAF, 0x20, 0x00, 0x21, 0, 127, 0x22, 0, 7] {
            o.write(b);
        }
        o.stop();
        o.start(false);
        o.write(0x40);
        o.write(0b0000_0001);
        o.write(0b1000_0000);
        assert!(o.on);
        assert!(o.pixel(0, 0));
        assert!(o.pixel(1, 7));
        assert!(!o.pixel(1, 0));
    }

    #[test]
    fn bme280_registers_read_back_as_the_targets() {
        let d = bme280(0x77, 24.0, 45.0, 1013.25);
        assert_eq!(d.regs[0xD0], 0x60);
        let raw20 = |r: usize| {
            ((d.regs[r] as i64) << 12) | ((d.regs[r + 1] as i64) << 4) | (d.regs[r + 2] as i64 >> 4)
        };
        let t_fine = bme_t_fine(raw20(0xFA));
        let t = ((t_fine * 5 + 128) >> 8) as f64 / 100.0;
        assert!((t - 24.0).abs() < 0.02, "{t}");
        let p = bme_pressure(raw20(0xF7), t_fine) / 100.0;
        assert!((p - 1013.25).abs() < 0.05, "{p}");
        let h = bme_humidity(((d.regs[0xFD] as i64) << 8) | d.regs[0xFE] as i64, t_fine);
        assert!((h - 45.0).abs() < 0.1, "{h}");
    }

    #[test]
    fn mpu6050_registers_ranges_and_reset() {
        let mut d = Mpu6050::new(0x68, [0.0, 0.0, 1.0], [250.0, 0.0, 0.0], 25.0);
        let word = |d: &Mpu6050, r: usize| i16::from_be_bytes([d.dev.regs[r], d.dev.regs[r + 1]]);
        assert_eq!(d.dev.regs[0x75], 0x68);
        assert_eq!(word(&d, 0x3F), 16384);
        let set = |d: &mut Mpu6050, reg: u8, v: u8| {
            d.start(false);
            d.write(reg);
            d.write(v);
            d.stop();
        };
        // ±8 g: 4096 counts per g; ±500 °/s: 65.5 per °/s
        set(&mut d, 0x1C, 0x10);
        set(&mut d, 0x1B, 0x08);
        assert_eq!(word(&d, 0x3F), 4096);
        assert_eq!(word(&d, 0x43), 16375);
        // a changed prop keeps what the sketch configured
        let mut n = Mpu6050::new(0x68, [1.0, 0.0, 0.0], [0.0; 3], 25.0);
        n.inherit(&d);
        assert_eq!((word(&n, 0x3B), word(&n, 0x3F)), (4096, 0));
        // libraries set DEVICE_RESET and wait for it to clear
        set(&mut d, 0x6B, 0x80);
        assert_eq!(d.dev.regs[0x6B], 0x40);
        assert_eq!(word(&d, 0x3F), 16384);
    }
}
