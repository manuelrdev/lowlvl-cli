// SPDX-License-Identifier: Apache-2.0
//! File → Starter Templates: ready-wired circuits.

use lowlvl_sim_core::project::{PinRef, Placed, Project, Wire, WireColor};

/// The demo firmware the Blink template runs right away (Blink + USART for
/// the ATmega328P, built from `lowlvl-sim-core/testdata/blink-serial.ino`).
pub const BLINK_HEX: &str = include_str!("../../lowlvl-sim-core/testdata/blink-serial.hex");

pub const NAMES: [&str; 8] = [
    "Blink — UNO R3, LED, 220 Ω and two scope probes",
    "Servo Sweep — UNO R3 and an SG90 on D9",
    "Button Toggle — Arduino Nano, button and LED",
    "Divider Probe — 9 V supply, 10k / 4.7k and CH1",
    "Motor H-Bridge — UNO R3, L298N and a DC motor",
    "I2C OLED + BME280 — UNO R4 WiFi",
    "Stepper + ULN2003 — UNO R3",
    "Potentiometer → Servo — Seeed XIAO ESP32-C6",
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

/// Build template `i`; the bool says whether to load the Blink demo firmware.
/// Wires run orthogonally around the boards' silkscreen, and wires of different
/// nets never run on top of each other.
pub fn build(i: usize) -> (Project, bool) {
    use WireColor::*;
    match i {
        0 => {
            let mut t = T::new("blink");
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
            // CH1 on D9 (the demo's PWM), CH2 on the LED's D13 strip
            t.part("scope-probe", 16.0, 1.0, 0, &[("channel", "1")]);
            t.part("scope-probe", 49.0, 15.0, 0, &[("channel", "2")]);
            t.note(0.0, 23.5, 26.0, 5.0, "Demo firmware is running (F5 pauses).\nWrite your own sketch in lowlvl-cli and press Ctrl+U to flash it here.");
            let _ = (led, r);
            (t.p, true)
        }
        1 => {
            let mut t = T::new("servo-sweep");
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
            (t.p, false)
        }
        2 => {
            let mut t = T::new("button-toggle");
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
            (t.p, false)
        }
        3 => {
            let mut t = T::new("divider-probe");
            // flipped so − is on the left and the two supply wires never cross
            let sup = t.placed("dc-supply", 0.0, 0.0, 0, true, &[("volts", "9")]);
            let r1 = t.part("resistor", 7.5, 7.5, 1, &[("ohms", "10k")]);
            let r2 = t.part("resistor", 7.5, 12.5, 1, &[("ohms", "4.7k")]);
            let probe = t.part("scope-probe", 13.0, 10.0, 0, &[("channel", "1")]);
            t.wire_via((sup, "+"), (r1, "1"), Red, &[(5.0, 5.5), (10.0, 5.5)]);
            t.wire((r1, "2"), (r2, "1"), Blue);
            t.wire_via((r2, "2"), (sup, "-"), Black, &[(10.0, 17.0), (2.0, 17.0)]);
            t.wire((probe, "tip"), (r1, "2"), Yellow);
            (t.p, false)
        }
        4 => {
            let mut t = T::new("motor-h-bridge");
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
            t.note(
                44.0,
                -8.0,
                28.0,
                5.0,
                "IN1/IN2 set the direction, PWM on ENA (D9) the speed. Write it in lowlvl-cli and press Ctrl+U.",
            );
            (t.p, false)
        }
        5 => {
            let mut t = T::new("i2c-sensors");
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
            (t.p, false)
        }
        6 => {
            let mut t = T::new("stepper");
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
            (t.p, false)
        }
        _ => {
            let mut t = T::new("pot-servo");
            let xiao = t.part("seeed-xiao-esp32c6", 0.0, 0.0, 0, &[]);
            let pot = t.part("potentiometer", 12.0, 12.0, 0, &[]);
            let servo = t.part("servo-sg90", 24.0, 12.0, 0, &[]);
            t.wire_via((xiao, "3V3"), (pot, "1"), Red, &[(3.0, 8.0), (12.0, 8.0)]);
            t.wire_via((xiao, "GND"), (pot, "2"), Black, &[(2.0, 9.0), (14.0, 9.0)]);
            t.wire_via(
                (xiao, "D2"),
                (pot, "W"),
                Yellow,
                &[(3.0, -2.0), (13.0, -2.0)],
            );
            t.wire_via(
                (xiao, "D3"),
                (servo, "SIG"),
                Orange,
                &[(4.0, -1.0), (26.0, -1.0)],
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
            t.note(
                30.0,
                0.0,
                24.0,
                4.0,
                "servo.write(map(analogRead(A2), 0, 1023, 0, 180));",
            );
            (t.p, false)
        }
    }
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
        for i in 0..NAMES.len() {
            let (p, _) = build(i);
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
    fn blink_led_sits_in_the_right_holes() {
        let defs = catalog();
        let find = |id: &str| defs.iter().find(|d| d.id == id).cloned();
        let (p, demo) = build(0);
        assert!(demo);
        let n = Netlist::build(&p, &find);
        let (uno, bb, led, r) = (1, 2, 3, 4);
        assert_eq!(n.net(led, "anode"), n.net(bb, "E13"));
        assert_eq!(n.net(led, "cathode"), n.net(bb, "E14"));
        assert_eq!(n.net(r, "1"), n.net(bb, "C14"));
        assert_eq!(n.net(r, "2"), n.net(uno, "GND"));
        assert_eq!(n.net(uno, "D13"), n.net(led, "anode"));
    }
}
