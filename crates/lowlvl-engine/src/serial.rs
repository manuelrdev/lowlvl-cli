// SPDX-License-Identifier: Apache-2.0
//! Serial ports: discovery, monitor sessions and upload hand-off.
//!
//! Enumeration never opens a port: opening a TTY asserts DTR, which resets
//! most Arduino boards. Each open session owns one OS thread doing blocking
//! reads with a short timeout; data goes to the UI through a bounded channel
//! and is *dropped and counted* (never buffered without limit) if the UI
//! falls behind, so a 2 Mbaud stream cannot grow memory or stall the port.

use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Bytes per read call.
const READ_CHUNK: usize = 4096;
/// Most bytes handed to the port at once. The port is in blocking mode: when it
/// reports room, the driver has space for this much even at the lowest rates, so
/// a write cannot hang on a board that stopped reading.
const WRITE_CHUNK: usize = 64;
/// How long closing waits for sent text to leave the port.
const CLOSE_DRAIN: Duration = Duration::from_millis(300);
/// Read timeout: bounds close latency and write latency.
const READ_TIMEOUT: Duration = Duration::from_millis(20);

pub const BAUD_RATES: &[u32] = &[
    300, 1200, 2400, 4800, 9600, 14400, 19200, 28800, 38400, 57600, 74880, 115_200, 230_400,
    250_000, 460_800, 500_000, 921_600, 1_000_000, 2_000_000,
];

#[derive(Debug)]
pub enum SerialEvent {
    Data {
        session: u64,
        bytes: Vec<u8>,
    },
    /// Bytes discarded because the UI could not keep up.
    Dropped {
        session: u64,
        bytes: u64,
    },
    /// A plotter line from a simulated board's oscilloscope probes.
    Plot {
        session: u64,
        line: String,
    },
    /// The port failed (unplugged, permission revoked …); the session ended.
    Closed {
        session: u64,
        reason: Option<String>,
    },
}

enum Command {
    Write(Vec<u8>),
    Baud(u32),
    Dtr(bool),
    Rts(bool),
}

/// Where a session's commands go: a real port, or a simulated board.
enum Commands {
    Port(std_mpsc::Sender<Command>),
    Sim(std_mpsc::Sender<crate::sim::SerialCmd>),
}

/// An open port. Dropping it stops the reader thread and closes the port.
pub struct SerialSession {
    pub id: u64,
    pub port: String,
    pub baud: u32,
    commands: Commands,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Human-friendly explanation for an open failure.
pub fn explain_open_error(port: &str, e: &serialport::Error) -> String {
    let msg = e.to_string();
    let lower = msg.to_ascii_lowercase();
    let hint = if lower.contains("permission") || lower.contains("access is denied") {
        if cfg!(target_os = "linux") {
            " — add yourself to the serial group (see Environment Doctor), then log out and in"
        } else {
            " — permission denied"
        }
    } else if lower.contains("busy") || lower.contains("in use") || lower.contains("exclusive") {
        " — the port is in use (another serial monitor, or an upload in progress?)"
    } else if lower.contains("no such")
        || lower.contains("not found")
        || lower.contains("cannot find")
    {
        " — the board was unplugged or re-enumerated under another name"
    } else {
        ""
    };
    format!("{port}: {msg}{hint}")
}

impl SerialSession {
    /// Open `port` at `baud` and start the reader thread. Opening asserts
    /// DTR (and so resets most Arduino boards), as the Arduino IDE does.
    pub fn open(
        id: u64,
        port: &str,
        baud: u32,
        events: mpsc::Sender<SerialEvent>,
    ) -> Result<Self, String> {
        if port.is_empty() || port.starts_with('-') {
            return Err("invalid port name".into());
        }
        if lowlvl_core::simlink::is_sim_port(port) {
            let (ctx, crx) = std_mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let thread = crate::sim::open_serial(id, port, baud, events, crx, stop.clone())?;
            return Ok(Self {
                id,
                port: port.to_string(),
                baud,
                commands: Commands::Sim(ctx),
                stop,
                thread: Some(thread),
            });
        }
        // The macOS serial driver uses IOSSIOSPEED, unavailable on PTY slaves.
        #[cfg(target_os = "macos")]
        let driver_baud = if port
            .strip_prefix("/dev/ttys")
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            0
        } else {
            baud
        };
        #[cfg(not(target_os = "macos"))]
        let driver_baud = baud;
        let mut sp = serialport::new(port, driver_baud)
            .timeout(READ_TIMEOUT)
            .open()
            .map_err(|e| explain_open_error(port, &e))?;
        let _ = sp.write_data_terminal_ready(true);
        let (ctx, crx) = std_mpsc::channel::<Command>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name(format!("serial {port}"))
            .spawn(move || reader_loop(id, sp, &crx, &stop2, &events))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            id,
            port: port.to_string(),
            baud,
            commands: Commands::Port(ctx),
            stop,
            thread: Some(thread),
        })
    }

    pub fn write(&self, bytes: Vec<u8>) {
        let _ = match &self.commands {
            Commands::Port(c) => c.send(Command::Write(bytes)).is_ok(),
            Commands::Sim(c) => c.send(crate::sim::SerialCmd::Write(bytes)).is_ok(),
        };
    }

    pub fn set_baud(&mut self, baud: u32) {
        self.baud = baud;
        let _ = match &self.commands {
            Commands::Port(c) => c.send(Command::Baud(baud)).is_ok(),
            Commands::Sim(c) => c.send(crate::sim::SerialCmd::Baud(baud)).is_ok(),
        };
    }

    /// DTR and RTS have no meaning for a simulated board.
    pub fn set_dtr(&self, on: bool) {
        if let Commands::Port(c) = &self.commands {
            let _ = c.send(Command::Dtr(on));
        }
    }

    pub fn set_rts(&self, on: bool) {
        if let Commands::Port(c) = &self.commands {
            let _ = c.send(Command::Rts(on));
        }
    }

    /// Is this a `sim://` board in lowlvl-sim?
    pub fn is_sim(&self) -> bool {
        matches!(self.commands, Commands::Sim(_))
    }

    /// Stop the reader and release the port; returns once it is closed.
    pub fn close(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for SerialSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn reader_loop(
    id: u64,
    mut sp: Box<dyn serialport::SerialPort>,
    commands: &std_mpsc::Receiver<Command>,
    stop: &AtomicBool,
    events: &mpsc::Sender<SerialEvent>,
) {
    let mut buf = vec![0u8; READ_CHUNK];
    let mut dropped: u64 = 0;
    let mut reason = None;
    // Text still to send. A slow or busy board takes it a piece at a time, so
    // reading, DTR/RTS and closing keep working meanwhile.
    let mut pending: Vec<u8> = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        while let Ok(cmd) = commands.try_recv() {
            let r = match cmd {
                Command::Write(b) => {
                    pending.extend_from_slice(&b);
                    Ok(())
                }
                Command::Baud(b) => sp.set_baud_rate(b).map_err(|e| e.to_string()),
                Command::Dtr(on) => sp.write_data_terminal_ready(on).map_err(|e| e.to_string()),
                Command::Rts(on) => sp.write_request_to_send(on).map_err(|e| e.to_string()),
            };
            if let Err(e) = r {
                reason = Some(e);
                break;
            }
        }
        let mut sent = 0;
        while reason.is_none() && sent < pending.len() && sent < READ_CHUNK {
            let end = pending.len().min(sent + WRITE_CHUNK);
            match sp.write(&pending[sent..end]) {
                Ok(0) => break,
                Ok(n) => sent += n,
                // the output buffer is full: try again after reading
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::Interrupted
                    ) =>
                {
                    break;
                }
                Err(e) => reason = Some(e.to_string()),
            }
        }
        pending.drain(..sent);
        if reason.is_some() {
            break;
        }
        match sp.read(&mut buf) {
            Ok(0) => {}
            Ok(n) => {
                if dropped > 0
                    && events
                        .try_send(SerialEvent::Dropped {
                            session: id,
                            bytes: dropped,
                        })
                        .is_ok()
                {
                    dropped = 0;
                }
                match events.try_send(SerialEvent::Data {
                    session: id,
                    bytes: buf[..n].to_vec(),
                }) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => dropped += n as u64,
                    Err(mpsc::error::TrySendError::Closed(_)) => return,
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                reason = Some(e.to_string());
                break;
            }
        }
    }
    // Closing blocks until the output buffer is empty, which never happens if the
    // board stopped reading: give it a moment, then discard what is left.
    let start = Instant::now();
    while reason.is_none() && sp.bytes_to_write().is_ok_and(|n| n > 0) {
        if start.elapsed() >= CLOSE_DRAIN {
            let _ = sp.clear(serialport::ClearBuffer::Output);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(sp);
    if !stop.load(Ordering::SeqCst) || reason.is_some() {
        let _ = events.blocking_send(SerialEvent::Closed {
            session: id,
            reason,
        });
    }
}

/// After an upload, wait for the board's port to come back. Native-USB
/// boards (ESP32-S3, Leonardo, RP2040 …) re-enumerate, sometimes under a new
/// name; we match by name first, then by USB VID/PID/serial number.
pub async fn wait_for_port(
    name: &str,
    usb: Option<&UsbInfo>,
    timeout: Duration,
) -> Option<PortInfo> {
    let start = Instant::now();
    // Give the board time to drop off the bus after reset.
    tokio::time::sleep(Duration::from_millis(400)).await;
    loop {
        let ports = tokio::task::spawn_blocking(list_ports)
            .await
            .ok()?
            .unwrap_or_default();
        if let Some(p) = match_port(&ports, name, usb) {
            return Some(p.clone());
        }
        if start.elapsed() >= timeout {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Pick the port for a board we were connected to before.
pub fn match_port<'a>(
    ports: &'a [PortInfo],
    name: &str,
    usb: Option<&UsbInfo>,
) -> Option<&'a PortInfo> {
    if let Some(p) = ports.iter().find(|p| p.name == name) {
        return Some(p);
    }
    let u = usb?;
    let same = |p: &&PortInfo| {
        p.usb.as_ref().is_some_and(|x| {
            x.vid == u.vid
                && (x.pid == u.pid || u.vid == 0x303A || u.vid == 0x2341 || u.vid == 0x2E8A)
                && (u.serial_number.is_none() || x.serial_number == u.serial_number)
        })
    };
    ports.iter().find(same)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsbInfo {
    pub vid: u16,
    pub pid: u16,
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortInfo {
    pub name: String,
    pub usb: Option<UsbInfo>,
    /// `USB`, `Bluetooth`, `PCI`, `Unknown`
    pub kind: &'static str,
    /// Recognised USB-serial chip or board family.
    pub chip: Option<&'static str>,
}

impl PortInfo {
    /// A board running in lowlvl-sim (`sim://127.0.0.1:<port>`).
    pub fn is_sim(&self) -> bool {
        self.kind == crate::sim::KIND
    }

    /// A USB board or a simulated one: something to upload to and monitor.
    pub fn is_board(&self) -> bool {
        self.usb.is_some() || self.is_sim()
    }

    /// One-line description such as `COM3 — CH340 (1a86:7523)`.
    pub fn describe(&self) -> String {
        if self.is_sim() {
            return format!("{} — lowlvl-sim (Virtual USB)", self.name);
        }
        match (&self.usb, self.chip) {
            (Some(u), Some(chip)) => {
                format!("{} — {chip} ({:04x}:{:04x})", self.name, u.vid, u.pid)
            }
            (Some(u), None) => {
                let product = u.product.as_deref().unwrap_or("USB serial");
                format!("{} — {product} ({:04x}:{:04x})", self.name, u.vid, u.pid)
            }
            (None, _) => format!("{} — {}", self.name, self.kind),
        }
    }
}

/// Identify common USB-serial bridges and native-USB boards by VID/PID.
pub fn identify_chip(vid: u16, pid: u16) -> Option<&'static str> {
    Some(match (vid, pid) {
        (0x1A86, 0x7523) | (0x1A86, 0x5523) => "CH340",
        (0x1A86, 0x55D4) | (0x1A86, 0x55D3) => "CH9102/CH343",
        (0x10C4, 0xEA60) | (0x10C4, 0xEA70) => "CP210x",
        (0x0403, 0x6001)
        | (0x0403, 0x6010)
        | (0x0403, 0x6011)
        | (0x0403, 0x6014)
        | (0x0403, 0x6015) => "FTDI",
        (0x2341, _) | (0x2A03, _) | (0x3343, _) => "Arduino",
        (0x303A, _) => "Espressif native USB",
        (0x2E8A, _) => "Raspberry Pi RP2040/RP2350",
        (0x2886, _) => "Seeed Studio",
        (0x16C0, 0x0483) | (0x16C0, 0x0487) | (0x16C0, 0x0489) => "Teensy",
        (0x239A, _) => "Adafruit",
        (0x0483, 0x5740) | (0x0483, 0x374B) | (0x0483, 0x374E) | (0x0483, 0x3752) => {
            "STM32 / ST-LINK VCP"
        }
        (0x1B4F, _) => "SparkFun",
        _ => return None,
    })
}

/// Hide ports that are never useful for boards.
fn is_noise(name: &str) -> bool {
    if cfg!(target_os = "macos") {
        // `/dev/tty.*` blocks on open waiting for carrier detect; `/dev/cu.*` is the right node.
        return name.starts_with("/dev/tty.")
            || name.contains("Bluetooth-Incoming-Port")
            || name.contains("debug-console");
    }
    false
}

/// List serial ports without opening any of them. A board running in
/// lowlvl-sim comes first, as `sim://127.0.0.1:<port>`.
pub fn list_ports() -> Result<Vec<PortInfo>, String> {
    let mut ports = list_hardware_ports()?;
    if let Some(sim) = crate::sim::port_info() {
        ports.insert(0, sim);
    }
    Ok(ports)
}

fn list_hardware_ports() -> Result<Vec<PortInfo>, String> {
    let ports = serialport::available_ports().map_err(|e| e.to_string())?;
    let mut out: Vec<PortInfo> = ports
        .into_iter()
        .filter(|p| !is_noise(&p.port_name))
        .map(|p| {
            let (usb, kind) = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => (
                    Some(UsbInfo {
                        vid: u.vid,
                        pid: u.pid,
                        serial_number: u.serial_number,
                        manufacturer: u.manufacturer,
                        product: u.product,
                    }),
                    "USB",
                ),
                serialport::SerialPortType::BluetoothPort => (None, "Bluetooth"),
                serialport::SerialPortType::PciPort => (None, "PCI"),
                serialport::SerialPortType::Unknown => (None, "Unknown"),
            };
            let chip = usb.as_ref().and_then(|u| identify_chip(u.vid, u.pid));
            PortInfo {
                name: p.port_name,
                usb,
                kind,
                chip,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.usb
            .is_some()
            .cmp(&a.usb.is_some())
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// Ports added and removed between two scans (for hot-plug handling).
pub fn diff_ports<'a>(
    old: &'a [PortInfo],
    new: &'a [PortInfo],
) -> (Vec<&'a PortInfo>, Vec<&'a PortInfo>) {
    let added = new
        .iter()
        .filter(|n| !old.iter().any(|o| o.name == n.name))
        .collect();
    let removed = old
        .iter()
        .filter(|o| !new.iter().any(|n| n.name == o.name))
        .collect();
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_long_write_to_a_busy_board_neither_disconnects_nor_loses_bytes() {
        use std::io::Read as _;
        // the slave end has a tty driver's output queue, like a real port
        let (mut board, mut host) = serialport::TTYPort::pair().unwrap();
        serialport::SerialPort::set_timeout(&mut board, Duration::from_millis(200)).unwrap();
        let (ctx, crx) = std_mpsc::channel();
        let (etx, mut erx) = mpsc::channel(64);
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        serialport::SerialPort::set_timeout(&mut host, READ_TIMEOUT).unwrap();
        let t = std::thread::spawn(move || reader_loop(1, Box::new(host), &crx, &stop2, &etx));
        let sent: Vec<u8> = (0..64 * 1024u32).map(|i| b'a' + (i % 23) as u8).collect();
        ctx.send(Command::Write(sent.clone())).unwrap();
        // the board reads nothing for longer than the port's timeout
        std::thread::sleep(READ_TIMEOUT * 10);
        assert!(erx.try_recv().is_err(), "the session closed");
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        let start = Instant::now();
        while got.len() < sent.len() && start.elapsed() < Duration::from_secs(20) {
            if let Ok(n) = board.read(&mut buf) {
                got.extend_from_slice(&buf[..n]);
            }
        }
        assert_eq!(got.len(), sent.len());
        assert!(got == sent);
        // closing works while a write is stuck
        ctx.send(Command::Write(sent)).unwrap();
        std::thread::sleep(READ_TIMEOUT * 5);
        let start = Instant::now();
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    fn port(name: &str, usb: Option<(u16, u16)>) -> PortInfo {
        PortInfo {
            name: name.into(),
            usb: usb.map(|(vid, pid)| UsbInfo {
                vid,
                pid,
                serial_number: None,
                manufacturer: None,
                product: None,
            }),
            kind: if usb.is_some() { "USB" } else { "Unknown" },
            chip: usb.and_then(|(v, p)| identify_chip(v, p)),
        }
    }

    #[test]
    fn chips() {
        assert_eq!(identify_chip(0x1A86, 0x7523), Some("CH340"));
        assert_eq!(identify_chip(0x10C4, 0xEA60), Some("CP210x"));
        assert_eq!(identify_chip(0x2341, 0x1234), Some("Arduino"));
        assert_eq!(identify_chip(0xDEAD, 0xBEEF), None);
    }

    #[test]
    fn describe_and_diff() {
        let a = port("COM3", Some((0x1A86, 0x7523)));
        assert_eq!(a.describe(), "COM3 — CH340 (1a86:7523)");
        let b = port("/dev/ttyS0", None);
        assert_eq!(b.describe(), "/dev/ttyS0 — Unknown");
        let c = port("COM4", Some((0x1111, 0x2222)));
        assert!(c.describe().contains("USB serial"));
        let old = vec![a.clone(), b.clone()];
        let new = vec![a, c];
        let (added, removed) = diff_ports(&old, &new);
        assert_eq!(added[0].name, "COM4");
        assert_eq!(removed[0].name, "/dev/ttyS0");
    }

    #[test]
    fn handoff_matching() {
        let mut a = port("/dev/cu.usbmodem1101", Some((0x303A, 0x1001)));
        a.usb.as_mut().unwrap().serial_number = Some("AB:CD".into());
        let mut b = port("/dev/cu.usbmodem1201", Some((0x303A, 0x0002)));
        b.usb.as_mut().unwrap().serial_number = Some("AB:CD".into());
        let other = port("/dev/cu.usbserial-1", Some((0x1A86, 0x7523)));
        let before = a.usb.clone();
        // same name wins
        let ports = vec![other.clone(), a.clone()];
        assert_eq!(
            match_port(&ports, "/dev/cu.usbmodem1101", before.as_ref())
                .unwrap()
                .name,
            a.name
        );
        // re-enumerated under a new name and PID (ESP32 bootloader → app)
        let ports = vec![other.clone(), b.clone()];
        assert_eq!(
            match_port(&ports, "/dev/cu.usbmodem1101", before.as_ref())
                .unwrap()
                .name,
            b.name
        );
        // a different board is never picked
        let ports = vec![other];
        assert!(match_port(&ports, "/dev/cu.usbmodem1101", before.as_ref()).is_none());
        assert!(match_port(&[], "/dev/x", None).is_none());
    }

    #[test]
    fn open_errors() {
        let (tx, _rx) = mpsc::channel(4);
        let missing = if cfg!(windows) {
            "COM250"
        } else {
            "/dev/lowlvl-does-not-exist"
        };
        let err = SerialSession::open(1, missing, 115_200, tx.clone())
            .err()
            .unwrap();
        assert!(err.starts_with(missing), "{err}");
        assert!(SerialSession::open(1, "--evil", 9600, tx).is_err());
    }

    /// End-to-end over a pseudo-terminal: bytes in both directions, then a
    /// clean close. Linux only: macOS ptys reject the speed ioctl serialport
    /// uses there (`ENOTTY`), so this runs in Linux CI.
    #[cfg(target_os = "linux")]
    #[test]
    fn session_round_trip_over_pty() {
        use serialport::SerialPort as _;
        use std::io::{Read as _, Write as _};
        let (mut master, slave) = serialport::TTYPort::pair().expect("pty pair");
        let path = slave.name().expect("slave path");
        drop(slave);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (tx, mut rx) = mpsc::channel(64);
            let session = SerialSession::open(7, &path, 115_200, tx).expect("open pty");
            master.write_all(b"hello\r\n").unwrap();
            let mut got = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(3);
            while got.len() < 7 && Instant::now() < deadline {
                if let Ok(Some(SerialEvent::Data { session, bytes })) =
                    tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
                {
                    assert_eq!(session, 7);
                    got.extend(bytes);
                }
            }
            assert_eq!(got, b"hello\r\n");
            session.write(b"ping\n".to_vec());
            master.set_timeout(Duration::from_secs(2)).unwrap();
            let mut buf = [0u8; 5];
            master.read_exact(&mut buf).unwrap();
            assert_eq!(&buf, b"ping\n");
            session.close();
        });
    }

    #[test]
    fn listing_does_not_panic() {
        // Real hardware may or may not be present; it must simply not fail hard.
        let _ = list_ports();
    }
}
