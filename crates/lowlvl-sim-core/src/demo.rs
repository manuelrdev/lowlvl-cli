// SPDX-License-Identifier: Apache-2.0
//! Built-in programs for the example circuits on boards without an
//! instruction-level core. They run in a thread of their own and talk to the
//! simulator in the virtual HAL's protocol, exactly like a compiled sketch,
//! but need no C++ compiler.

use crate::hal::HalMsg;
use std::sync::mpsc::{Receiver, SyncSender};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demo {
    /// A servo on D9 sweeps back and forth; the pot on A0 sets the pace.
    ServoSweep,
    /// D8 is a 100 Hz square wave; A0 reads the divider behind it.
    Divider,
    /// Text and a moving bar on an SSD1306 at 0x3C.
    Oled,
}

impl Demo {
    pub fn name(self) -> &'static str {
        match self {
            Demo::ServoSweep => "servo sweep",
            Demo::Divider => "voltage divider",
            Demo::Oled => "OLED display",
        }
    }
}

/// The program's side of the connection. Every call is `None` once the
/// simulator has let go of it, which ends the program.
pub(crate) struct Board {
    pub tx: SyncSender<HalMsg>,
    pub rx: Receiver<String>,
}

impl Board {
    fn send(&self, m: HalMsg) -> Option<()> {
        self.tx.send(m).ok()
    }

    /// Send a request and wait for its reply (`tag value`).
    fn ask(&self, m: HalMsg, tag: &str) -> Option<i64> {
        self.send(m)?;
        loop {
            let line = self.rx.recv().ok()?;
            let mut it = line.split_ascii_whitespace();
            if it.next() == Some(tag) {
                return Some(it.next().and_then(|v| v.parse().ok()).unwrap_or(0));
            }
        }
    }

    fn delay_us(&self, us: u64) -> Option<()> {
        self.ask(HalMsg::Delay(us), "d").map(drop)
    }

    fn analog(&self, pin: u8) -> Option<i64> {
        self.ask(HalMsg::ReadAnalog(pin), "a")
    }

    fn write(&self, pin: u8, high: bool) -> Option<()> {
        self.send(HalMsg::Write { t_us: 0, pin, high })
    }

    fn print(&self, text: String) -> Option<()> {
        self.send(HalMsg::Serial((text + "\r\n").into_bytes()))
    }

    fn i2c(&self, addr: u8, data: Vec<u8>) -> Option<bool> {
        Some(self.ask(HalMsg::I2cWrite { addr, data }, "i")? != 0)
    }
}

/// Run `demo` until the simulator goes away. `a0` is the pin number of A0.
pub(crate) fn run(demo: Demo, a0: u8, b: Board) {
    let _ = b.ask(HalMsg::Hello, "h").and_then(|_| {
        b.send(HalMsg::Baud(115_200))?;
        match demo {
            Demo::ServoSweep => servo_sweep(&b, a0),
            Demo::Divider => divider(&b, a0),
            Demo::Oled => oled(&b),
        }
    });
}

fn servo_sweep(b: &Board, a0: u8) -> Option<()> {
    b.print("Servo sweep: turn the potentiometer to change the speed".into())?;
    let (mut angle, mut step) = (90i64, 1i64);
    for n in 0u64.. {
        let pot = b.analog(a0)?;
        // 0.4 to 4 degrees every 20 ms
        let pace = 4 + pot * 36 / 1023;
        angle += step * pace;
        if angle >= 1800 {
            (angle, step) = (1800, -1);
        } else if angle <= 0 {
            (angle, step) = (0, 1);
        }
        let us = (544 + angle * 1856 / 1800) as u32;
        b.send(HalMsg::Servo { pin: 9, us })?;
        if n % 25 == 0 {
            b.print(format!("angle:{},pot:{pot}", angle / 10))?;
        }
        b.delay_us(20_000)?;
    }
    None
}

fn divider(b: &Board, a0: u8) -> Option<()> {
    b.print("Divider: CH1 = D8, CH2 = the middle of 10k / 10k".into())?;
    b.send(HalMsg::Mode { pin: 8, mode: 1 })?;
    for n in 0u64.. {
        b.write(8, true)?;
        b.delay_us(2_500)?;
        if n % 50 == 0 {
            let raw = b.analog(a0)?;
            b.print(format!("divider:{:.2} V", raw as f64 * 5.0 / 1023.0))?;
        }
        b.delay_us(2_500)?;
        b.write(8, false)?;
        b.delay_us(5_000)?;
    }
    None
}

const OLED: u8 = 0x3C;

/// 5×7 glyphs, one byte per column, bit 0 on top.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0x3E, 0x51, 0x49, 0x45, 0x3E],
        '1' => [0x00, 0x42, 0x7F, 0x40, 0x00],
        '2' => [0x42, 0x61, 0x51, 0x49, 0x46],
        '3' => [0x21, 0x41, 0x45, 0x4B, 0x31],
        '4' => [0x18, 0x14, 0x12, 0x7F, 0x10],
        '5' => [0x27, 0x45, 0x45, 0x45, 0x39],
        '6' => [0x3C, 0x4A, 0x49, 0x49, 0x30],
        '7' => [0x01, 0x71, 0x09, 0x05, 0x03],
        '8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        '9' => [0x06, 0x49, 0x49, 0x29, 0x1E],
        'A' => [0x7E, 0x11, 0x11, 0x11, 0x7E],
        'C' => [0x3E, 0x41, 0x41, 0x41, 0x22],
        'D' => [0x7F, 0x41, 0x41, 0x22, 0x1C],
        'E' => [0x7F, 0x49, 0x49, 0x49, 0x41],
        'I' => [0x00, 0x41, 0x7F, 0x41, 0x00],
        'L' => [0x7F, 0x40, 0x40, 0x40, 0x40],
        'M' => [0x7F, 0x02, 0x0C, 0x02, 0x7F],
        'O' => [0x3E, 0x41, 0x41, 0x41, 0x3E],
        'S' => [0x46, 0x49, 0x49, 0x49, 0x31],
        'V' => [0x1F, 0x20, 0x40, 0x20, 0x1F],
        'W' => [0x3F, 0x40, 0x38, 0x40, 0x3F],
        'X' => [0x63, 0x14, 0x08, 0x14, 0x63],
        '-' => [0x08; 5],
        _ => [0; 5],
    }
}

fn text(page: &mut [u8; 1024], x: usize, row: usize, s: &str, big: bool) {
    let k = if big { 2 } else { 1 };
    for (i, c) in s.chars().enumerate() {
        for (j, col) in glyph(c).into_iter().enumerate() {
            for bit in 0..7 {
                if col >> bit & 1 == 0 {
                    continue;
                }
                for dx in 0..k {
                    for dy in 0..k {
                        let (px, py) = (x + (i * 6 + j) * k + dx, row + bit * k + dy);
                        if px < 128 && py < 64 {
                            page[py / 8 * 128 + px] |= 1 << (py % 8);
                        }
                    }
                }
            }
        }
    }
}

fn oled(b: &Board) -> Option<()> {
    let init = vec![
        0x00, 0xAE, 0x20, 0x00, 0x8D, 0x14, 0xA1, 0xC8, 0x81, 0xCF, 0xA4, 0xA6, 0xAF,
    ];
    if b.i2c(OLED, init)? {
        b.print("SSD1306 found at 0x3C".into())?;
    } else {
        b.print("no display at 0x3C: check SDA and SCL".into())?;
    }
    for n in 0u32.. {
        let mut page = [0u8; 1024];
        text(&mut page, 4, 4, "LOWLVL-SIM", true);
        text(&mut page, 22, 26, "I2C OLED 128X64", false);
        text(&mut page, 34, 38, &format!("{:09}", n), false);
        for x in 4..124 {
            page[6 * 128 + x] |= 0x81;
        }
        // a bar that goes back and forth
        let at = (n * 4 % 208) as usize;
        let at = 6 + if at > 104 { 208 - at } else { at };
        for col in &mut page[6 * 128 + at..6 * 128 + at + 12] {
            *col |= 0x3C;
        }
        b.i2c(OLED, vec![0x00, 0x21, 0, 127, 0x22, 0, 7])?;
        for chunk in page.chunks(128) {
            let mut data = vec![0x40];
            data.extend_from_slice(chunk);
            b.i2c(OLED, data)?;
        }
        b.delay_us(100_000)?;
    }
    None
}
