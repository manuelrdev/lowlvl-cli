// SPDX-License-Identifier: Apache-2.0
use super::*;
use crate::part::catalog;
use crate::project::{Wire, WireColor};
use std::collections::BTreeMap;

struct Bench {
    sim: Sim,
    project: Project,
}

impl Bench {
    fn new() -> Self {
        Self {
            sim: Sim::new(catalog()),
            project: Project::default(),
        }
    }

    /// Place a part far from the others so nothing snaps by accident.
    fn add(&mut self, part: &str, props: &[(&str, &str)]) -> u32 {
        let uid = self.project.uid();
        self.project.parts.push(Placed {
            uid,
            part: part.into(),
            x: uid as f32 * 100.0,
            y: 0.0,
            rot: 0,
            flip: false,
            locked: false,
            props: props
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
        });
        uid
    }

    fn wire(&mut self, a: (u32, &str), b: (u32, &str)) {
        let uid = self.project.uid();
        self.project.wires.push(Wire {
            uid,
            a: PinRef {
                uid: a.0,
                pin: a.1.into(),
            },
            b: PinRef {
                uid: b.0,
                pin: b.1.into(),
            },
            bends: vec![],
            color: WireColor::Blue,
        });
    }

    fn commit(&mut self) {
        self.sim.set_project(self.project.clone());
    }

    fn blink(&mut self) {
        let img =
            crate::avr::load::parse_hex(include_str!("../../testdata/blink-serial.hex")).unwrap();
        self.sim.load(Firmware::Image(img)).unwrap();
    }

    fn net_v(&self, uid: u32, pin: &str) -> f32 {
        self.sim.net_volts[self.sim.netlist.net(uid, pin).unwrap()]
    }
}

#[test]
fn firmware_blinks_an_led_through_a_resistor() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let led = b.add("led", &[]);
    let r = b.add("resistor", &[("ohms", "220")]);
    b.wire((uno, "D13"), (led, "anode"));
    b.wire((led, "cathode"), (r, "1"));
    b.wire((r, "2"), (uno, "GND"));
    b.commit();
    b.blink();
    let mut lit = 0;
    let mut dark = 0;
    for _ in 0..60 {
        b.sim.advance(0.01);
        let glow = b.sim.states[&led].glow[0];
        if glow > 0.5 {
            lit += 1;
            // (5 V - 1.8 V) / (220 + 25 + 10) Ω ≈ 12.5 mA
            let amps = b.sim.states[&led].amps;
            assert!((amps - 0.0125).abs() < 0.001, "{amps}");
        } else if glow < 0.01 {
            dark += 1;
        }
    }
    assert!(lit > 15 && dark > 15, "lit {lit} dark {dark}");
    assert!(b.sim.faults.is_empty(), "{:?}", b.sim.faults);
    let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
    assert!(text.contains("lowlvl-sim ready"), "{text}");
}

#[test]
fn led_without_resistor_burns_out() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let led = b.add("led", &[]);
    b.wire((uno, "5V"), (led, "anode"));
    b.wire((led, "cathode"), (uno, "GND"));
    b.commit();
    assert!(
        b.sim
            .faults
            .iter()
            .any(|f| f.message.contains("burned out")),
        "{:?}",
        b.sim.faults
    );
    assert!(b.sim.states[&led].burnt);
    // stays burnt after another solve
    b.sim.solve();
    assert!(b.sim.states[&led].burnt);
    b.sim.reset();
    // …and the reset LED burns again, because the circuit is still wrong
    assert!(b.sim.states[&led].burnt);
}

#[test]
fn shorting_5v_to_gnd_is_reported() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    b.wire((uno, "5V"), (uno, "GND"));
    b.commit();
    assert!(
        b.sim
            .faults
            .iter()
            .any(|f| f.severe && f.message.contains("short circuit")),
        "{:?}",
        b.sim.faults
    );
    // removing the wire clears it
    b.project.wires.clear();
    b.commit();
    assert!(b.sim.faults.is_empty(), "{:?}", b.sim.faults);
}

#[test]
fn potentiometer_divider_reaches_the_adc() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let pot = b.add("potentiometer", &[("position", "0.25")]);
    b.wire((pot, "1"), (uno, "5V"));
    b.wire((pot, "2"), (uno, "GND"));
    b.wire((pot, "W"), (uno, "A0"));
    b.commit();
    // wiper at 25 % from pin 1 (5 V): 3.75 V
    assert!(
        (b.net_v(pot, "W") - 3.75).abs() < 0.01,
        "{}",
        b.net_v(pot, "W")
    );
    b.blink();
    b.sim.advance(0.25);
    let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
    assert!(text.contains("a0 767") || text.contains("a0 768"), "{text}");
}

#[test]
fn pwm_led_brightness_follows_duty() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let led = b.add("led", &[]);
    let r = b.add("resistor", &[("ohms", "220")]);
    b.wire((uno, "D9"), (r, "1"));
    b.wire((r, "2"), (led, "anode"));
    b.wire((led, "cathode"), (uno, "GND"));
    b.commit();
    b.blink();
    b.sim.advance(0.3);
    // analogWrite(9, 128): about half the 12.5 mA of a steady HIGH
    let amps = b.sim.states[&led].amps;
    assert!((amps - 0.0125 * 128.0 / 255.0).abs() < 0.001, "{amps}");
}

#[test]
fn rc_circuit_charges_over_time() {
    let mut b = Bench::new();
    let sup = b.add("dc-supply", &[("volts", "5")]);
    let r = b.add("resistor", &[("ohms", "1k")]);
    let c = b.add("capacitor", &[("farads", "0.0001")]);
    b.wire((sup, "+"), (r, "1"));
    b.wire((r, "2"), (c, "1"));
    b.wire((c, "2"), (sup, "-"));
    b.commit();
    b.sim.running = true;
    b.sim.advance(0.1);
    let v = b.net_v(c, "1");
    assert!((v - 3.16).abs() < 0.08, "{v}");
}

#[test]
fn button_with_pullup_reads_low_when_pressed() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let btn = b.add("pushbutton", &[]);
    let r = b.add("resistor", &[("ohms", "10k")]);
    b.wire((btn, "1a"), (uno, "D2"));
    b.wire((btn, "1b"), (r, "1"));
    b.wire((r, "2"), (uno, "5V"));
    b.wire((btn, "2a"), (uno, "GND"));
    b.commit();
    assert!((b.net_v(btn, "1a") - 5.0).abs() < 0.01);
    b.sim.press(btn, true);
    assert!(b.net_v(btn, "1a") < 0.01);
    b.sim.press(btn, false);
    assert!((b.net_v(btn, "1a") - 5.0).abs() < 0.01);
}

#[test]
fn probes_sample_their_nets() {
    let mut b = Bench::new();
    let sup = b.add("dc-supply", &[("volts", "3.3")]);
    let probe = b.add("scope-probe", &[("channel", "2")]);
    b.wire((probe, "tip"), (sup, "+"));
    b.commit();
    let v = b.sim.probe_values();
    assert_eq!(v[0], None);
    assert!((v[1].unwrap() - 3.3).abs() < 1e-3, "{v:?}");
}

/// Needs a host C++ compiler; skipped (with a note) when there is none.
#[test]
fn virtual_hal_sketch_runs_on_a_xiao() {
    if crate::hal::find_compiler().is_none() {
        eprintln!("skipped: no host C++ compiler");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new();
    let xiao = b.add("seeed-xiao-esp32c6", &[]);
    let led = b.add("led", &[]);
    let r = b.add("resistor", &[("ohms", "100")]);
    let servo = b.add("servo-sg90", &[]);
    let pot = b.add("potentiometer", &[("position", "0.5")]);
    b.wire((xiao, "D0"), (r, "1"));
    b.wire((r, "2"), (led, "anode"));
    b.wire((led, "cathode"), (xiao, "GND"));
    b.wire((xiao, "D1"), (servo, "SIG"));
    b.wire((pot, "1"), (xiao, "3V3"));
    b.wire((pot, "2"), (xiao, "GND"));
    b.wire((pot, "W"), (xiao, "D2"));
    b.commit();
    let sketch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/halsketch");
    let mcu = b
        .sim
        .def("seeed-xiao-esp32c6")
        .unwrap()
        .mcu
        .clone()
        .unwrap();
    let (exe, log) = crate::hal::build(&sketch, dir.path(), &mcu).unwrap_or_else(|e| panic!("{e}"));
    assert!(exe.is_file(), "{log}");
    b.sim.load(Firmware::Native(exe)).unwrap();
    let mut lit = false;
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(20) {
        b.sim.advance(0.01);
        lit |= b.sim.states[&led].glow[0] > 0.5;
        let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
        if text.contains("tick 4") {
            break;
        }
        if text.contains("tick 2") && !text.contains("echo") {
            b.sim.serial_input(b"z");
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
    assert!(
        text.starts_with("hal ready\r\n"),
        "{text:?} {:?}",
        b.sim.faults
    );
    assert!(text.contains("tick 4"), "{text:?}");
    // A2 is D2 on a XIAO (a0 = 0): half of 3.3 V on a 3.3 V board = 512
    assert!(
        text.contains("a2 511") || text.contains("a2 512"),
        "{text:?}"
    );
    assert!(text.contains("bme nack"), "{text:?}");
    assert!(text.contains("echo z"), "{text:?}");
    assert!(lit, "LED never lit");
    assert!(
        (b.sim.states[&servo].angle - 90.0).abs() < 0.5,
        "{}",
        b.sim.states[&servo].angle
    );
    assert!(b.sim.faults.is_empty(), "{:?}", b.sim.faults);
}

#[test]
fn virtual_hal_drives_lcd_and_neopixels() {
    if crate::hal::find_compiler().is_none() {
        eprintln!("skipped: no host C++ compiler");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new();
    let xiao = b.add("seeed-xiao-rp2040", &[]);
    let lcd = b.add("lcd-1602", &[]);
    let px = b.add("adafruit-neopixel-8", &[]);
    for (pin, lcd_pin) in [
        ("D2", "RS"),
        ("D3", "E"),
        ("D4", "D4"),
        ("D5", "D5"),
        ("D6", "D6"),
        ("D7", "D7"),
    ] {
        b.wire((xiao, pin), (lcd, lcd_pin));
    }
    b.wire((xiao, "D8"), (px, "DIN"));
    b.commit();
    let sketch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/halshow");
    let mcu = b.sim.def("seeed-xiao-rp2040").unwrap().mcu.clone().unwrap();
    let (exe, _) = crate::hal::build(&sketch, dir.path(), &mcu).unwrap_or_else(|e| panic!("{e}"));
    b.sim.load(Firmware::Native(exe)).unwrap();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(20) {
        b.sim.advance(0.01);
        if b.sim.states[&px].pixels.len() == 8
            && b.sim.states[&lcd]
                .lcd
                .as_ref()
                .is_some_and(|l| l[1].starts_with("42"))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let lines = b.sim.states[&lcd].lcd.clone().unwrap_or_default();
    assert_eq!(lines[0], "Hello lowlvl    ", "{:?}", b.sim.faults);
    assert_eq!(lines[1], "42              ");
    let p = &b.sim.states[&px].pixels;
    assert_eq!(p[0], [255, 0, 0]);
    assert_eq!(p[7], [0, 0, 255]);
}
