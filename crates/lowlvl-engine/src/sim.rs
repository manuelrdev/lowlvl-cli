// SPDX-License-Identifier: Apache-2.0
//! The client side of the `lowlvl-sim` loopback link.
//!
//! [`Control::spawn`] watches `<cache>/sim-session.json`. When a live
//! simulator appears (its PID is running and its port answers the token
//! handshake) it keeps one control connection open and publishes the
//! simulated board as a port named `sim://127.0.0.1:<port>`, which
//! [`crate::serial::list_ports`] then lists like any USB board. A serial
//! monitor on that port opens its own connection ([`open_serial`]).

use crate::proc::BackgroundCommand;
use crate::serial::{PortInfo, SerialEvent};
use lowlvl_core::simlink::{
    BoardInfo, CliToSim, LineReader, PROTOCOL, Role, SimSession, SimToCli, sim_port,
};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::mpsc;

/// Attempts to connect to a session before it is ignored.
const CONNECT_ATTEMPTS: u32 = 5;

/// Port kind shown in pickers and on Home.
pub const KIND: &str = "Simulator";

/// The simulator the control link is connected to.
#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub session: SimSession,
    pub board: Option<BoardInfo>,
}

impl Live {
    pub fn port_name(&self) -> String {
        self.session.port_name()
    }

    /// The placed board changed; an empty name means there is none.
    pub fn set_board(&mut self, board: Option<BoardInfo>) {
        self.board = board.filter(|b| !b.board_name.is_empty());
        // the session file described the board at connection time
        let b = self.board.clone().unwrap_or_default();
        self.session.arch = b.arch().to_string();
        self.session.board_name = b.board_name;
        self.session.fqbn = b.fqbn;
        self.session.mcu_engine = b.engine;
        self.session.voltage = b.voltage;
    }

    pub fn board_name(&self) -> String {
        match &self.board {
            Some(b) => b.board_name.clone(),
            None if !self.session.board_name.is_empty() => self.session.board_name.clone(),
            None => "no board placed".into(),
        }
    }

    pub fn fqbn(&self) -> String {
        self.board
            .as_ref()
            .map(|b| b.fqbn.clone())
            .unwrap_or_else(|| self.session.fqbn.clone())
    }

    /// `avr8` boards run real `.hex` images; the rest use the virtual HAL.
    pub fn engine(&self) -> String {
        self.board
            .as_ref()
            .map(|b| b.engine.clone())
            .unwrap_or_else(|| self.session.mcu_engine.clone())
    }
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

/// The simulator currently connected, if any.
pub fn live() -> Option<Live> {
    LIVE.lock().ok().and_then(|l| l.clone())
}

fn set_live(v: Option<Live>) {
    if let Ok(mut l) = LIVE.lock() {
        *l = v;
    }
}

/// The simulated board as a port entry.
pub fn port_info() -> Option<PortInfo> {
    let l = live()?;
    Some(PortInfo {
        name: l.port_name(),
        usb: None,
        kind: KIND,
        chip: Some("lowlvl-sim"),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum SimEvent {
    Connected(Live),
    Board(Option<BoardInfo>),
    Theme(String),
    Flashed { ok: bool, message: String },
    Disconnected,
}

/// The control link; dropping it closes the connection.
pub struct Control {
    tx: std_mpsc::Sender<CliToSim>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Control {
    pub fn spawn(cache_dir: PathBuf, on: impl Fn(SimEvent) + Send + 'static) -> Self {
        let (tx, rx) = std_mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("lowlvl-sim link".into())
            .spawn(move || control_loop(&cache_dir, &rx, &stop2, &on))
            .ok();
        Self { tx, stop, thread }
    }

    /// Send a frame (dropped while no simulator is connected).
    pub fn send(&self, msg: CliToSim) {
        if live().is_some() {
            let _ = self.tx.send(msg);
        }
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        set_live(None);
    }
}

/// Start lowlvl-sim (a GUI app) if it is installed.
pub fn launch() -> Result<PathBuf, String> {
    let bin = lowlvl_core::paths::find_companion_binary("lowlvl-sim", None).ok_or(
        "lowlvl-sim is not installed (it ships next to lowlvl-cli in the release archives)",
    )?;
    std::process::Command::new(&bin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .no_console()
        .spawn()
        .map(|_| bin)
        .map_err(|e| format!("cannot start lowlvl-sim: {e}"))
}

/// Is a process with this PID running? Checked once per new session file.
pub fn pid_alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        std::process::Command::new("tasklist")
            .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
            .no_console()
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")))
    }
}

/// Read a session file; `None` if missing, malformed or its process is gone.
pub fn read_session(cache_dir: &Path) -> Option<SimSession> {
    let text = std::fs::read_to_string(SimSession::path(cache_dir)).ok()?;
    SimSession::parse(&text).filter(|s| pid_alive(s.pid))
}

/// Connect to a session and complete the handshake.
fn connect(s: &SimSession, role: Role) -> std::io::Result<TcpStream> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, s.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))?;
    stream.set_nodelay(true)?;
    let hello = CliToSim::Hello {
        token: s.session_token.clone(),
        client: format!("lowlvl-cli {}", env!("CARGO_PKG_VERSION")),
        role,
        protocol: PROTOCOL,
    };
    stream.write_all(hello.to_line().as_bytes())?;
    Ok(stream)
}

fn control_loop(
    cache_dir: &Path,
    rx: &std_mpsc::Receiver<CliToSim>,
    stop: &AtomicBool,
    on: &dyn Fn(SimEvent),
) {
    // the token of a session we gave up on (stale file, refused handshake)
    let mut rejected: Option<String> = None;
    // failed attempts at the current session; a busy simulator gets a few
    let mut failed = 0;
    while !stop.load(Ordering::SeqCst) {
        let raw = std::fs::read_to_string(SimSession::path(cache_dir)).ok();
        let session = raw
            .as_deref()
            .and_then(SimSession::parse)
            .filter(|s| rejected.as_ref() != Some(&s.session_token));
        let Some(session) = session else {
            sleep_unless(stop, Duration::from_secs(1));
            continue;
        };
        if !pid_alive(session.pid) {
            // left behind by a crash; do not look the process up again
            rejected = Some(session.session_token);
            continue;
        }
        match connect(&session, Role::Control) {
            Ok(stream) => {
                let mut live = Live {
                    session: session.clone(),
                    board: None,
                };
                let unanswered = run_control(stream, &mut live, rx, stop, on);
                set_live(None);
                while rx.try_recv().is_ok() {}
                if unanswered {
                    failed += 1;
                } else {
                    failed = 0;
                    on(SimEvent::Disconnected);
                }
            }
            Err(_) => failed += 1,
        }
        if failed >= CONNECT_ATTEMPTS {
            rejected = Some(session.session_token);
            failed = 0;
        }
        sleep_unless(stop, Duration::from_millis(500));
    }
}

/// Serve one connection; true if it closed before the simulator answered.
fn run_control(
    mut stream: TcpStream,
    live: &mut Live,
    rx: &std_mpsc::Receiver<CliToSim>,
    stop: &AtomicBool,
    on: &dyn Fn(SimEvent),
) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut reader = LineReader::default();
    let mut buf = [0u8; 8192];
    let mut answered = false;
    while !stop.load(Ordering::SeqCst) {
        while let Ok(msg) = rx.try_recv() {
            if stream.write_all(msg.to_line().as_bytes()).is_err() {
                return !answered;
            }
        }
        let n = match stream.read(&mut buf) {
            Ok(0) => return !answered,
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => return !answered,
        };
        let Some(lines) = reader.push(&buf[..n]) else {
            return !answered;
        };
        for line in lines {
            let Ok(frame) = serde_json::from_str::<SimToCli>(&line) else {
                continue;
            };
            match frame {
                SimToCli::BoardHello { board } => {
                    live.set_board(Some(board));
                    set_live(Some(live.clone()));
                    if !answered {
                        answered = true;
                        on(SimEvent::Connected(live.clone()));
                    } else {
                        on(SimEvent::Board(live.board.clone()));
                    }
                }
                SimToCli::BoardChanged { board } => {
                    live.set_board(Some(board));
                    set_live(Some(live.clone()));
                    on(SimEvent::Board(live.board.clone()));
                }
                SimToCli::ThemeSync { theme } => on(SimEvent::Theme(theme)),
                SimToCli::Flashed { ok, message } => on(SimEvent::Flashed { ok, message }),
                SimToCli::SimState { .. } => {
                    if !answered {
                        answered = true;
                        set_live(Some(live.clone()));
                        on(SimEvent::Connected(live.clone()));
                    }
                }
                SimToCli::SerialRx { .. } | SimToCli::ProbeSample { .. } => {}
            }
        }
    }
    false
}

fn sleep_unless(stop: &AtomicBool, d: Duration) {
    let step = Duration::from_millis(50);
    let mut left = d;
    while !stop.load(Ordering::SeqCst) && !left.is_zero() {
        let s = left.min(step);
        std::thread::sleep(s);
        left -= s;
    }
}

/// Commands a serial monitor sends to the simulated board.
pub(crate) enum SerialCmd {
    Write(Vec<u8>),
    Baud(u32),
}

/// Open a serial monitor on a `sim://` port. Probe samples arrive as
/// plotter lines (`CH1:2.880 CH2:…`) in [`SerialEvent::Plot`].
pub(crate) fn open_serial(
    id: u64,
    port: &str,
    baud: u32,
    events: mpsc::Sender<SerialEvent>,
    commands: std_mpsc::Receiver<SerialCmd>,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<()>, String> {
    let live = live().ok_or_else(|| format!("{port}: lowlvl-sim is not running"))?;
    if sim_port(port) != Some(live.session.port) {
        return Err(format!("{port}: that simulator session has ended"));
    }
    let mut stream = connect(&live.session, Role::Serial).map_err(|e| format!("{port}: {e}"))?;
    let _ = stream.write_all(CliToSim::SetBaud { baud }.to_line().as_bytes());
    let _ = stream.set_read_timeout(Some(Duration::from_millis(20)));
    std::thread::Builder::new()
        .name(format!("serial {port}"))
        .spawn(move || serial_loop(id, stream, &commands, &stop, &events))
        .map_err(|e| e.to_string())
}

fn serial_loop(
    id: u64,
    mut stream: TcpStream,
    commands: &std_mpsc::Receiver<SerialCmd>,
    stop: &AtomicBool,
    events: &mpsc::Sender<SerialEvent>,
) {
    let mut reader = LineReader::default();
    let mut buf = [0u8; 16 * 1024];
    let mut dropped = 0u64;
    let mut reason = None;
    'outer: while !stop.load(Ordering::SeqCst) {
        while let Ok(cmd) = commands.try_recv() {
            let frame = match cmd {
                SerialCmd::Write(data) => CliToSim::SerialTx { data },
                SerialCmd::Baud(baud) => CliToSim::SetBaud { baud },
            };
            if let Err(e) = stream.write_all(frame.to_line().as_bytes()) {
                reason = Some(e.to_string());
                break 'outer;
            }
        }
        let n = match stream.read(&mut buf) {
            Ok(0) => {
                reason = Some("lowlvl-sim closed the link".into());
                break;
            }
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(e) => {
                reason = Some(e.to_string());
                break;
            }
        };
        let Some(lines) = reader.push(&buf[..n]) else {
            reason = Some("oversized frame from lowlvl-sim".into());
            break;
        };
        for line in lines {
            let ev = match serde_json::from_str::<SimToCli>(&line) {
                Ok(SimToCli::SerialRx { data }) => SerialEvent::Data {
                    session: id,
                    bytes: data,
                },
                Ok(SimToCli::ProbeSample { channels, .. }) => match plot_line(&channels) {
                    Some(line) => SerialEvent::Plot { session: id, line },
                    None => continue,
                },
                _ => continue,
            };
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
            match events.try_send(ev) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(SerialEvent::Data { bytes, .. })) => {
                    dropped += bytes.len() as u64
                }
                Err(mpsc::error::TrySendError::Full(_)) => {}
                Err(mpsc::error::TrySendError::Closed(_)) => return,
            }
        }
    }
    if !stop.load(Ordering::SeqCst) || reason.is_some() {
        let _ = events.blocking_send(SerialEvent::Closed {
            session: id,
            reason,
        });
    }
}

/// `CH1:2.880 CH3:0.000` for the channels that have a probe.
pub fn plot_line(channels: &[Option<f32>; 4]) -> Option<String> {
    let parts: Vec<String> = channels
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|v| format!("CH{}:{v:.3}", i + 1)))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn probe_samples_become_plotter_lines() {
        assert_eq!(
            plot_line(&[Some(2.88), None, Some(0.0), None]).as_deref(),
            Some("CH1:2.880 CH3:0.000")
        );
        assert_eq!(plot_line(&[None; 4]), None);
    }

    #[test]
    fn this_process_is_alive_and_pid_zero_is_rejected_by_parse() {
        assert!(pid_alive(std::process::id()));
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(SimSession::path(dir.path()), "{\"port\":1,\"pid\":0}").unwrap();
        assert!(read_session(dir.path()).is_none());
    }

    #[test]
    fn a_removed_board_is_not_shown_from_the_session_file() {
        let mut l = Live {
            session: SimSession {
                port: 1,
                session_token: "ab".repeat(16),
                pid: 1,
                board_name: "Arduino UNO R3".into(),
                fqbn: "arduino:avr:uno".into(),
                arch: "avr".into(),
                mcu_engine: "avr8".into(),
                voltage: 5.0,
                project_name: "t".into(),
                protocol: PROTOCOL,
            },
            board: None,
        };
        assert_eq!(l.board_name(), "Arduino UNO R3");
        l.set_board(Some(BoardInfo::default()));
        assert_eq!(l.board, None);
        assert_eq!(l.board_name(), "no board placed");
        assert_eq!((l.fqbn(), l.engine()), (String::new(), String::new()));
    }

    /// A fake simulator: the control link connects, learns the board, sends
    /// frames, and the serial link turns SerialRx/ProbeSample into events.
    #[test]
    fn control_and_serial_links_talk_to_a_simulator() {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let session = SimSession {
            port: listener.local_addr().unwrap().port(),
            session_token: "cd".repeat(16),
            pid: std::process::id(),
            board_name: "Arduino UNO R3".into(),
            fqbn: "arduino:avr:uno".into(),
            arch: "avr".into(),
            mcu_engine: "avr8".into(),
            voltage: 5.0,
            project_name: "t".into(),
            protocol: PROTOCOL,
        };
        std::fs::write(SimSession::path(dir.path()), session.to_json()).unwrap();
        let token = session.session_token.clone();
        let server = std::thread::spawn(move || {
            let mut got = Vec::new();
            for _ in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                let mut line = String::new();
                let mut r = std::io::BufReader::new(s.try_clone().unwrap());
                std::io::BufRead::read_line(&mut r, &mut line).unwrap();
                let CliToSim::Hello { token: t, role, .. } = serde_json::from_str(&line).unwrap()
                else {
                    panic!("no hello")
                };
                assert_eq!(t, token);
                let board = BoardInfo {
                    board_name: "Arduino UNO R3".into(),
                    fqbn: "arduino:avr:uno".into(),
                    engine: "avr8".into(),
                    voltage: 5.0,
                };
                if role == Role::Control {
                    s.write_all(SimToCli::BoardHello { board }.to_line().as_bytes())
                        .unwrap();
                    line.clear();
                    std::io::BufRead::read_line(&mut r, &mut line).unwrap();
                    got.push(line.clone());
                    s.write_all(
                        SimToCli::Flashed {
                            ok: true,
                            message: "ok".into(),
                        }
                        .to_line()
                        .as_bytes(),
                    )
                    .unwrap();
                    std::mem::forget(s);
                } else {
                    line.clear();
                    std::io::BufRead::read_line(&mut r, &mut line).unwrap(); // SetBaud
                    s.write_all(
                        SimToCli::SerialRx {
                            data: b"hi\n".to_vec(),
                        }
                        .to_line()
                        .as_bytes(),
                    )
                    .unwrap();
                    s.write_all(
                        SimToCli::ProbeSample {
                            t_ms: 1.0,
                            channels: [Some(1.5), None, None, None],
                        }
                        .to_line()
                        .as_bytes(),
                    )
                    .unwrap();
                    line.clear();
                    std::io::BufRead::read_line(&mut r, &mut line).unwrap();
                    got.push(line.clone());
                }
            }
            got
        });
        let (etx, erx) = std_mpsc::channel();
        let control = Control::spawn(dir.path().to_path_buf(), move |e| {
            let _ = etx.send(e);
        });
        let ev = erx.recv_timeout(Duration::from_secs(5)).unwrap();
        let SimEvent::Connected(l) = ev else {
            panic!("{ev:?}")
        };
        assert_eq!(l.board_name(), "Arduino UNO R3");
        assert_eq!(
            port_info().unwrap().name,
            format!("sim://127.0.0.1:{}", session.port)
        );
        control.send(CliToSim::SimControl {
            action: lowlvl_core::simlink::SimAction::Reset,
        });
        assert_eq!(
            erx.recv_timeout(Duration::from_secs(5)).unwrap(),
            SimEvent::Flashed {
                ok: true,
                message: "ok".into()
            }
        );

        let (stx, mut srx) = mpsc::channel(16);
        let mut s = crate::serial::SerialSession::open(7, &session.port_name(), 9600, stx).unwrap();
        let first = srx.blocking_recv().unwrap();
        assert!(
            matches!(first, SerialEvent::Data { session: 7, ref bytes } if bytes == b"hi\n"),
            "{first:?}"
        );
        let second = srx.blocking_recv().unwrap();
        assert!(
            matches!(second, SerialEvent::Plot { session: 7, ref line } if line == "CH1:1.500"),
            "{second:?}"
        );
        s.write(b"x".to_vec());
        let got = server.join().unwrap();
        assert!(got[0].contains("SimControl"), "{got:?}");
        assert!(got[1].contains("SerialTx"), "{got:?}");
        s.set_baud(115_200);
        drop(s);
        drop(control);
        assert!(live().is_none());
    }
}
