// SPDX-License-Identifier: Apache-2.0
use super::*;

/// A circuit in shorthand: parts `(uid, id, x, y, rot, value)` and wires
/// `uid.pin-uid.pin`.
fn circuit(parts: &[(u32, &str, f32, f32, u8, &str)], wires: &[&str]) -> Project {
    let mut p = Project {
        next_uid: 100,
        ..Default::default()
    };
    let defs = catalog();
    for &(uid, id, x, y, rot, value) in parts {
        let mut placed = Placed {
            uid,
            part: id.into(),
            x,
            y,
            rot,
            ..Default::default()
        };
        let kind = defs.iter().find(|d| d.id == id).unwrap().kind;
        if let (Some((key, _)), false) = (value_prop(kind), value.is_empty()) {
            placed.props.insert(key.into(), value.into());
        }
        p.parts.push(placed);
    }
    for w in wires {
        let (a, b) = w.split_once('-').unwrap();
        let pin = |s: &str| {
            let (uid, pin) = s.split_once('.').unwrap();
            PinRef {
                uid: uid.parse().unwrap(),
                pin: pin.replace("neg", "-"),
            }
        };
        let uid = p.uid();
        p.wires.push(Wire {
            uid,
            a: pin(a),
            b: pin(b),
            bends: Vec::new(),
            color: WireColor::Red,
        });
    }
    p
}

fn harness(src: &str) -> Harness {
    let h = toml::from_str(src).unwrap();
    validate(&h, false).unwrap();
    h
}

const SAFETY: &str = "[safety]\nmax_supply_current_ma = 100\nmax_component_power_mw = 250\n";

fn led() -> Harness {
    harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'PS1'\nkind = 'dc-supply'\nvalue = 5
        [[inventory]]\nid = 'R1'\nkind = 'resistor'\nvalue = 220
        [[inventory]]\nid = 'D1'\nkind = 'led'
        [nodes]\nTP1 = ['R1', 'D1']
        [[checks]]\nname = 'lit'\nkind = 'component_current'\nat = 'D1'\nmin_ma = 8\nmax_ma = 20"
    ))
}

const BOARD: (u32, &str, f32, f32, u8, &str) = (1, "breadboard-400", 0.0, 10.0, 0, "");
const SUPPLY: (u32, &str, f32, f32, u8, &str) = (2, "dc-supply", 50.0, 0.0, 0, "5");

/// Everything that failed, as one text.
fn faults(checks: &[Check]) -> String {
    let bad = checks.iter().filter(|c| !c.ok);
    bad.map(|c| format!("{}\n{}\n", c.name, c.detail)).collect()
}

#[test]
fn different_layouts_of_the_same_schematic_pass() {
    let h = led();
    // on the board: resistor along the top half, LED further right, bottom rails
    let a = circuit(
        &[
            BOARD,
            SUPPLY,
            // leads in H1 and H5
            (3, "resistor", 3.0, 16.0, 0, "220"),
            (4, "led", 40.0, 40.0, 0, ""),
        ],
        &[
            "2.+-1.BP1",
            "2.neg-1.BN1",
            "1.BP4-1.F1",
            "4.anode-1.I5",
            "4.cathode-1.J9",
            "1.F9-1.BN8",
        ],
    );
    // the LED before the resistor, lower half, turned round, top rails
    let b = circuit(
        &[
            BOARD,
            SUPPLY,
            // leads in B20 and B24, turned by 180 degrees
            (7, "resistor", 22.0, 24.0, 2, "220"),
            (9, "led", 60.0, 30.0, 1, ""),
        ],
        &[
            "2.neg-1.TN20",
            "2.+-1.TP20",
            "1.TP3-1.D12",
            "9.anode-1.A12",
            "9.cathode-1.C20",
            "1.E24-1.TN1",
        ],
    );
    // no breadboard at all
    let c = circuit(
        &[
            SUPPLY,
            (3, "resistor", 0.0, 0.0, 0, "220"),
            (4, "led", 9.0, 9.0, 0, ""),
        ],
        &["2.+-3.2", "3.1-4.anode", "4.cathode-2.neg"],
    );
    for (name, p) in [("a", a), ("b", b), ("c", c)] {
        let checks = electrical(&h, &p);
        assert_eq!(faults(&checks), "", "layout {name}");
        assert_eq!(checks.len(), 3);
    }
}

fn loose_led(r: &str, wires: &[&str]) -> String {
    let parts = [
        BOARD,
        SUPPLY,
        (3, "resistor", 0.0, 50.0, 0, r),
        (4, "led", 9.0, 50.0, 0, ""),
    ];
    faults(&electrical(&led(), &circuit(&parts, wires)))
}

#[test]
fn typical_mistakes_are_named() {
    // reversed LED
    let e = loose_led("220", &["2.+-3.1", "3.2-4.cathode", "4.anode-2.neg"]);
    assert!(e.contains("Reversed LED: the cathode of D1"), "{e}");
    assert!(
        e.contains("Expected: 8 mA to 20 mA\nMeasured: 0 A at D1"),
        "{e}"
    );
    assert!(!e.contains("Open circuit"), "{e}");
    // rail short: nothing else is measured
    let e = loose_led(
        "220",
        &["2.+-1.TP1", "2.neg-1.TN1", "1.TP2-1.A1", "1.E1-1.TN5"],
    );
    assert!(e.contains("BENCH SAFETY FAULT"), "{e}");
    assert!(e.contains("Short circuit") && !e.contains("lit"), "{e}");
    // missing ground
    let e = loose_led("220", &["2.+-3.1", "3.2-4.anode", "4.cathode-1.A9"]);
    assert!(e.contains("D1: its cathode is not connected"), "{e}");
    assert!(e.contains("no way back to GND from R1, D1"), "{e}");
    // the ground rail is used at the other edge of the board
    let e = loose_led(
        "220",
        &[
            "2.+-3.1",
            "2.neg-1.TN1",
            "3.2-4.anode",
            "4.cathode-1.BN9",
            "1.BN1-3.1",
        ],
    );
    assert!(!e.contains("Dead rail"), "that is another mistake: {e}");
    let e = loose_led(
        "220",
        &["2.+-3.1", "2.neg-1.TN1", "3.2-4.anode", "4.cathode-1.BN9"],
    );
    assert!(e.contains("Dead rail: the bottom − rail"), "{e}");
    assert!(e.contains("no way back to GND"), "{e}");
    // both leads in one row
    let e = loose_led(
        "220",
        &[
            "2.+-1.A5",
            "3.1-1.B5",
            "3.2-1.C5",
            "1.D5-1.A9",
            "4.cathode-2.neg",
        ],
    );
    assert!(e.contains("Shorted part: both ends of R1"), "{e}");
    // no resistor in the loop
    let e = loose_led("220", &["2.+-4.anode", "4.cathode-2.neg"]);
    assert!(
        e.contains("BENCH SAFETY FAULT") && e.contains("Burnt LED"),
        "{e}"
    );
    // the wrong part
    let e = loose_led("330", &["2.+-3.1", "3.2-4.anode", "4.cathode-2.neg"]);
    assert!(
        e.contains("R1 should be resistor 220 ohm; found 330 ohm"),
        "{e}"
    );
}

#[test]
fn equal_parts_are_matched_by_their_wiring() {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'PS1'\nkind = 'dc-supply'
        [[inventory]]\nid = 'R1'\nkind = 'resistor'\nvalue = 330
        [[inventory]]\nid = 'D1'\nkind = 'led'
        [[inventory]]\nid = 'R2'\nkind = 'resistor'\nvalue = 680
        [[inventory]]\nid = 'D2'\nkind = 'led'
        [nodes]\nTP1 = ['R1', 'D1']\nTP2 = ['R2', 'D2']
        [[checks]]\nname = 'd1'\nkind = 'component_current'\nat = 'D1'\nmin_ma = 9\nmax_ma = 10
        [[checks]]\nname = 'sum'\nkind = 'component_current'\nat = 'PS1'\nmin_ma = 13\nmax_ma = 15\nsum_of = ['R1', 'R2']"
    ));
    let parts = [
        SUPPLY,
        (3, "resistor", 0.0, 50.0, 0, "680"),
        (4, "resistor", 0.0, 60.0, 0, "330"),
        (5, "led", 9.0, 50.0, 0, ""),
        (6, "led", 9.0, 60.0, 0, ""),
    ];
    let wires = [
        "2.+-3.1",
        "2.+-6.anode",
        "3.2-5.anode",
        "6.cathode-4.1",
        "5.cathode-2.neg",
        "4.2-2.neg",
    ];
    assert_eq!(faults(&electrical(&h, &circuit(&parts, &wires))), "");
    // a third path is current that the branches cannot explain
    let mut more = parts.to_vec();
    more.push((7, "resistor", 0.0, 70.0, 0, "10k"));
    let mut w = wires.to_vec();
    w.extend(["7.1-2.+", "7.2-2.neg"]);
    let e = faults(&electrical(&h, &circuit(&more, &w)));
    assert!(e.contains("the sum of R1 and R2"), "{e}");
}

fn button(pull: &[&str]) -> String {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'R1'\nkind = 'resistor'\nvalue = 10000
        [[inventory]]\nid = 'S1'\nkind = 'pushbutton'
        [nodes]\nBTN_NODE = ['R1', 'S1']
        [[checks]]\nname = 'toggles'\nkind = 'button_transition'\nbutton = 'S1'\nnode = 'BTN_NODE'\nreleased_v = 5\npressed_v = 0"
    ));
    let parts = [
        BOARD,
        SUPPLY,
        (3, "resistor", 0.0, 50.0, 0, "10k"),
        (4, "pushbutton", 9.0, 50.0, 0, ""),
    ];
    faults(&electrical(&h, &circuit(&parts, pull)))
}

#[test]
fn a_missing_twin_is_named() {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'R1'\nkind = 'resistor'\nvalue = 10000
        [[inventory]]\nid = 'R2'\nkind = 'resistor'\nvalue = 10000
        [[checks]]\nname = 'x'\nkind = 'node_voltage'\nnode = 'VCC'\nmin_v = 0\nmax_v = 6"
    ));
    let parts = [
        SUPPLY,
        (3, "resistor", 0.0, 50.0, 0, "10k"),
        (4, "resistor", 0.0, 60.0, 0, "22k"),
    ];
    let e = faults(&electrical(
        &h,
        &circuit(&parts, &["2.+-3.1", "3.2-4.1", "4.2-2.neg"]),
    ));
    assert!(
        e.contains("R1, R2 need 2 parts of the kind resistor"),
        "{e}"
    );
}

#[test]
fn a_pull_up_of_a_chip_is_not_an_open_loop() {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'R1'\nkind = 'resistor'
        [[inventory]]\nid = 'U2'\nkind = 'adafruit-bme280'
        [nodes]\nSDA = ['R1', 'U2.SDI']
        [[checks]]\nname = 'ground'\nkind = 'continuity'\nfrom = 'U2.GND'\nto = 'GND'"
    ));
    let parts = [
        SUPPLY,
        (3, "resistor", 0.0, 50.0, 0, "4700"),
        (4, "adafruit-bme280", 0.0, 60.0, 0, ""),
    ];
    let e = faults(&electrical(
        &h,
        &circuit(&parts, &["2.+-3.1", "3.2-4.SDI", "2.+-4.VIN"]),
    ));
    assert!(
        e.contains("no continuity") && !e.contains("way back"),
        "{e}"
    );
}

#[test]
fn a_button_needs_its_pull_up() {
    assert_eq!(button(&["2.+-3.1", "3.2-4.1a", "4.2b-2.neg"]), "");
    // the resistor hangs on the node but not on a rail
    let e = button(&["2.+-1.A1", "3.1-1.A2", "3.2-4.1a", "4.2b-2.neg"]);
    assert!(e.contains("Floating input"), "{e}");
    assert!(e.contains("Measured: before 0 V, pressed 0 V"), "{e}");
    // pull-down instead of pull-up
    let e = button(&["2.neg-3.1", "3.2-4.1a", "4.2b-2.+"]);
    assert!(e.contains("Measured: before 0 V, pressed 5 V"), "{e}");
    assert!(!e.contains("Floating"), "{e}");
    // wired to two pins that are always joined
    let e = button(&["2.+-3.1", "3.2-4.1a", "4.1b-1.A7", "1.B7-1.C7"]);
    assert!(e.contains("only one side is connected"), "{e}");
    // without the resistor in between, pressing shorts the supply
    let e = button(&["2.+-4.1a", "4.2b-2.neg", "3.1-4.1a", "3.2-2.neg"]);
    assert!(e.contains("BENCH SAFETY FAULT"), "{e}");
}

#[test]
fn the_time_constant_is_read_from_the_curve() {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'S1'\nkind = 'slide-switch'
        [[inventory]]\nid = 'R1'\nkind = 'resistor'\nvalue = 10000
        [[inventory]]\nid = 'C1'\nkind = 'capacitor'
        [nodes]\nV_CAP = ['R1', 'C1']
        [[checks]]\nname = 'tau'\nkind = 'rc_time_constant'\nnode = 'V_CAP'\nswitch = 'S1'\ntau_ms = 10\nfinal_v = 5\ndischarges = true"
    ));
    let run = |farads: &str, wires: &[&str]| {
        let parts = [
            SUPPLY,
            (3, "resistor", 0.0, 50.0, 0, "10k"),
            (4, "slide-switch", 9.0, 50.0, 0, ""),
            (5, "capacitor", 9.0, 60.0, 0, farads),
        ];
        faults(&electrical(&h, &circuit(&parts, wires)))
    };
    let good = ["2.+-4.1", "2.neg-4.2", "4.C-3.1", "3.2-5.1", "5.2-2.neg"];
    assert_eq!(run("1e-6", &good), "");
    // the throws of the switch are interchangeable
    assert_eq!(
        run(
            "1e-6",
            &["2.+-4.2", "2.neg-4.1", "4.C-3.1", "3.2-5.1", "5.2-2.neg"]
        ),
        ""
    );
    let e = run("2.2e-6", &good);
    assert!(e.contains("63.2 % of the final voltage after 10 ms"), "{e}");
    assert!(e.contains("Measured: 21.9"), "{e}");
    let e = run("1e-6", &["2.+-4.1", "4.C-3.1", "3.2-5.1", "5.2-2.neg"]);
    assert!(e.contains("falls to 0 V"), "{e}");
}

#[test]
fn a_scope_check_measures_frequency_duty_and_height() {
    // nothing here oscillates, and the check has to say so
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'R1'\nkind = 'resistor'
        [[checks]]\nname = 'wave'\nkind = 'waveform_check'\nnode = 'VCC'\nrun_ms = 5\nhz = 1000\nduty = 50\nvpp = 5"
    ));
    let p = circuit(
        &[SUPPLY, (3, "resistor", 0.0, 50.0, 0, "1k")],
        &["2.+-3.1", "3.2-2.neg"],
    );
    let e = faults(&electrical(&h, &p));
    assert!(e.contains("no repeating signal, 0 V peak to peak"), "{e}");
}

#[test]
fn continuity_beeps_only_on_the_same_net() {
    let h = harness(&format!(
        "file = 'a.lsim'
        {SAFETY}
        [[inventory]]\nid = 'R1'\nkind = 'resistor'
        [[checks]]\nname = 'ground'\nkind = 'continuity'\nfrom = 'R1.2'\nto = 'GND'"
    ));
    let run = |w: &[&str]| {
        let parts = [BOARD, SUPPLY, (3, "resistor", 0.0, 50.0, 0, "1k")];
        faults(&electrical(&h, &circuit(&parts, w)))
    };
    assert_eq!(run(&["2.+-3.1", "3.2-1.BN3", "2.neg-1.BN1"]), "");
    // a resistor is not a wire
    let e = run(&["2.+-3.2", "3.1-2.neg"]);
    assert!(e.contains("no continuity"), "{e}");
}

#[test]
fn manifests_are_checked() {
    let base = format!("file = 'a.lsim'\n{SAFETY}[[inventory]]\nid = 'R1'\nkind = 'resistor'\n");
    let error = |more: &str| {
        toml::from_str(&format!("{base}{more}"))
            .map_err(|e| e.to_string())
            .and_then(|h| validate(&h, false))
            .unwrap_err()
    };
    let e =
        error("[[checks]]\nname = 'x'\nkind = 'node_voltage'\nnode = 'NOPE'\nmin_v = 0\nmax_v = 1");
    assert!(e.contains("NOPE is neither"), "{e}");
    let e =
        error("[[checks]]\nname = 'x'\nkind = 'node_voltage'\nnode = 'VCC'\nmin_v = 0\nmax = 1");
    assert!(e.contains("unknown field `max`"), "{e}");
    let e = error("[[checks]]\nname = 'x'\nkind = 'co_sim_check'\nrun_ms = 1");
    assert!(e.contains("co-sim-build"), "{e}");
}
