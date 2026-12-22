// SPDX-License-Identifier: Apache-2.0
//! The loopback server `lowlvl-cli` / `lowlvl-desktop` connect to.
//!
//! Binds `127.0.0.1:0` only, writes `<cache>/sim-session.json` (port, PID,
//! random token, board) and removes it on exit. Every client must send
//! `Hello` with the token as its first line within five seconds.

use crate::runner::Event;
use lowlvl_core::simlink::{
    BoardInfo, CliToSim, LineReader, PROTOCOL, Role, SimSession, SimToCli, token_matches,
};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Time a client has to send a valid `Hello`.
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
/// Connections allowed to be waiting for their `Hello` at once.
const MAX_PENDING: usize = 16;

struct Client {
    id: u64,
    stream: TcpStream,
    role: Role,
}

impl Client {
    /// Write a line; a client that no longer reads is disconnected, so that
    /// both ends notice (a partly written line cannot be continued).
    fn send(&mut self, line: &str) -> bool {
        let ok = self.stream.write_all(line.as_bytes()).is_ok();
        if !ok {
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
        }
        ok
    }
}

/// What the server reports to the application.
#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    /// A client connected or went away.
    Clients,
    /// A frame from an authenticated client.
    Msg(CliToSim),
}

pub struct LinkServer {
    pub port: u16,
    token: String,
    session_path: PathBuf,
    session: Mutex<SimSession>,
    clients: Arc<Mutex<Vec<Client>>>,
    board: Arc<Mutex<Option<BoardInfo>>>,
    /// The last `SimState` sent, for clients that connect later.
    state: Mutex<SimToCli>,
    stop: Arc<AtomicBool>,
}

/// 32 random bytes as hex.
pub fn new_token() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| format!("no system randomness: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

impl LinkServer {
    /// Start listening; frames from authenticated clients go to `inbound`.
    pub fn start(
        cache_dir: PathBuf,
        project_name: &str,
        inbound: Sender<Inbound>,
    ) -> Result<Arc<Self>, String> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
            .map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = new_token()?;
        std::fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
        let session = SimSession {
            port,
            session_token: token.clone(),
            pid: std::process::id(),
            board_name: String::new(),
            fqbn: String::new(),
            arch: String::new(),
            mcu_engine: String::new(),
            voltage: 0.0,
            project_name: project_name.to_string(),
            protocol: PROTOCOL,
        };
        let server = Arc::new(Self {
            port,
            token,
            session_path: SimSession::path(&cache_dir),
            session: Mutex::new(session),
            clients: Arc::new(Mutex::new(Vec::new())),
            board: Arc::new(Mutex::new(None)),
            state: Mutex::new(SimToCli::SimState {
                running: false,
                speed: 1.0,
                fps: 0.0,
                faults: Vec::new(),
            }),
            stop: Arc::new(AtomicBool::new(false)),
        });
        server.write_session();
        let s = server.clone();
        std::thread::Builder::new()
            .name("sim link".into())
            .spawn(move || s.accept_loop(listener, inbound))
            .map_err(|e| e.to_string())?;
        Ok(server)
    }

    fn accept_loop(self: Arc<Self>, listener: TcpListener, inbound: Sender<Inbound>) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let pending = Arc::new(AtomicUsize::new(0));
        for stream in listener.incoming() {
            if self.stop.load(Ordering::SeqCst) {
                return;
            }
            let Ok(stream) = stream else { continue };
            // loopback only, even though we never bind anything else
            if !stream.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
                continue;
            }
            // a flood of silent connections cannot pile up threads
            if pending.fetch_add(1, Ordering::SeqCst) >= MAX_PENDING {
                pending.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let id = NEXT.fetch_add(1, Ordering::SeqCst);
            let s = self.clone();
            let tx = inbound.clone();
            let p = pending.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("sim client {id}"))
                .spawn(move || s.serve(id, stream, tx, &p));
            if spawned.is_err() {
                pending.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }

    fn serve(
        self: Arc<Self>,
        id: u64,
        mut stream: TcpStream,
        inbound: Sender<Inbound>,
        pending: &AtomicUsize,
    ) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let deadline = Instant::now() + AUTH_TIMEOUT;
        let mut reader = LineReader::default();
        let mut buf = [0u8; 8192];
        let mut authed = false;
        // counted as pending until it authenticates or goes away
        let mut waiting = true;
        let done_waiting = |w: &mut bool| {
            if std::mem::take(w) {
                pending.fetch_sub(1, Ordering::SeqCst);
            }
        };
        'conn: loop {
            if !authed && Instant::now() > deadline {
                break;
            }
            let n = match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    if self.stop.load(Ordering::SeqCst) {
                        break;
                    }
                    continue;
                }
                Err(_) => break,
            };
            let Some(lines) = reader.push(&buf[..n]) else {
                break;
            };
            for line in lines {
                let Ok(msg) = serde_json::from_str::<CliToSim>(&line) else {
                    if authed {
                        continue;
                    }
                    break 'conn;
                };
                if !authed {
                    let CliToSim::Hello {
                        token,
                        role,
                        protocol,
                        ..
                    } = &msg
                    else {
                        break 'conn;
                    };
                    if !token_matches(&self.token, token) || *protocol != PROTOCOL {
                        break 'conn;
                    }
                    authed = true;
                    done_waiting(&mut waiting);
                    let Ok(w) = stream.try_clone() else {
                        break 'conn;
                    };
                    let _ = w.set_write_timeout(Some(Duration::from_millis(500)));
                    if let Ok(mut c) = self.clients.lock() {
                        c.push(Client {
                            id,
                            stream: w,
                            role: *role,
                        });
                    }
                    let board = self.board.lock().ok().and_then(|b| b.clone());
                    if let Some(board) = board {
                        self.send_to(id, &SimToCli::BoardHello { board });
                    }
                    // always an answer, even with no board placed
                    let state = self.state.lock().map(|s| s.clone());
                    if let Ok(state) = state {
                        self.send_to(id, &state);
                    }
                    let _ = inbound.send(Inbound::Clients);
                    continue;
                }
                if inbound.send(Inbound::Msg(msg)).is_err() {
                    break 'conn;
                }
            }
            if self.stop.load(Ordering::SeqCst) {
                break 'conn;
            }
        }
        done_waiting(&mut waiting);
        self.drop_client(id);
        if authed {
            let _ = inbound.send(Inbound::Clients);
        }
    }

    fn drop_client(&self, id: u64) {
        if let Ok(mut c) = self.clients.lock() {
            c.retain(|c| c.id != id);
        }
    }

    pub fn clients(&self) -> usize {
        self.clients.lock().map(|c| c.len()).unwrap_or(0)
    }

    fn send_to(&self, id: u64, frame: &SimToCli) {
        let line = frame.to_line();
        if let Ok(mut c) = self.clients.lock() {
            c.retain_mut(|c| c.id != id || c.send(&line));
        }
    }

    /// Send a frame to every client. Serial data and probe samples go only
    /// to serial-monitor clients; everything else goes to all of them.
    pub fn broadcast(&self, frame: &SimToCli) {
        if let (SimToCli::SimState { .. }, Ok(mut s)) = (frame, self.state.lock()) {
            *s = frame.clone();
        }
        let line = frame.to_line();
        if let Ok(mut c) = self.clients.lock() {
            c.retain_mut(|c| {
                let wanted = match frame {
                    SimToCli::SerialRx { .. } | SimToCli::ProbeSample { .. } => {
                        c.role == Role::Serial
                    }
                    _ => true,
                };
                !wanted || c.send(&line)
            });
        }
    }

    /// Board changed: update the session file and tell every client.
    pub fn set_board(&self, board: Option<BoardInfo>) {
        if let Ok(mut b) = self.board.lock() {
            if *b == board {
                return;
            }
            *b = board.clone();
        }
        if let Ok(mut s) = self.session.lock() {
            let b = board.clone().unwrap_or_default();
            s.arch = b.arch().to_string();
            s.board_name = b.board_name;
            s.fqbn = b.fqbn;
            s.mcu_engine = b.engine;
            s.voltage = b.voltage;
        }
        self.write_session();
        // an empty name means that no board is placed any more
        self.broadcast(&SimToCli::BoardChanged {
            board: board.unwrap_or_default(),
        });
    }

    pub fn set_project_name(&self, name: &str) {
        if let Ok(mut s) = self.session.lock() {
            if s.project_name == name {
                return;
            }
            s.project_name = name.to_string();
        }
        self.write_session();
    }

    fn write_session(&self) {
        let Ok(s) = self.session.lock() else { return };
        let tmp = self.session_path.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        // owner-only from the first byte: the file holds the token
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let written = opts
            .open(&tmp)
            .and_then(|mut f| f.write_all(s.to_json().as_bytes()));
        if written.is_ok() {
            let _ = std::fs::rename(&tmp, &self.session_path);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Remove the session file (if it is still ours) and stop serving.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(src) = std::fs::read_to_string(&self.session_path)
            && SimSession::parse(&src).is_some_and(|s| s.session_token == self.token)
        {
            let _ = std::fs::remove_file(&self.session_path);
        }
        if let Ok(mut c) = self.clients.lock() {
            for c in c.iter() {
                let _ = c.stream.shutdown(std::net::Shutdown::Both);
            }
            c.clear();
        }
        // unblock accept()
        let _ = TcpStream::connect_timeout(
            &SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port).into(),
            Duration::from_millis(200),
        );
    }
}

/// The server events are forwarded to; `None` while disconnected.
pub type LinkSlot = Arc<Mutex<Option<Arc<LinkServer>>>>;

/// Forward simulation events to whichever server is in `slot`; probe
/// samples are thinned to one per millisecond of simulated time.
pub fn pump(events: Receiver<Event>, slot: LinkSlot) {
    let _ = std::thread::Builder::new()
        .name("sim link pump".into())
        .spawn(move || {
            let mut last_probe = f64::MIN;
            let mut board = None;
            for ev in events {
                if let Event::Board(b) = &ev {
                    board = b.clone();
                }
                let Some(server) = slot.lock().ok().and_then(|s| s.clone()) else {
                    continue;
                };
                match ev {
                    Event::Serial(data) => server.broadcast(&SimToCli::SerialRx { data }),
                    Event::Probe { t_ms, channels } => {
                        if t_ms - last_probe >= 1.0 || t_ms < last_probe {
                            last_probe = t_ms;
                            server.broadcast(&SimToCli::ProbeSample { t_ms, channels });
                        }
                    }
                    Event::State {
                        running,
                        speed,
                        fps,
                        faults,
                    } => server.broadcast(&SimToCli::SimState {
                        running,
                        speed,
                        fps,
                        faults,
                    }),
                    Event::Flashed { ok, message } => {
                        server.broadcast(&SimToCli::Flashed { ok, message })
                    }
                    Event::Board(_) => {}
                }
                // a freshly connected server learns the board from here too
                server.set_board(board.clone());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;

    fn hello(token: &str, role: Role) -> String {
        CliToSim::Hello {
            token: token.into(),
            client: "test".into(),
            role,
            protocol: PROTOCOL,
        }
        .to_line()
    }

    #[test]
    fn session_file_is_private_and_garbage_first_closes_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::channel();
        let server = LinkServer::start(dir.path().to_path_buf(), "p", tx).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(SimSession::path(dir.path()))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(!dir.path().join("sim-session.json.tmp").exists());
        let mut c = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        c.write_all(b"{\"type\":\"SerialTx\",\"data\":[1]}\n")
            .unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut b = [0u8; 8];
        assert!(matches!(c.read(&mut b), Ok(0) | Err(_)));
        assert_eq!(server.clients(), 0);
        server.shutdown();
        assert!(!SimSession::path(dir.path()).exists());
    }

    #[test]
    fn handshake_board_frames_and_session_file() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let server = LinkServer::start(dir.path().to_path_buf(), "demo", tx).unwrap();
        let session =
            SimSession::parse(&std::fs::read_to_string(SimSession::path(dir.path())).unwrap())
                .unwrap();
        assert_eq!(session.port, server.port);
        assert_eq!(session.pid, std::process::id());
        let board = BoardInfo {
            board_name: "Arduino UNO R3".into(),
            fqbn: "arduino:avr:uno".into(),
            engine: "avr8".into(),
            voltage: 5.0,
        };
        server.set_board(Some(board.clone()));
        let s2 = SimSession::parse(&std::fs::read_to_string(SimSession::path(dir.path())).unwrap())
            .unwrap();
        assert_eq!(s2.board_name, "Arduino UNO R3");

        // a wrong token is dropped without a reply
        let mut bad = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        bad.write_all(hello("00", Role::Control).as_bytes())
            .unwrap();
        bad.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut b = [0u8; 16];
        assert!(matches!(bad.read(&mut b), Ok(0) | Err(_)));

        let mut good = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        good.write_all(hello(&session.session_token, Role::Serial).as_bytes())
            .unwrap();
        good.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut r = BufReader::new(good.try_clone().unwrap());
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        assert_eq!(
            serde_json::from_str::<SimToCli>(&line).unwrap(),
            SimToCli::BoardHello { board }
        );

        line.clear();
        r.read_line(&mut line).unwrap();
        assert!(line.contains("SimState"), "{line}");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Inbound::Clients
        );

        good.write_all(
            CliToSim::SerialTx {
                data: b"hi".to_vec(),
            }
            .to_line()
            .as_bytes(),
        )
        .unwrap();
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            got,
            Inbound::Msg(CliToSim::SerialTx {
                data: b"hi".to_vec()
            })
        );

        server.broadcast(&SimToCli::SerialRx {
            data: b"ok".to_vec(),
        });
        line.clear();
        r.read_line(&mut line).unwrap();
        assert_eq!(
            serde_json::from_str::<SimToCli>(&line).unwrap(),
            SimToCli::SerialRx {
                data: b"ok".to_vec()
            }
        );

        server.shutdown();
        assert!(!SimSession::path(dir.path()).exists());
    }

    #[test]
    fn a_client_is_answered_without_a_board_and_told_when_it_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let server = LinkServer::start(dir.path().to_path_buf(), "demo", tx).unwrap();
        let state = SimToCli::SimState {
            running: true,
            speed: 0.5,
            fps: 60.0,
            faults: vec!["short".into()],
        };
        server.broadcast(&state);
        let mut c = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        c.write_all(hello(&server.token, Role::Control).as_bytes())
            .unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut r = BufReader::new(c.try_clone().unwrap());
        let mut next = || {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            serde_json::from_str::<SimToCli>(&line).unwrap()
        };
        assert_eq!(next(), state);
        let board = BoardInfo {
            board_name: "Arduino UNO R3".into(),
            ..Default::default()
        };
        server.set_board(Some(board.clone()));
        assert_eq!(next(), SimToCli::BoardChanged { board });
        server.set_board(None);
        assert_eq!(
            next(),
            SimToCli::BoardChanged {
                board: BoardInfo::default()
            }
        );
        let five = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(five).unwrap(), Inbound::Clients);
        c.shutdown(std::net::Shutdown::Both).unwrap();
        assert_eq!(rx.recv_timeout(five).unwrap(), Inbound::Clients);
        assert_eq!(server.clients(), 0);
        server.shutdown();
    }
}
