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
            ..Default::default()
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
            .any(|f| f.message.starts_with("Burnt LED (")
                && f.message.ends_with("mA > 30 mA max)")
                && f.fix.contains("220 Ω–330 Ω")),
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
            .any(|f| f.severe && f.message.contains("Short circuit")),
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
    let servo = b.add("servo-sg90", &[("min_us", "1000"), ("max_us", "2000")]);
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

/// Flash a hand-assembled ATmega328P program.
fn flash(b: &mut Bench, words: &[u16]) {
    let img = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    b.sim.load(Firmware::Image(img)).unwrap();
}

fn avr(b: &mut Bench) -> &mut Atmega328p {
    match &mut b.sim.engine {
        Engine::Avr { cpu, .. } => cpu,
        _ => panic!("no AVR core"),
    }
}

/// 5 V → 1 kΩ → 100 µF → GND, plus a button on a net of its own.
fn rc_bench() -> (Bench, u32, u32) {
    let mut b = Bench::new();
    let sup = b.add("dc-supply", &[("volts", "5")]);
    let btn = b.add("pushbutton", &[]);
    let r = b.add("resistor", &[("ohms", "1k")]);
    let c = b.add("capacitor", &[("farads", "0.0001")]);
    b.wire((sup, "+"), (r, "1"));
    b.wire((r, "2"), (c, "1"));
    b.wire((c, "2"), (sup, "-"));
    b.wire((btn, "1a"), (sup, "+"));
    b.commit();
    b.sim.running = true;
    (b, btn, c)
}

#[test]
fn capacitors_keep_their_charge_through_presses_edits_and_pauses() {
    let (mut b, btn, c) = rc_bench();
    b.sim.advance(0.1);
    let v = b.net_v(c, "1");
    assert!((3.0..3.3).contains(&v), "{v}");
    b.sim.press(btn, true);
    assert!((b.net_v(c, "1") - v).abs() < 0.02, "{}", b.net_v(c, "1"));
    b.sim.advance(0.001);
    assert!((b.net_v(c, "1") - v).abs() < 0.05, "{}", b.net_v(c, "1"));
    // an edit elsewhere while paused
    b.sim.running = false;
    let v = b.net_v(c, "1");
    b.add("led", &[]);
    b.commit();
    assert!((b.net_v(c, "1") - v).abs() < 0.02, "{}", b.net_v(c, "1"));
    // power-on reset empties it
    b.sim.reset();
    b.sim.running = true;
    b.sim.advance(0.001);
    assert!(b.net_v(c, "1") < 0.1, "{}", b.net_v(c, "1"));
}

#[test]
fn pwm_through_an_rc_filter_settles_at_the_average() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let r = b.add("resistor", &[("ohms", "1k")]);
    let c = b.add("capacitor", &[("farads", "0.00001")]);
    b.wire((uno, "D9"), (r, "1"));
    b.wire((r, "2"), (c, "1"));
    b.wire((c, "2"), (uno, "GND"));
    b.commit();
    b.blink();
    // the sketch calls analogWrite() after 200 ms
    b.sim.advance(0.25);
    b.sim.advance(0.1);
    // analogWrite(9, 128)
    let v = b.net_v(c, "1");
    assert!((v - 5.0 * 128.0 / 255.0).abs() < 0.05, "{v}");
}

#[test]
fn a_new_pwm_duty_reaches_the_circuit() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let r = b.add("resistor", &[("ohms", "10k")]);
    b.wire((uno, "D9"), (r, "1"));
    b.wire((r, "2"), (uno, "GND"));
    b.commit();
    // D9 output, 8-bit phase-correct PWM on OC1A, then loop for ever
    flash(
        &mut b,
        &[
            0x9A21, // sbi DDRB,1
            0xE801, 0x9300, 0x0080, // TCCR1A = 0x81
            0xE003, 0x9300, 0x0081, // TCCR1B = 3
            0xE303, 0x9300, 0x0088, // OCR1AL = 0x33 (20 %)
            0xCFFF,
        ],
    );
    b.sim.advance(0.01);
    assert!((b.net_v(r, "1") - 1.0).abs() < 0.02, "{}", b.net_v(r, "1"));
    avr(&mut b).write(0x88, 0xCC);
    b.sim.advance(0.01);
    assert!((b.net_v(r, "1") - 4.0).abs() < 0.02, "{}", b.net_v(r, "1"));
}

#[test]
fn a_pin_read_sees_what_the_sketch_just_changed() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    b.wire((uno, "D8"), (uno, "D2"));
    b.commit();
    flash(
        &mut b,
        &[
            0x9A20, // sbi DDRB,0   (D8 output)
            0x9A25, // sbi DDRB,5   (D13 output)
            0x9A28, // sbi PORTB,0  (D8 high)
            0x994A, // sbic PIND,2  (D2 follows it at once)
            0x9A2D, // sbi PORTB,5
            0xCFFF,
        ],
    );
    b.sim.advance(0.001);
    assert!(b.net_v(uno, "D13") > 4.9, "{}", b.net_v(uno, "D13"));
    // the pull-up alone lifts a pin with an open button on it
    let btn = b.add("pushbutton", &[]);
    b.wire((btn, "1a"), (uno, "D3"));
    b.commit();
    flash(
        &mut b,
        &[
            0x9A25, // sbi DDRB,5
            0x9A5B, // sbi PORTD,3  (pull-up on D3)
            0x994B, // sbic PIND,3
            0x9A2D, // sbi PORTB,5
            0xCFFF,
        ],
    );
    b.sim.advance(0.001);
    assert!(b.net_v(uno, "D13") > 4.9, "{}", b.net_v(uno, "D13"));
}

#[test]
fn nano_a7_reads_its_voltage() {
    let mut b = Bench::new();
    let nano = b.add("arduino-nano", &[]);
    b.wire((nano, "A7"), (nano, "3V3"));
    b.commit();
    b.blink();
    b.sim.advance(0.001);
    assert!((avr(&mut b).analog[7] - 3.3).abs() < 0.01);
}

#[test]
fn the_scope_shows_fast_software_toggling() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let probe = b.add("scope-probe", &[]);
    b.wire((probe, "tip"), (uno, "D13"));
    b.commit();
    flash(
        &mut b,
        &[
            0x9A25, // sbi DDRB,5
            0x9A1D, // sbi PINB,5  (toggle)
            0xE003, // ldi r16,3
            0xEF1F, // ldi r17,255
            0x951A, 0xF7F1, // dec r17 ; brne .-2
            0x950A, 0xF7D9, // dec r16 ; brne .-10
            0xCFF8, // rjmp .-16
        ],
    );
    b.sim.advance(0.02);
    let levels: Vec<bool> = b
        .sim
        .take_probes()
        .iter()
        .filter_map(|s| s.volts[0])
        .map(|v| v > 2.5)
        .collect();
    let flips = levels.windows(2).filter(|w| w[0] != w[1]).count();
    // one toggle every ~2308 cycles = 144 µs
    assert!((130..=145).contains(&flips), "{flips} of {}", levels.len());
}

#[test]
fn editing_a_sensor_reaches_the_running_firmware() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    b.commit();
    b.blink();
    assert!(avr(&mut b).i2c().is_empty());
    // a sensor wired up while the sketch runs
    let bme = b.add("adafruit-bme280", &[]);
    b.wire((bme, "SDI"), (uno, "A4"));
    b.wire((bme, "SCK"), (uno, "A5"));
    b.commit();
    let regs = |b: &mut Bench| {
        avr(b).i2c()[0]
            .as_any()
            .downcast_ref::<devices::RegisterDevice>()
            .unwrap()
            .regs
            .clone()
    };
    let before = regs(&mut b);
    let mut bus = avr(&mut b).set_i2c(Vec::new());
    bus[0].start(false);
    bus[0].write(0xF4);
    bus[0].write(0x27);
    avr(&mut b).set_i2c(bus);
    b.project.parts[1]
        .props
        .insert("temp_c".into(), "80".into());
    b.commit();
    let after = regs(&mut b);
    assert_ne!(before[0xFA..=0xFC], after[0xFA..=0xFC], "temperature");
    assert_eq!(after[0xF4], 0x27, "the sketch's configuration is kept");
    b.project.wires.pop();
    b.commit();
    assert!(avr(&mut b).i2c().is_empty(), "unplugged");
}

#[test]
fn motor_driver_follows_its_supply_and_input_pwm() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let sup = b.add("dc-supply", &[("volts", "9")]);
    let drv = b.add("sparkfun-motor-driver", &[]);
    let m = b.add("dc-motor", &[]);
    b.wire((sup, "+"), (drv, "VM"));
    b.wire((sup, "-"), (drv, "GND"));
    b.wire((uno, "GND"), (sup, "-"));
    b.wire((uno, "5V"), (drv, "IN1"));
    b.wire((drv, "OUT1"), (m, "1"));
    b.wire((drv, "OUT2"), (m, "2"));
    b.commit();
    // 9 V behind 1 Ω + 10 Ω + 1 Ω, on the very first solution
    let full = 9.0 * 10.0 / 12.0 * 1500.0;
    let rpm = b.sim.states[&m].rpm;
    assert!((rpm - full).abs() < 20.0, "{rpm} vs {full}");
    // speed set by PWM on the direction input
    b.project.wires[3].a.pin = "D9".into();
    b.commit();
    b.blink();
    b.sim.advance(0.25);
    let rpm = b.sim.states[&m].rpm;
    assert!((rpm - full * 128.0 / 255.0).abs() < 60.0, "{rpm}");
}

#[test]
fn a_part_out_of_the_circuit_carries_no_current() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let btn = b.add("pushbutton", &[]);
    let led = b.add("led", &[]);
    let r = b.add("resistor", &[("ohms", "220")]);
    b.wire((uno, "5V"), (btn, "1a"));
    b.wire((btn, "2a"), (led, "anode"));
    b.wire((led, "cathode"), (r, "1"));
    b.wire((r, "2"), (uno, "GND"));
    b.commit();
    b.sim.press(btn, true);
    assert!(b.sim.states[&btn].amps > 0.01);
    assert!(b.sim.states[&led].glow[0] > 0.5);
    b.sim.press(btn, false);
    assert_eq!(b.sim.states[&btn].amps, 0.0);
    assert!(b.sim.states[&led].glow[0] < 0.01);
    // burned out while paused: dark, and the current is gone at once
    b.project.parts[3].props.insert("ohms".into(), "1".into());
    b.commit();
    b.sim.press(btn, true);
    let st = &b.sim.states[&led];
    assert!(st.burnt && st.glow[0] == 0.0 && st.amps == 0.0, "{st:?}");
}

#[test]
fn led_forward_voltage_follows_the_color() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let blue = b.add("led", &[("color", "blue")]);
    let own = b.add("led", &[("color", "blue"), ("vf", "2.5")]);
    for led in [blue, own] {
        let r = b.add("resistor", &[("ohms", "1k")]);
        b.wire((uno, "5V"), (r, "1"));
        b.wire((r, "2"), (led, "anode"));
        b.wire((led, "cathode"), (uno, "GND"));
    }
    b.commit();
    assert!((b.net_v(blue, "anode") - 3.02).abs() < 0.01);
    assert!((b.net_v(own, "anode") - 2.525).abs() < 0.01);
}

#[test]
fn a_firmware_fault_stops_time() {
    let mut b = Bench::new();
    b.add("arduino-uno-r3", &[]);
    b.commit();
    flash(&mut b, &[0x0001]);
    b.sim.advance(0.1);
    assert!(!b.sim.running);
    assert!(b.sim.time < 0.002, "{}", b.sim.time);
}

/// The parts of the Arduino API whose behaviour depends on the simulator.
#[test]
fn virtual_hal_reads_tones_and_resets() {
    if crate::hal::find_compiler().is_none() {
        eprintln!("skipped: no host C++ compiler");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new();
    let xiao = b.add("seeed-xiao-rp2040", &[]);
    let btn = b.add("pushbutton", &[]);
    let buzzer = b.add("piezo-buzzer", &[]);
    let sonar = b.add("hc-sr04", &[("distance_cm", "100")]);
    b.wire((xiao, "D1"), (btn, "1a"));
    b.wire((btn, "2a"), (xiao, "GND"));
    b.wire((xiao, "D2"), (buzzer, "+"));
    b.wire((buzzer, "-"), (xiao, "GND"));
    b.wire((xiao, "D3"), (sonar, "ECHO"));
    b.commit();
    let sketch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/halapi");
    let mcu = b.sim.def("seeed-xiao-rp2040").unwrap().mcu.clone().unwrap();
    let (exe, _) = crate::hal::build(&sketch, dir.path(), &mcu).unwrap_or_else(|e| panic!("{e}"));
    b.sim.load(Firmware::Native(exe)).unwrap();
    // run until the sketch has printed `text`; the tones heard on the way
    let run_to = |b: &mut Bench, text: &str| {
        let start = std::time::Instant::now();
        let mut heard = Vec::new();
        while !String::from_utf8_lossy(&b.sim.serial_log).contains(text) {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(20),
                "no {text:?} in {:?} {:?}",
                String::from_utf8_lossy(&b.sim.serial_log),
                b.sim.faults
            );
            b.sim.advance(0.005);
            heard.push(b.sim.states[&buzzer].hz);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        heard
    };
    // a prompt without a newline is visible while the sketch waits
    run_to(&mut b, "name? ");
    let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
    assert!(!text.contains("done"), "{text}");
    let heard = run_to(&mut b, "done");
    let text = String::from_utf8_lossy(&b.sim.serial_log).to_string();
    // an open button on INPUT_PULLUP, read right after pinMode()
    assert!(text.contains("open 1"), "{text}");
    // a jumper from D4 to nothing: the echo takes 5800 µs, more than 1000
    assert!(text.contains("echo 5800 0"), "{text}");
    assert!(text.contains("cut ab"), "{text}");
    // tone(2, 440, 100) ends by itself
    assert!(heard.contains(&Some(440.0)), "{heard:?}");
    assert_eq!(heard.last(), Some(&None), "{heard:?}");
    // a long line typed into the serial monitor arrives whole
    b.sim.serial_input(&[b'x'; 10_000]);
    b.sim.serial_input(b"\n");
    run_to(&mut b, "got 10000");
    // resetting a paused board leaves it paused
    b.sim.running = false;
    b.sim.reset();
    assert!(!b.sim.running && b.sim.has_firmware());
}

#[test]
fn a_second_board_leaves_the_firmware_where_it_is() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    b.commit();
    b.blink();
    let nano = b.add("arduino-nano", &[]);
    b.commit();
    // raising a part moves it to the end of the list
    b.project.parts.reverse();
    b.commit();
    let active = |b: &Bench| b.sim.active_board().map(|(p, _)| p.uid);
    assert_eq!(active(&b), Some(uno));
    assert!(matches!(b.sim.engine, Engine::Avr { .. }));
    b.sim.set_active(uno);
    assert!(matches!(b.sim.engine, Engine::Avr { .. }));
    // choosing the other board does not run this one's firmware on it
    b.sim.set_active(nano);
    assert_eq!(active(&b), Some(nano));
    assert!(matches!(b.sim.engine, Engine::Idle));
    // removing it falls back to the first
    b.project.parts.retain(|p| p.uid != nano);
    b.commit();
    assert_eq!(active(&b), Some(uno));
}

#[test]
fn the_scope_gets_exact_edges_of_pwm_and_downstream_nets() {
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let r = b.add("resistor", &[("ohms", "1000")]);
    let load = b.add("resistor", &[("ohms", "1000")]);
    let p1 = b.add("scope-probe", &[]);
    let p2 = b.add("scope-probe", &[("channel", "2")]);
    b.wire((uno, "D13"), (r, "1"));
    b.wire((r, "2"), (load, "1"));
    b.wire((load, "2"), (uno, "GND"));
    b.wire((p1, "tip"), (uno, "D9"));
    b.wire((p2, "tip"), (r, "2"));
    b.commit();
    b.blink();
    b.sim.advance(0.25);
    b.sim.take_probes();
    b.sim.advance(0.25);
    let s = b.sim.take_probes();
    // the 490 Hz PWM: rising edges exactly one period apart
    let rises = |ch: usize| -> Vec<f64> {
        let v: Vec<(f64, f32)> = s.iter().filter_map(|s| Some((s.t, s.volts[ch]?))).collect();
        v.windows(2)
            .filter(|w| w[0].1 < 1.0 && w[1].1 > 2.0)
            .map(|w| {
                assert!(w[1].0 - w[0].0 < 1e-9, "a slanted edge at {}", w[1].0);
                w[1].0
            })
            .collect()
    };
    let pwm = rises(0);
    assert!((110..=125).contains(&pwm.len()), "{}", pwm.len());
    for w in pwm.windows(2) {
        assert!((w[1] - w[0] - 1.0 / 490.196).abs() < 1e-6, "{w:?}");
    }
    // the middle of the divider behind D13 follows it at once: 2.45 V
    let led = rises(1);
    assert_eq!(led.len(), 1, "{led:?}");
    assert!((led[0] - 0.4).abs() < 0.02, "{led:?}");
}

#[test]
fn demo_programs_run_without_a_compiler() {
    use crate::demo::Demo;
    let mut b = Bench::new();
    let xiao = b.add("seeed-xiao-esp32s3", &[]);
    let oled = b.add("adafruit-ssd1306", &[]);
    for (a, c) in [("3V3", "VCC"), ("GND", "GND"), ("D4", "SDA"), ("D5", "SCL")] {
        b.wire((xiao, a), (oled, c));
    }
    b.commit();
    let run = |b: &mut Bench, d: Demo| {
        b.sim.load(Firmware::Demo(d)).unwrap();
        for _ in 0..400 {
            b.sim.advance(0.002);
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        assert!(b.sim.running, "{:?}", b.sim.faults);
        String::from_utf8_lossy(&b.sim.serial_log).to_string()
    };
    assert!(run(&mut b, Demo::Oled).contains("found"));
    let ram = b.sim.states[&oled].oled.clone().expect("the display is on");
    let lit: u32 = ram.iter().map(|b| b.count_ones()).sum();
    assert!(lit > 500, "{lit}");
    // restarting it works, and the thread ends with the board
    b.sim.reset();
    assert!(run(&mut b, Demo::Oled).contains("found"));

    let mut b = Bench::new();
    let xiao = b.add("seeed-xiao-esp32c6", &[]);
    let servo = b.add("servo-sg90", &[]);
    b.wire((xiao, "5V"), (servo, "VCC"));
    b.wire((xiao, "GND"), (servo, "GND"));
    b.wire((xiao, "D9"), (servo, "SIG"));
    b.commit();
    b.sim.load(Firmware::Demo(Demo::ServoSweep)).unwrap();
    let mut angles = std::collections::BTreeSet::new();
    for _ in 0..400 {
        b.sim.advance(0.005);
        std::thread::sleep(std::time::Duration::from_micros(200));
        angles.insert(b.sim.states[&servo].angle as i32);
    }
    assert!(angles.len() > 10, "{angles:?}");
}

#[test]
fn a_button_without_a_pull_up_floats() {
    // the sketch never touches D2, so it stays a plain INPUT
    let mut b = Bench::new();
    let uno = b.add("arduino-uno-r3", &[]);
    let btn = b.add("pushbutton", &[]);
    b.wire((uno, "D2"), (btn, "1a"));
    b.wire((btn, "2a"), (uno, "GND"));
    b.commit();
    b.blink();
    assert!(b.sim.faults.is_empty(), "not before setup() has run");
    b.sim.advance(0.1);
    let f = b.sim.faults.first().expect("a floating input").clone();
    assert!(f.message.contains("D2") && !f.severe, "{f}");
    assert!(f.fix.contains("pinMode(2, INPUT_PULLUP)"), "{f}");
    // closed, the button ties the pin to ground
    b.sim.press(btn, true);
    assert!(b.sim.faults.is_empty(), "{:?}", b.sim.faults);
    b.sim.press(btn, false);
    assert_eq!(b.sim.faults.len(), 1);
    // an external pull-up is just as good
    let r = b.add("resistor", &[("ohms", "10k")]);
    b.wire((r, "1"), (uno, "D2"));
    b.wire((r, "2"), (uno, "5V"));
    b.commit();
    assert!(b.sim.faults.is_empty(), "{:?}", b.sim.faults);
}

#[test]
fn the_suggested_led_resistor_is_safe() {
    for volts in [3.3f64, 5.0, 9.0, 12.0, 24.0] {
        let text = super::led_resistor(volts);
        let ohms = match text.split(' ').nth(1).unwrap() {
            r if text.contains("kΩ") => r.parse::<f64>().unwrap() * 1000.0,
            r => r.parse::<f64>().unwrap(),
        };
        assert!((volts - 1.8) / ohms < super::LED_MAX_AMPS / 1.5, "{text}");
    }
}
