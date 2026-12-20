// SPDX-License-Identifier: Apache-2.0
//! On-demand loopback transport. Only the IDE opens a serial device.
use crate::{app::App, workspace::Content};
use lowlvl_core::serial::{LineAssembler, plot::parse_line};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{broadcast, mpsc},
};

#[derive(Serialize, Deserialize)]
struct Session {
    port: u16,
    session_token: String,
    board: String,
    serial_port: String,
    baud: u32,
    theme: String,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
enum Message {
    Sample {
        t_ms: u64,
        channels: Vec<(Option<String>, f64)>,
    },
    Status {
        connected: bool,
        baud: u32,
        board: String,
        port: String,
        baud_match: bool,
    },
    UploadState {
        active: bool,
        target: String,
        result: Option<String>,
    },
    EventMarker {
        t_ms: u64,
        label: String,
    },
    ThemeSync {
        theme_name: String,
    },
    SetBaud(u32),
    SetBaudMatch(bool),
    SendTx(String),
}
fn encode(msg: &Message) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(msg).expect("serializable message");
    bytes.push(b'\n');
    bytes
}
async fn receive<R: tokio::io::AsyncBufRead + Unpin>(r: &mut R) -> io::Result<String> {
    let mut line = String::new();
    r.take(8192).read_line(&mut line).await?;
    if !line.ends_with('\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    line.pop();
    Ok(line)
}
fn authorized(token: &str, received: &str) -> bool {
    token.len() == 64 && token == received
}
async fn serve(
    socket: TcpStream,
    token: String,
    mut rx: broadcast::Receiver<Arc<Vec<u8>>>,
    controls: mpsc::Sender<Message>,
) -> io::Result<()> {
    let (rd, mut wr) = socket.into_split();
    let mut rd = BufReader::new(rd);
    if !authorized(
        &token,
        &tokio::time::timeout(Duration::from_secs(3), receive(&mut rd)).await??,
    ) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let read = async {
        loop {
            let msg = serde_json::from_str(&receive(&mut rd).await?)?;
            controls.send(msg).await.map_err(io::Error::other)?;
        }
    };
    let write = async {
        loop {
            match rx.recv().await {
                Ok(bytes) => wr.write_all(&bytes).await?,
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return Ok(()),
            }
        }
    };
    tokio::select! {r=read=>r,r=write=>r}
}
pub(crate) struct Hub {
    pub port: String,
    board: String,
    lines: LineAssembler,
    start: Instant,
    last: Instant,
    tx: broadcast::Sender<Arc<Vec<u8>>>,
    rx: mpsc::Receiver<Message>,
    task: tokio::task::JoinHandle<()>,
    path: PathBuf,
    token: String,
    upload: bool,
}
impl Drop for Hub {
    fn drop(&mut self) {
        self.task.abort();
        if std::fs::read(&self.path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Session>(&b).ok())
            .is_some_and(|s| s.session_token == self.token)
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
impl Hub {
    fn send(&self, msg: Message) {
        let _ = self.tx.send(Arc::new(encode(&msg)));
    }
    pub fn marker(&self, label: String) {
        self.send(Message::EventMarker {
            t_ms: self.start.elapsed().as_millis() as u64,
            label,
        });
    }
    pub fn feed(&mut self, bytes: &[u8]) {
        for line in self.lines.feed(bytes) {
            if let Some(channels) = parse_line(&line) {
                self.send(Message::Sample {
                    t_ms: self.start.elapsed().as_millis() as u64,
                    channels,
                })
            }
        }
    }
}
pub(crate) struct Peer {
    rx: mpsc::Receiver<Message>,
    tx: mpsc::Sender<Message>,
    pub connected: bool,
    board: String,
    flashing: bool,
}
impl Peer {
    pub fn baud(&self, baud: u32) {
        let _ = self.tx.try_send(Message::SetBaud(baud));
    }
}
impl App {
    pub fn host_companion(&mut self, port: &str, baud: u32) -> io::Result<PathBuf> {
        let path = self.package_root().join("cache/companion-session.json");
        if let Some(h) = &self.desk.hub
            && h.port == port
        {
            return Ok(h.path.clone());
        }
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(listener)?;
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(|e| io::Error::other(e.to_string()))?;
        let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
        let board = self
            .ports
            .iter()
            .find(|p| p.name == port)
            .map_or("Board", |p| self.board_name(p))
            .to_owned();
        let session = Session {
            port: listener.local_addr()?.port(),
            session_token: token.clone(),
            serial_port: port.into(),
            board: board.clone(),
            baud,
            theme: self.pal.theme.name.clone(),
        };
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer(tmp.as_file(), &session)?;
        tmp.persist(&path).map_err(|e| e.error)?;
        let (tx, _) = broadcast::channel(256);
        let stream = tx.clone();
        let (controls, rx) = mpsc::channel(16);
        let task = tokio::spawn(async move {
            let mut clients = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                Ok((socket,_))=listener.accept(),if clients.len()<8=>{clients.spawn(serve(socket,session.session_token.clone(),stream.subscribe(),controls.clone()));}
                _=clients.join_next(),if !clients.is_empty()=>{}
                else=>break
                }
            }
        });
        self.desk.hub = Some(Hub {
            port: port.into(),
            board,
            start: Instant::now(),
            last: Instant::now() - Duration::from_secs(1),
            lines: Default::default(),
            tx,
            rx,
            task,
            path: path.clone(),
            token,
            upload: false,
        });
        Ok(path)
    }
    pub fn poll_hub(&mut self) {
        let Some(mut h) = self.desk.hub.take() else {
            return;
        };
        for _ in 0..16 {
            let Ok(msg) = h.rx.try_recv() else { break };
            match msg {
                Message::SetBaud(b) if (300..=4_000_000).contains(&b) => {
                    self.set_baud(&h.port, &b.to_string())
                }
                Message::SendTx(text) if text.len() <= 512 => {
                    if let Some(s) = self.serial.get(&h.port) {
                        s.session.write(text.into_bytes());
                        h.marker("TX".into())
                    }
                }
                Message::SetBaudMatch(auto) => {
                    use lowlvl_core::config::BaudMatch;
                    self.config.plotter.baud_match = if auto {
                        BaudMatch::Auto
                    } else {
                        BaudMatch::Manual
                    };
                    self.sync_baud(&h.port);
                }
                _ => {}
            }
        }
        let upload = self.handoff.as_ref().is_some_and(|s| s.port == h.port);
        if upload != h.upload || h.last.elapsed() >= Duration::from_millis(500) {
            if !upload && h.upload {
                h.marker("Upload finished".into());
            }
            h.upload = upload;
            h.last = Instant::now();
            h.send(Message::UploadState {
                active: upload,
                target: h.port.clone(),
                result: None,
            });
            h.send(Message::ThemeSync {
                theme_name: self.pal.theme.name.clone(),
            });
            h.send(Message::Status {
                connected: self.serial.contains_key(&h.port),
                baud: self.serial.get(&h.port).map_or(0, |s| s.session.baud),
                port: h.port.clone(),
                board: h.board.clone(),
                baud_match: self.config.plotter.baud_match == lowlvl_core::config::BaudMatch::Auto,
            });
        }
        self.desk.hub = Some(h);
    }
    pub fn join_companion(&mut self, path: &Path) -> io::Result<()> {
        let s: Session = serde_json::from_reader(std::fs::File::open(path)?)?;
        let (tx, mut controls) = mpsc::channel::<Message>(16);
        let (frames, rx) = mpsc::channel(256);
        tokio::spawn(async move {
            let socket = TcpStream::connect(("127.0.0.1", s.port)).await?;
            let (rd, mut wr) = socket.into_split();
            let mut rd = BufReader::new(rd);
            wr.write_all(format!("{}\n", s.session_token).as_bytes())
                .await?;
            let read = async {
                loop {
                    let msg = serde_json::from_str(&receive(&mut rd).await?)?;
                    frames.send(msg).await.map_err(io::Error::other)?;
                }
            };
            let write = async {
                while let Some(m) = controls.recv().await {
                    wr.write_all(&encode(&m)).await?;
                }
                Ok::<(), io::Error>(())
            };
            tokio::select! {r=read=>r,r=write=>r}
        });
        self.desk.peer = Some(Peer {
            rx,
            tx,
            connected: false,
            board: s.board,
            flashing: false,
        });
        self.config.plotter_mode = lowlvl_core::config::PlotMode::Advanced;
        self.start_plot(s.serial_port, s.baud)
    }
    pub fn poll_peer(&mut self) {
        let Some(peer) = &mut self.desk.peer else {
            return;
        };
        let Content::Plot(v) = &mut self.ws.active_mut().content else {
            return;
        };
        let mut theme = None;
        for _ in 0..256 {
            match peer.rx.try_recv() {
                Ok(Message::Sample { channels, t_ms }) if !v.paused => {
                    v.data.push_fields(t_ms as f64, channels);
                    v.pause_on_trigger();
                }
                Ok(Message::EventMarker { t_ms, label }) => {
                    v.scope.marker = Some((t_ms as f64, label));
                }
                Ok(Message::Status {
                    connected,
                    baud,
                    baud_match,
                    ..
                }) => {
                    peer.connected = connected;
                    if baud > 0 {
                        v.baud = baud;
                    }
                    v.auto_baud = baud_match;
                }
                Ok(Message::ThemeSync { theme_name }) => theme = Some(theme_name),
                Ok(Message::UploadState { active, .. }) => peer.flashing = active,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    self.quit = true;
                    break;
                }
                Err(_) => break,
                _ => {}
            }
        }
        v.linked = Some(if peer.flashing {
            "Flashing...".into()
        } else {
            format!("LINKED TO IDE · {}", peer.board)
        });
        if let Some(name) = theme
            && name != self.pal.theme.name
        {
            self.apply_theme_name(&name);
        }
        if self
            .status
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed().as_secs() > 4)
        {
            self.status = None;
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn bounded_frames_and_auth() {
        let key = "a".repeat(64);
        assert!(authorized(&key, &key));
        assert!(!authorized(&key, "bad"));
        for msg in [
            Message::Sample {
                t_ms: 50,
                channels: vec![(Some("sin".into()), -0.125)],
            },
            Message::EventMarker {
                t_ms: 55,
                label: "TX".into(),
            },
            Message::UploadState {
                active: true,
                target: "COM12".into(),
                result: None,
            },
        ] {
            let bytes = encode(&msg);
            let line = receive(&mut &bytes[..]).await.unwrap();
            assert_eq!(serde_json::from_str::<Message>(&line).unwrap(), msg);
        }
        assert!(receive(&mut &[b'x'; 8193][..]).await.is_err());
    }
}
