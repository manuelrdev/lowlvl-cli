// SPDX-License-Identifier: Apache-2.0
//! The example circuits of the Examples browser: wired, and the first six
//! with firmware on the board, so that Run is all they need.

use lowlvl_sim_core::demo::Demo;
use lowlvl_sim_core::project::{PinRef, Placed, Project, Wire, WireColor};
use lowlvl_sim_core::sim::Firmware;

/// Blink + USART for the ATmega328P, built from
/// `lowlvl-sim-core/testdata/blink-serial.ino`.
pub const BLINK_HEX: &str = include_str!("../../lowlvl-sim-core/testdata/blink-serial.hex");
const BUTTON_HEX: &str = include_str!("../../lowlvl-sim-core/testdata/button-toggle.hex");
const MOTOR_HEX: &str = include_str!("../../lowlvl-sim-core/testdata/motor-l298n.hex");

/// What is on the example's board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Program {
    Hex(&'static str),
    Demo(Demo),
    /// Bring your own sketch.
    None,
}

impl Program {
    pub fn firmware(self) -> Option<Result<Firmware, String>> {
        match self {
            Program::Hex(h) => Some(lowlvl_sim_core::avr::load::parse_hex(h).map(Firmware::Image)),
            Program::Demo(d) => Some(Ok(Firmware::Demo(d))),
            Program::None => None,
        }
    }
}

pub struct Example {
    pub title: &'static str,
    pub about: &'static str,
    pub program: Program,
}

const fn ex(title: &'static str, about: &'static str, program: Program) -> Example {
    Example {
        title,
        about,
        program,
    }
}

pub const EXAMPLES: [Example; 11] = [
    ex(
        "Arduino UNO R3 — Blink (LED + 220Ω + Scope Probe)",
        "GPIO, a current-limiting resistor and PWM on the scope",
        Program::Hex(BLINK_HEX),
    ),
    ex(
        "Seeed XIAO ESP32-C6 — Servo Sweep + Potentiometer",
        "The pot sets how fast the servo sweeps",
        Program::Demo(Demo::ServoSweep),
    ),
    ex(
        "Arduino UNO R3 — Pushbutton Pull-Up LED Toggle",
        "INPUT_PULLUP and debouncing: click the button while it runs",
        Program::Hex(BUTTON_HEX),
    ),
    ex(
        "Arduino UNO R3 — DC Motor + L298N H-Bridge",
        "Direction pins and PWM speed through a motor driver",
        Program::Hex(MOTOR_HEX),
    ),
    ex(
        "Arduino UNO R4 WiFi — Voltage Divider + Dual-Channel Scope",
        "CH1 is the 5 V square wave on D8, CH2 half of it",
        Program::Demo(Demo::Divider),
    ),
    ex(
        "Seeed XIAO ESP32-S3 — I2C OLED 128×64 Display",
        "Text and a moving bar on an SSD1306 at 0x3C",
        Program::Demo(Demo::Oled),
    ),
    ex(
        "Arduino UNO R3 — Servo on D9",
        "Wiring only: flash your own sketch",
        Program::None,
    ),
    ex(
        "Arduino Nano — Button and LED",
        "Wiring only: flash your own sketch",
        Program::None,
    ),
    ex(
        "9 V Supply — 10k / 4.7k Divider and CH1",
        "No board: DC solving, CH1 reads 2.88 V",
        Program::None,
    ),
    ex(
        "Arduino UNO R4 WiFi — I2C OLED + BME280",
        "Wiring only: two devices on one bus",
        Program::None,
    ),
    ex(
        "Arduino UNO R3 — Stepper + ULN2003",
        "Wiring only: flash your own sketch",
        Program::None,
    ),
];

struct T {
    p: Project,
}

impl T {
    fn new(name: &str) -> Self {
        Self {
            p: Project {
                name: name.into(),
                ..Default::default()
            },
        }
    }
    fn part(&mut self, part: &str, x: f32, y: f32, rot: u8, props: &[(&str, &str)]) -> u32 {
        self.placed(part, x, y, rot, false, props)
    }
    fn placed(
        &mut self,
        part: &str,
        x: f32,
        y: f32,
        rot: u8,
        flip: bool,
        props: &[(&str, &str)],
    ) -> u32 {
        let uid = self.p.uid();
        self.p.parts.push(Placed {
            uid,
            part: part.into(),
            x,
            y,
            rot,
            flip,
            locked: false,
            props: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        });
        uid
    }
    /// A wire routed automatically (orthogonal, out of each pin's edge).
    fn wire(&mut self, a: (u32, &str), b: (u32, &str), color: WireColor) {
        self.wire_via(a, b, color, &[]);
    }
    /// A wire through hand-placed corners.
    fn wire_via(&mut self, a: (u32, &str), b: (u32, &str), color: WireColor, bends: &[(f32, f32)]) {
        let uid = self.p.uid();
        self.p.wires.push(Wire {
            uid,
            a: PinRef {
                uid: a.0,
                pin: a.1.into(),
            },
            b: PinRef {
                uid: b.0,
                pin: b.1.into(),
            },
            bends: bends.to_vec(),
            color,
        });
    }
    fn note(&mut self, x: f32, y: f32, w: f32, h: f32, text: &str) {
        let uid = self.p.uid();
        self.p.notes.push(lowlvl_sim_core::project::Note {
            uid,
            x,
            y,
            w,
            h,
            text: text.into(),
        });
    }
}

/// The circuit of example `i`. Wires run orthogonally around the boards'
/// silkscreen, and wires of different nets never run on top of each other.
pub fn build(i: usize) -> Project {
    use WireColor::*;
    match i {
        0 => {
            let mut t = T::new("Blink");
            let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
            let (bx, by) = (34.0, 1.0);
            let bb = t.part("breadboard-830", bx, by, 0, &[]);
            // LED turned over the centre channel: anode in E13, cathode in E14
            let led = t.part("led", bx + 15.0, by + 8.0, 2, &[("color", "red")]);
            // 220 Ω from C14 to C18
            let r = t.part("resistor", bx + 16.0, by + 13.0, 0, &[("ohms", "220")]);
            // D13 comes in from below; GND feeds the top rail, linked to the bottom one
            t.wire_via(
                (uno, "D13"),
                (bb, "A13"),
                Yellow,
                &[(12.0, -0.5), (31.0, -0.5), (31.0, 23.0), (49.0, 23.0)],
            );
            t.wire_via(
                (uno, "GND"),
                (bb, "TN1"),
                Black,
                &[(11.0, -1.5), (38.0, -1.5)],
            );
            t.wire((bb, "TN2"), (bb, "BN2"), Black);
            t.wire((bb, "A18"), (bb, "BN15"), Black);
            // CH1 on D9 (a 490 Hz PWM), CH2 on the LED's D13 strip
            t.part("scope-probe", 16.0, 1.0, 0, &[("channel", "1")]);
            t.part("scope-probe", 49.0, 15.0, 0, &[("channel", "2")]);
            t.note(0.0, 23.5, 26.0, 5.0, "Blink is on the board: press Run (F5).\nWrite your own sketch in lowlvl-cli and press Ctrl+U to flash it here.");
            let _ = (led, r);
            t.p
        }
        1 => {
            let mut t = T::new("Servo Sweep");
            let xiao = t.part("seeed-xiao-esp32c6", 0.0, 0.0, 0, &[]);
            let pot = t.part("potentiometer", 12.0, 12.0, 0, &[]);
            let servo = t.part("servo-sg90", 24.0, 12.0, 0, &[]);
            t.wire_via((xiao, "3V3"), (pot, "1"), Red, &[(3.0, 8.0), (12.0, 8.0)]);
            t.wire_via((xiao, "GND"), (pot, "2"), Black, &[(2.0, 9.0), (14.0, 9.0)]);
            t.wire_via(
                (xiao, "D0"),
                (pot, "W"),
                Yellow,
                &[(1.0, -2.0), (13.0, -2.0)],
            );
            t.wire_via(
                (xiao, "D9"),
                (servo, "SIG"),
                Orange,
                &[(5.0, 7.0), (26.0, 7.0)],
            );
            t.wire_via(
                (xiao, "5V"),
                (servo, "VCC"),
                Red,
                &[(1.0, 18.0), (25.0, 18.0)],
            );
            t.wire_via(
                (xiao, "GND"),
                (servo, "GND"),
                Black,
                &[(2.0, 17.0), (24.0, 17.0)],
            );
            t.part("scope-probe", 26.0, 14.0, 0, &[("channel", "1")]);
            t.note(
                16.0,
                -4.0,
                24.0,
                5.0,
                "Press Run (F5), then drag the knob: it sets the speed of the sweep.\nCH1 shows the servo's 50 Hz pulses.",
            );
            t.p
        }
        2 => {
            let mut t = T::new("Button Toggle");
            let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
            let (bx, by) = (34.0, 1.0);
            let bb = t.part("breadboard-830", bx, by, 0, &[]);
            // LED anode in E13, cathode in E14; 220 Ω from C14 to C18
            t.part("led", bx + 15.0, by + 8.0, 2, &[("color", "green")]);
            t.part("resistor", bx + 16.0, by + 13.0, 0, &[("ohms", "220")]);
            // the button joins columns 30 and 32
            t.part("pushbutton", bx + 32.0, by + 5.0, 1, &[]);
            t.wire_via(
                (uno, "D13"),
                (bb, "A13"),
                Yellow,
                &[(12.0, -0.5), (31.0, -0.5), (31.0, 23.0), (49.0, 23.0)],
            );
            t.wire_via(
                (uno, "GND"),
                (bb, "TN1"),
                Black,
                &[(11.0, -1.5), (38.0, -1.5)],
            );
            t.wire_via(
                (uno, "D2"),
                (bb, "J30"),
                Blue,
                &[(24.0, -2.5), (66.0, -2.5)],
            );
            t.wire((bb, "J32"), (bb, "TN26"), Black);
            t.wire((bb, "TN2"), (bb, "BN2"), Black);
            t.wire((bb, "A18"), (bb, "BN15"), Black);
            t.part("scope-probe", 66.0, 9.0, 0, &[("channel", "1")]);
            t.part("scope-probe", 49.0, 15.0, 0, &[("channel", "2")]);
            t.note(
                0.0,
                23.5,
                26.0,
                5.0,
                "Press Run (F5), then click the button: every press toggles the LED. D2 uses the chip's own pull-up.",
            );
            t.p
        }
        3 => {
            let mut t = T::new("DC Motor");
            let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
            // control header facing the UNO
            let drv = t.part("sparkfun-motor-driver", 38.5, 5.5, 1, &[("chip", "L298N")]);
            let motor = t.part("dc-motor", 51.0, 6.0, 1, &[]);
            let sup = t.placed("dc-supply", 30.0, 22.0, 0, true, &[("volts", "9")]);
            t.wire_via(
                (uno, "D9"),
                (drv, "ENA"),
                Blue,
                &[(16.0, -3.0), (38.0, -3.0), (38.0, 5.0)],
            );
            t.wire_via(
                (uno, "D8"),
                (drv, "IN1"),
                Yellow,
                &[(17.0, -2.0), (37.0, -2.0), (37.0, 6.0)],
            );
            t.wire_via(
                (uno, "D7"),
                (drv, "IN2"),
                Green,
                &[(19.0, -1.0), (36.0, -1.0), (36.0, 7.0)],
            );
            t.wire((drv, "OUT1"), (motor, "1"), Red);
            t.wire_via(
                (drv, "OUT2"),
                (motor, "2"),
                Black,
                &[(50.5, 6.0), (50.5, 7.0)],
            );
            t.wire_via(
                (sup, "+"),
                (drv, "VM"),
                Red,
                &[(35.0, 26.8), (38.0, 26.8), (38.0, 12.0)],
            );
            t.wire_via(
                (sup, "-"),
                (drv, "GND"),
                Black,
                &[(32.0, 27.5), (39.0, 27.5), (39.0, 13.0)],
            );
            t.wire_via(
                (uno, "GND2"),
                (sup, "-"),
                Black,
                &[(14.0, 29.0), (32.0, 29.0)],
            );
            t.part("scope-probe", 16.0, 1.0, 0, &[("channel", "1")]);
            t.note(
                44.0,
                -8.0,
                28.0,
                5.0,
                "Press Run (F5). D8 and D7 (IN1, IN2) set the direction, PWM on D9 (ENA) the speed. CH1 shows the PWM.",
            );
            t.p
        }
        4 => {
            let mut t = T::new("Voltage Divider");
            let uno = t.part("arduino-uno-r4-wifi", 0.0, 0.0, 0, &[]);
            let (bx, by) = (34.0, 1.0);
            let bb = t.part("breadboard-830", bx, by, 0, &[]);
            // 10k from C10 to C14, 10k from D14 to D18
            t.part("resistor", bx + 12.0, by + 13.0, 0, &[("ohms", "10k")]);
            t.part("resistor", bx + 16.0, by + 12.0, 0, &[("ohms", "10k")]);
            t.wire_via(
                (uno, "D8"),
                (bb, "A10"),
                Yellow,
                &[(17.0, -0.5), (31.0, -0.5), (31.0, 23.0), (46.0, 23.0)],
            );
            t.wire_via(
                (uno, "GND"),
                (bb, "TN1"),
                Black,
                &[(11.0, -1.5), (38.0, -1.5)],
            );
            t.wire_via(
                (uno, "A0"),
                (bb, "A14"),
                Blue,
                &[(19.0, 24.5), (50.0, 24.5)],
            );
            t.wire((bb, "TN2"), (bb, "BN2"), Black);
            t.wire((bb, "A18"), (bb, "BN15"), Black);
            t.part("scope-probe", 46.0, 15.0, 0, &[("channel", "1")]);
            t.part("scope-probe", 50.0, 15.0, 0, &[("channel", "2")]);
            t.note(
                0.0,
                26.5,
                30.0,
                5.0,
                "Press Run (F5). CH1 is D8, a 5 V square wave; CH2 is the middle of the divider, 2.5 V. A0 reads it for the serial console.",
            );
            t.p
        }
        5 => {
            let mut t = T::new("OLED Display");
            let xiao = t.part("seeed-xiao-esp32s3", 0.0, 0.0, 0, &[]);
            let oled = t.part("adafruit-ssd1306", 16.0, 10.0, 0, &[]);
            t.wire_via(
                (xiao, "D4"),
                (oled, "SDA"),
                Blue,
                &[(5.0, -2.0), (23.0, -2.0)],
            );
            t.wire_via(
                (xiao, "D5"),
                (oled, "SCL"),
                Yellow,
                &[(6.0, -1.0), (22.0, -1.0)],
            );
            t.wire_via(
                (xiao, "3V3"),
                (oled, "VCC"),
                Red,
                &[(3.0, 8.0), (21.0, 8.0)],
            );
            t.wire_via(
                (xiao, "GND"),
                (oled, "GND"),
                Black,
                &[(2.0, 9.0), (20.0, 9.0)],
            );
            t.note(
                -4.0,
                13.0,
                17.0,
                5.0,
                "Press Run (F5). SDA is D4 and SCL is D5; the display answers at 0x3C.",
            );
            t.p
        }
        6 => {
            let mut t = T::new("Servo");
            let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
            let servo = t.part("servo-sg90", 34.0, 8.0, 0, &[]);
            t.wire_via(
                (uno, "D9"),
                (servo, "SIG"),
                Orange,
                &[(16.0, -1.0), (36.0, -1.0)],
            );
            t.wire_via(
                (uno, "5V"),
                (servo, "VCC"),
                Red,
                &[(13.0, 22.0), (35.0, 22.0)],
            );
            t.wire_via(
                (uno, "GND2"),
                (servo, "GND"),
                Black,
                &[(14.0, 21.0), (34.0, 21.0)],
            );
            t.part("scope-probe", 16.0, 1.0, 0, &[("channel", "1")]);
            t.note(
                34.0,
                -7.0,
                30.0,
                5.0,
                "In lowlvl-cli: #include <Servo.h>, servo.attach(9), sweep 0–180° in loop(); Ctrl+U flashes it here.",
            );
            t.p
        }
        7 => {
            let mut t = T::new("Button and LED");
            let nano = t.part("arduino-nano", 0.0, 0.0, 0, &[]);
            let btn = t.part("pushbutton", 9.0, -6.0, 0, &[]);
            let led = t.part("led", 0.0, 9.0, 0, &[("color", "green")]);
            let r = t.part("resistor", -6.0, 9.0, 0, &[("ohms", "330")]);
            t.wire((nano, "D2"), (btn, "2b"), Yellow);
            t.wire_via(
                (nano, "GND"),
                (btn, "1b"),
                Black,
                &[(12.0, -7.5), (11.0, -7.5)],
            );
            t.wire((nano, "D13"), (led, "anode"), Orange);
            t.wire((led, "cathode"), (r, "2"), Blue);
            t.wire_via(
                (r, "1"),
                (nano, "GND2"),
                Black,
                &[(-6.0, 13.5), (14.0, 13.5)],
            );
            t.note(
                18.0,
                -6.0,
                24.0,
                4.0,
                "pinMode(2, INPUT_PULLUP);\nif (!digitalRead(2)) toggle D13.",
            );
            t.p
        }
        8 => {
            let mut t = T::new("9 V Divider");
            // flipped so − is on the left and the two supply wires never cross
            let sup = t.placed("dc-supply", 0.0, 0.0, 0, true, &[("volts", "9")]);
            let r1 = t.part("resistor", 7.5, 7.5, 1, &[("ohms", "10k")]);
            let r2 = t.part("resistor", 7.5, 12.5, 1, &[("ohms", "4.7k")]);
            let probe = t.part("scope-probe", 13.0, 10.0, 0, &[("channel", "1")]);
            t.wire_via((sup, "+"), (r1, "1"), Red, &[(5.0, 5.5), (10.0, 5.5)]);
            t.wire((r1, "2"), (r2, "1"), Blue);
            t.wire_via((r2, "2"), (sup, "-"), Black, &[(10.0, 17.0), (2.0, 17.0)]);
            t.wire((probe, "tip"), (r1, "2"), Yellow);
            t.p
        }
        9 => {
            let mut t = T::new("I2C Sensors");
            let uno = t.part("arduino-uno-r4-wifi", 0.0, 0.0, 0, &[]);
            let oled = t.part("adafruit-ssd1306", 34.0, 0.0, 0, &[]);
            let bme = t.part("adafruit-bme280", 34.0, 14.0, 0, &[]);
            // the OLED's pins face up; the BME280 is fed through the gap above it
            for (uno_pin, dev, pin, color, bends) in [
                ("GND", oled, "GND", Black, &[(11.0, -1.0), (38.0, -1.0)][..]),
                ("SDA", oled, "SDA", Blue, &[(9.0, -2.0), (41.0, -2.0)]),
                ("SCL", oled, "SCL", Yellow, &[(8.0, -3.0), (40.0, -3.0)]),
                (
                    "5V",
                    oled,
                    "VCC",
                    Red,
                    &[(13.0, 22.0), (48.0, 22.0), (48.0, -1.0), (39.0, -1.0)],
                ),
                (
                    "SDA",
                    bme,
                    "SDI",
                    Blue,
                    &[(9.0, -2.0), (29.0, -2.0), (29.0, 10.5), (38.0, 10.5)],
                ),
                (
                    "SCL",
                    bme,
                    "SCK",
                    Yellow,
                    &[(8.0, -3.0), (28.0, -3.0), (28.0, 11.25), (37.0, 11.25)],
                ),
                (
                    "GND2",
                    bme,
                    "GND",
                    Black,
                    &[(14.0, 21.0), (30.0, 21.0), (30.0, 12.0), (36.0, 12.0)],
                ),
                (
                    "5V",
                    bme,
                    "VIN",
                    Red,
                    &[(13.0, 22.0), (31.0, 22.0), (31.0, 12.75), (35.0, 12.75)],
                ),
            ] {
                t.wire_via((uno, uno_pin), (dev, pin), color, bends);
            }
            t.p
        }
        _ => {
            let mut t = T::new("Stepper");
            let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
            let st = t.part("stepper-28byj48", 34.0, 6.0, 0, &[]);
            // the header faces down: four nested lanes around the motor's left side
            for (i, (pin, input, color)) in [
                ("D8", "IN4", Orange),
                ("D9", "IN3", Yellow),
                ("D10", "IN2", Purple),
                ("D11", "IN1", Blue),
            ]
            .into_iter()
            .enumerate()
            {
                let i = i as f32;
                t.wire_via(
                    (uno, pin),
                    (st, input),
                    color,
                    &[
                        (17.0 - i, -1.0 - i),
                        (29.0 + i, -1.0 - i),
                        (29.0 + i, 17.0 - i),
                        (37.0 - i, 17.0 - i),
                    ],
                );
            }
            t.wire_via((uno, "5V"), (st, "VCC"), Red, &[(13.0, 22.0), (39.0, 22.0)]);
            t.wire_via(
                (uno, "GND"),
                (st, "GND"),
                Black,
                &[(11.0, -5.0), (45.5, -5.0), (45.5, 14.5), (40.0, 14.5)],
            );
            t.note(
                0.0,
                24.0,
                34.0,
                5.0,
                "In lowlvl-cli: #include <Stepper.h>, Stepper motor(2048, 11, 9, 10, 8); then motor.step(2048) turns it once.",
            );
            t.p
        }
    }
}

/// The starter circuits of the guided lessons, by file name. The tests keep
/// `learn/circuits/*.lsim` equal to them.
#[cfg(test)]
pub fn lessons() -> Vec<(&'static str, Project)> {
    use WireColor::*;
    let (bx, by) = (34.0, 1.0);
    // an UNO beside a breadboard with its GND on both blue rails
    let bench = |name: &str| {
        let mut t = T::new(name);
        let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
        let bb = t.part("breadboard-830", bx, by, 0, &[]);
        t.wire_via(
            (uno, "GND"),
            (bb, "TN1"),
            Black,
            &[(11.0, -1.5), (38.0, -1.5)],
        );
        t.wire((bb, "TN2"), (bb, "BN2"), Black);
        (t, uno, bb)
    };
    // `pin` → column 13 → LED → column 14 → 220 Ω → column 18 → GND
    let led = |t: &mut T, uno: u32, bb: u32, (pin, x): (&str, f32), color: &str| {
        t.part("led", bx + 15.0, by + 8.0, 2, &[("color", color)]);
        t.part("resistor", bx + 16.0, by + 13.0, 0, &[("ohms", "220")]);
        t.wire_via(
            (uno, pin),
            (bb, "A13"),
            Yellow,
            &[(x, -0.5), (31.0, -0.5), (31.0, 23.0), (49.0, 23.0)],
        );
        t.wire((bb, "A18"), (bb, "BN15"), Black);
    };
    let button = |t: &mut T, uno: u32, bb: u32| {
        t.part("pushbutton", bx + 32.0, by + 5.0, 1, &[]);
        t.wire_via(
            (uno, "D2"),
            (bb, "J30"),
            Blue,
            &[(24.0, -2.5), (66.0, -2.5)],
        );
        t.wire((bb, "J32"), (bb, "TN26"), Black);
    };
    let mut out = Vec::new();

    let (mut t, uno, bb) = bench("Lesson 1.1 Blink");
    led(&mut t, uno, bb, ("D13", 12.0), "red");
    t.note(0.0, 25.0, 30.0, 5.0, "1. In lowlvl-cli, open the Blink example and press Ctrl+U.\n2. Watch D13 switch the LED on and off.");
    t.note(34.0, 25.0, 30.0, 5.0, "D13 = 5 V when HIGH, 0 V when LOW.\nR1 = 220 Ω keeps the LED near 12 mA. Its limit here is 30 mA.");
    out.push(("1-1-blink", t.p));

    let mut t = T::new("Lesson 1.2 Ohm's Law");
    let bb = t.part("breadboard-830", 0.0, 0.0, 0, &[]);
    let sup = t.placed("dc-supply", 13.0, 27.0, 2, true, &[("volts", "5")]);
    t.part("led", 15.0, 8.0, 2, &[("color", "red")]);
    t.part("resistor", 16.0, 13.0, 0, &[("ohms", "220")]);
    t.wire_via((sup, "+"), (bb, "A13"), Red, &[]);
    t.wire_via(
        (sup, "-"),
        (bb, "A14"),
        Black,
        &[(18.0, 25.0), (16.0, 25.0)],
    );
    t.note(22.0, 25.0, 32.0, 6.4, "No resistor in the path: the LED burns at once.\nFix: delete the black wire and draw a new one from the supply's - to hole A18. Then press Reset.");
    t.note(
        22.0,
        32.4,
        32.0,
        5.0,
        "R1 = 220 Ω, from column 14 to 18.\nI = (5 V - 1.8 V) / 230 Ω = 14 mA",
    );
    out.push(("1-2-ohms-law", t.p));

    let (mut t, uno, bb) = bench("Lesson 1.3 Button");
    led(&mut t, uno, bb, ("D13", 12.0), "green");
    button(&mut t, uno, bb);
    t.note(0.0, 25.0, 30.0, 6.4, "pinMode(2, INPUT_PULLUP);\nD2 reads HIGH while the button is open and LOW while you hold it.");
    t.note(34.0, 25.0, 32.0, 6.4, "Try plain INPUT: lowlvl-sim warns that D2 floats.\nWait about 20 ms after a change to skip the bounces.");
    out.push(("1-3-button", t.p));

    let (mut t, uno, bb) = bench("Lesson 1.4 SOS Beacon");
    led(&mut t, uno, bb, ("D13", 12.0), "red");
    button(&mut t, uno, bb);
    t.part("scope-probe", 49.0, 15.0, 0, &[("channel", "1")]);
    t.note(0.0, 25.0, 30.0, 6.4, "Goal: one press on D2 (INPUT_PULLUP) sends SOS on D13, without a fault.\nDot 200 ms, dash 600 ms.");
    t.note(
        34.0,
        25.0,
        32.0,
        6.4,
        "CH1 shows D13: three short, three long, three short pulses.\nR1 = 220 Ω protects the LED.",
    );
    out.push(("1-4-sos-beacon", t.p));

    let mut t = T::new("Lesson 2.1 Potentiometer");
    let uno = t.part("arduino-uno-r3", 0.0, 0.0, 0, &[]);
    let pot = t.part("potentiometer", 38.0, 8.0, 0, &[]);
    t.wire_via(
        (uno, "GND2"),
        (pot, "2"),
        Black,
        &[(14.0, 22.0), (30.0, 22.0), (30.0, 4.0), (40.0, 4.0)],
    );
    t.wire_via(
        (uno, "A0"),
        (pot, "W"),
        Yellow,
        &[(19.0, 23.0), (31.0, 23.0), (31.0, 5.0), (39.0, 5.0)],
    );
    t.wire_via(
        (uno, "5V"),
        (pot, "1"),
        Red,
        &[(13.0, 24.0), (32.0, 24.0), (32.0, 6.0), (38.0, 6.0)],
    );
    t.part("scope-probe", 39.0, 8.0, 0, &[("channel", "1")]);
    t.note(
        0.0,
        25.5,
        30.0,
        5.0,
        "analogRead(A0) turns 0-5 V into 0-1023.\nPrint it with Serial.println at 9600 baud.",
    );
    t.note(
        34.0,
        18.0,
        28.0,
        6.4,
        "10 kΩ between 5 V and GND. A0 reads the wiper.\nPress Run and drag the knob; CH1 follows.",
    );
    out.push(("2-1-potentiometer", t.p));

    let (mut t, uno, bb) = bench("Lesson 4.1 PWM");
    led(&mut t, uno, bb, ("D9", 16.0), "green");
    t.part("scope-probe", 49.0, 15.0, 0, &[("channel", "1")]);
    t.note(0.0, 25.0, 30.0, 6.4, "analogWrite(9, 64) = 64/255 = 25 % duty at 490 Hz.\nPredict the pulse width, then read it on the Logic Analyzer (key 5).");
    t.note(34.0, 25.0, 32.0, 5.0, "R1 = 220 Ω. The eye sees the average: 25 % duty looks dim.\nKeys 2 and 3 show the schematic and the PCB.");
    out.push(("4-1-pwm", t.p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use lowlvl_sim_core::part::catalog;
    use lowlvl_sim_core::project::Netlist;

    #[test]
    fn templates_reference_real_parts_and_pins() {
        let defs = catalog();
        let find = |id: &str| defs.iter().find(|d| d.id == id).cloned();
        for i in 0..EXAMPLES.len() {
            let p = build(i);
            for w in &p.wires {
                for end in [&w.a, &w.b] {
                    let placed = p.part(end.uid).unwrap();
                    let d = find(&placed.part).unwrap();
                    assert!(
                        d.pin(&end.pin).is_some(),
                        "template {i}: {} has no pin {}",
                        d.id,
                        end.pin
                    );
                }
            }
            Netlist::build(&p, &find);
        }
    }

    #[test]
    fn lesson_circuits_are_wired_as_their_notes_say() {
        use lowlvl_sim_core::project::body_rect;
        use lowlvl_sim_core::sim::Sim;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/circuits");
        let defs = catalog();
        let find = |id: &str| defs.iter().find(|d| d.id == id).cloned();
        for (name, p) in lessons() {
            let file = dir.join(format!("{name}.lsim"));
            // LOWLVL_UPDATE_LESSONS=1 cargo test -p lowlvl-sim lesson_circuits
            if std::env::var_os("LOWLVL_UPDATE_LESSONS").is_some() {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&file, p.to_json()).unwrap();
            }
            let saved = std::fs::read_to_string(&file).expect(name);
            assert_eq!(
                Project::parse(&saved).unwrap(),
                p,
                "{name}: update the file"
            );
            for w in &p.wires {
                for end in [&w.a, &w.b] {
                    let d = find(&p.part(end.uid).unwrap().part).unwrap();
                    assert!(d.pin(&end.pin).is_some(), "{name}: {} {}", d.id, end.pin);
                }
            }
            let mut fonts = crate::gfx::Fonts::new();
            for n in &p.notes {
                for q in &p.parts {
                    let r = body_rect(q, &find(&q.part).unwrap());
                    let apart = r.2 <= n.x || r.0 >= n.x + n.w || r.3 <= n.y || r.1 >= n.y + n.h;
                    assert!(apart, "{name}: a note covers {}", q.part);
                }
                // as `draw_note` wraps it: no line is cut off
                let mut pix = tiny_skia::Pixmap::new(8, 8).unwrap();
                let mut g = crate::gfx::Gfx::new(pix.as_mut(), &mut fonts, 1.0, true);
                let lines = g.wrap_text_to_px(&n.text, 1.0, n.w - 1.2).len();
                assert!(lines as f32 * 1.4 + 0.6 <= n.h + 0.01, "{name}: {}", n.text);
            }
            // only the lesson about burning an LED burns one
            let mut sim = Sim::new(defs.clone());
            sim.set_project(p.clone());
            let burnt = sim
                .faults
                .iter()
                .any(|f| f.message.starts_with("Burnt LED"));
            assert_eq!(burnt, name == "1-2-ohms-law", "{name}: {:?}", sim.faults);
            assert_eq!(sim.faults.len(), usize::from(burnt), "{:?}", sim.faults);
            if burnt {
                let mut fixed = p.clone();
                for w in &mut fixed.wires {
                    if w.b.pin == "A14" {
                        w.b.pin = "A18".into();
                    }
                }
                sim.set_project(fixed);
                sim.reset();
                assert!(sim.faults.is_empty(), "{:?}", sim.faults);
                let led = p.parts.iter().find(|q| q.part == "led").unwrap().uid;
                let amps = sim.states[&led].amps;
                assert!((amps - 0.014).abs() < 0.001, "{amps}");
            }
        }
    }

    #[test]
    fn blink_led_sits_in_the_right_holes() {
        let defs = catalog();
        let find = |id: &str| defs.iter().find(|d| d.id == id).cloned();
        let p = build(0);
        let n = Netlist::build(&p, &find);
        let (uno, bb, led, r) = (1, 2, 3, 4);
        assert_eq!(n.net(led, "anode"), n.net(bb, "E13"));
        assert_eq!(n.net(led, "cathode"), n.net(bb, "E14"));
        assert_eq!(n.net(r, "1"), n.net(bb, "C14"));
        assert_eq!(n.net(r, "2"), n.net(uno, "GND"));
        assert_eq!(n.net(uno, "D13"), n.net(led, "anode"));
    }
}
