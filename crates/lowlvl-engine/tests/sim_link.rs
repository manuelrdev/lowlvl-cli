// SPDX-License-Identifier: Apache-2.0
//! End to end: the real lowlvl-sim runner and link server, driven through
//! the same client code lowlvl-cli uses (control link, `sim://` serial
//! session, Ctrl+U as a FlashFirmware frame).

use lowlvl_core::simlink::{CliToSim, FirmwareFormat};
use lowlvl_engine::serial::{SerialEvent, SerialSession, list_ports};
use lowlvl_engine::sim::{Control, SimEvent};
use lowlvl_sim_core::part::catalog;
use lowlvl_sim_core::project::{Placed, Project};
use lowlvl_sim_core::runner::{Cmd, Runner};
use lowlvl_sim_core::server::{Inbound, LinkServer, LinkSlot, pump};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn cli_flashes_and_monitors_a_simulated_uno() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    // the simulator side, wired as lowlvl-sim's App does
    let (etx, erx) = mpsc::channel();
    let runner = Runner::spawn(catalog(), dir.path().join("hal"), etx, Box::new(|| {}));
    let slot: LinkSlot = Default::default();
    pump(erx, slot.clone());
    let (itx, irx) = mpsc::channel();
    let server = LinkServer::start(cache.clone(), "e2e", itx).unwrap();
    *slot.lock().unwrap() = Some(server.clone());
    let mut p = Project::default();
    let uid = p.uid();
    p.parts.push(Placed {
        uid,
        part: "arduino-uno-r3".into(),
        x: 0.0,
        y: 0.0,
        rot: 0,
        flip: false,
        locked: false,
        props: Default::default(),
        ..Default::default()
    });
    runner.send(Cmd::SetProject(p));
    runner.send(Cmd::Active(uid));
    let tx = runner.tx.clone();
    std::thread::spawn(move || {
        for m in irx {
            let Inbound::Msg(msg) = m else { continue };
            let cmd = match msg {
                CliToSim::FlashFirmware {
                    format,
                    path,
                    board_fqbn,
                    ..
                } => Cmd::Flash {
                    format,
                    path,
                    fqbn: board_fqbn,
                },
                CliToSim::SerialTx { data } => Cmd::SerialIn(data),
                CliToSim::SetBaud { baud } => Cmd::SetBaud(baud),
                _ => continue,
            };
            if tx.send(cmd).is_err() {
                break;
            }
        }
    });

    // the lowlvl-cli side
    let (stx, srx) = mpsc::channel();
    let control = Control::spawn(cache, move |e| {
        let _ = stx.send(e);
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    let live = loop {
        let _ = srx.recv_timeout(Duration::from_millis(200));
        if let Some(l) = lowlvl_engine::sim::live().filter(|l| l.board.is_some()) {
            break l;
        }
        assert!(Instant::now() < deadline, "never connected");
    };
    assert_eq!(live.board_name(), "Arduino UNO R3");
    assert_eq!(live.engine(), "avr8");
    let ports = list_ports().unwrap();
    assert_eq!(ports[0].name, live.port_name());
    assert!(ports[0].is_sim() && ports[0].is_board());

    // Ctrl+U: the .hex arduino-cli would have built
    let hex = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lowlvl-sim-core/testdata/blink-serial.hex");
    control.send(CliToSim::FlashFirmware {
        format: FirmwareFormat::Hex,
        path: hex,
        board_fqbn: "arduino:avr:uno".into(),
        reset: true,
    });
    let flashed = loop {
        if let SimEvent::Flashed { ok, message } = srx
            .recv_timeout(Duration::from_secs(10))
            .expect("no Flashed reply")
        {
            break (ok, message);
        }
    };
    assert!(flashed.0, "{}", flashed.1);

    // serial monitor on sim://
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let session = SerialSession::open(1, &live.port_name(), 115_200, tx).unwrap();
    assert!(session.is_sim());
    runner.send(Cmd::Run);
    let mut text = String::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !text.contains("blink 1") && Instant::now() < deadline {
        if let Ok(SerialEvent::Data { bytes, .. }) = rx.try_recv() {
            text.push_str(&String::from_utf8_lossy(&bytes));
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(text.contains("blink 1"), "serial: {text:?}");
    // typed input reaches the firmware (it echoes `echo <c>`)
    session.write(b"q".to_vec());
    let deadline = Instant::now() + Duration::from_secs(20);
    while !text.contains("echo q") && Instant::now() < deadline {
        if let Ok(SerialEvent::Data { bytes, .. }) = rx.try_recv() {
            text.push_str(&String::from_utf8_lossy(&bytes));
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(text.contains("echo q"), "serial: {text:?}");
    drop(session);
    drop(control);
    server.shutdown();
    runner.send(Cmd::Shutdown);
}
