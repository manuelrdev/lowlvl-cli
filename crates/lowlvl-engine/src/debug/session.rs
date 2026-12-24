// SPDX-License-Identifier: Apache-2.0
//! Drives one debugger process (MI or DAP) for the IDE.

use super::mi::{self, AsyncKind, Record, StreamKind, Value};
use super::{Backend, Command, DebugEvent, Frame, LIST_MAX, Var, clip, dap};
use crate::proc::ToolCommand;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

/// A running debug session. Dropping it stops the debugger and the program.
pub struct DebugSession {
    tx: UnboundedSender<Command>,
    pub backend: &'static str,
}

impl DebugSession {
    /// Queue a command; `false` once the session has ended.
    pub fn send(&self, c: Command) -> bool {
        self.tx.send(c).is_ok()
    }
}

impl Drop for DebugSession {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
    }
}

pub struct Launch<'a> {
    pub program: &'a Path,
    pub cwd: &'a Path,
    pub args: &'a [String],
    pub breakpoints: &'a [(PathBuf, Vec<u32>)],
    pub watches: Vec<String>,
}

/// Start `program` under `backend`. Events arrive on `events` until
/// [`DebugEvent::Exited`].
pub fn start(
    backend: &Backend,
    launch: Launch<'_>,
    events: UnboundedSender<DebugEvent>,
) -> Result<DebugSession, String> {
    if !launch.program.is_file() {
        return Err(format!(
            "{} does not exist; build it first",
            launch.program.display()
        ));
    }
    let (tx, rx) = mpsc::unbounded_channel();
    let label = backend.label();
    let bps: BTreeMap<PathBuf, Vec<u32>> = launch.breakpoints.iter().cloned().collect();
    let program = launch.program.to_path_buf();
    let cwd = launch.cwd.to_path_buf();
    let args = launch.args.to_vec();
    match backend {
        Backend::Gdb(p) | Backend::LldbMi(p) => {
            let gdb = matches!(backend, Backend::Gdb(_));
            let cmd = if gdb {
                ToolCommand::new(p).args(["--interpreter=mi2", "-q", "-nx"])
            } else {
                ToolCommand::new(p).arg("--interpreter")
            };
            let (child, guard) = cmd.cwd(&cwd).spawn_piped_all().map_err(|e| e.to_string())?;
            let mi = Mi {
                gdb,
                events,
                stdin: None,
                token: 0,
                pending: HashMap::new(),
                bp_numbers: BTreeMap::new(),
                bps,
                watches: launch.watches,
                frame: 0,
                reg_names: Vec::new(),
                verified: BTreeMap::new(),
            };
            tokio::spawn(async move {
                mi.run(child, rx, &program, &cwd, &args).await;
                drop(guard);
            });
        }
        Backend::LldbDap(p) => {
            let (child, guard) = ToolCommand::new(p)
                .cwd(&cwd)
                .spawn_piped_all()
                .map_err(|e| e.to_string())?;
            let d = Dap {
                bps,
                watches: launch.watches,
                ..Dap::new(events)
            };
            tokio::spawn(async move {
                d.run(child, rx, &program, &cwd, &args).await;
                drop(guard);
            });
        }
    }
    Ok(DebugSession { tx, backend: label })
}

// ---- GDB/MI -------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Pend {
    Break(PathBuf, u32),
    Stack,
    Locals,
    RegNames,
    Regs,
    Watch(usize),
    Other,
}

struct Mi {
    gdb: bool,
    events: UnboundedSender<DebugEvent>,
    stdin: Option<tokio::process::ChildStdin>,
    token: u64,
    pending: HashMap<u64, Pend>,
    /// `(file, line)` → MI breakpoint number.
    bp_numbers: BTreeMap<(PathBuf, u32), String>,
    bps: BTreeMap<PathBuf, Vec<u32>>,
    watches: Vec<String>,
    frame: u32,
    reg_names: Vec<String>,
    verified: BTreeMap<(PathBuf, u32), bool>,
}

impl Mi {
    fn emit(&self, e: DebugEvent) {
        let _ = self.events.send(e);
    }

    async fn send(&mut self, cmd: &str, pend: Pend) {
        self.token += 1;
        self.pending.insert(self.token, pend);
        if self.pending.len() > 4096 {
            self.pending.clear();
        }
        let line = format!("{}{cmd}\n", self.token);
        if let Some(w) = &mut self.stdin
            && (w.write_all(line.as_bytes()).await.is_err() || w.flush().await.is_err())
        {
            self.stdin = None;
        }
    }

    async fn insert_breakpoint(&mut self, file: &Path, line: u32) {
        let loc = mi::quote(&format!("{}:{line}", file.display()));
        self.send(
            &format!("-break-insert -f {loc}"),
            Pend::Break(file.to_path_buf(), line),
        )
        .await;
    }

    async fn refresh(&mut self) {
        self.send("-stack-list-frames 0 63", Pend::Stack).await;
        if self.reg_names.is_empty() {
            self.send("-data-list-register-names", Pend::RegNames).await;
        } else {
            self.send(
                "-data-list-register-values --skip-unavailable x",
                Pend::Regs,
            )
            .await;
        }
        self.eval_watches().await;
    }

    async fn eval_watches(&mut self) {
        for i in 0..self.watches.len() {
            let e = mi::quote(&self.watches[i]);
            self.send(&format!("-data-evaluate-expression {e}"), Pend::Watch(i))
                .await;
        }
    }

    async fn run(
        mut self,
        mut child: tokio::process::Child,
        mut rx: UnboundedReceiver<Command>,
        program: &Path,
        cwd: &Path,
        args: &[String],
    ) {
        self.stdin = child.stdin.take();
        let Some(out) = child.stdout.take() else {
            self.emit(DebugEvent::Exited(None));
            return;
        };
        let mut lines = BufReader::new(out).lines();
        let mut err_lines = child.stderr.take().map(|e| BufReader::new(e).lines());
        self.emit(DebugEvent::Started(
            if self.gdb { "GDB/MI" } else { "LLDB/MI" }.into(),
        ));
        if self.gdb {
            self.send("-gdb-set confirm off", Pend::Other).await;
            self.send("-gdb-set pagination off", Pend::Other).await;
            self.send("-gdb-set print pretty off", Pend::Other).await;
        }
        let exe = mi::quote(&program.display().to_string());
        self.send(&format!("-file-exec-and-symbols {exe}"), Pend::Other)
            .await;
        self.send(
            &format!("-environment-cd {}", mi::quote(&cwd.display().to_string())),
            Pend::Other,
        )
        .await;
        if !args.is_empty() {
            let a: Vec<String> = args.iter().map(|a| mi::quote(a)).collect();
            self.send(&format!("-exec-arguments {}", a.join(" ")), Pend::Other)
                .await;
        }
        let bps: Vec<(PathBuf, u32)> = self
            .bps
            .iter()
            .flat_map(|(f, ls)| ls.iter().map(move |l| (f.clone(), *l)))
            .collect();
        for (f, l) in bps {
            self.insert_breakpoint(&f, l).await;
        }
        self.send("-exec-run", Pend::Other).await;
        let mut kill_at: Option<tokio::time::Instant> = None;
        let mut rx_open = true;
        loop {
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(l)) => self.on_line(&l).await,
                    _ => break,
                },
                line = async {
                    match err_lines.as_mut() {
                        Some(e) => e.next_line().await,
                        None => std::future::pending().await,
                    }
                } => match line {
                    Ok(Some(l)) => self.emit(DebugEvent::Output(clip(&l), true)),
                    _ => err_lines = None,
                },
                () = async {
                    match kill_at {
                        Some(t) => tokio::time::sleep_until(t).await,
                        None => std::future::pending().await,
                    }
                } => {
                    // The debugger ignored -gdb-exit.
                    let _ = child.start_kill();
                    kill_at = None;
                }
                cmd = rx.recv(), if rx_open => {
                    let cmd = cmd.unwrap_or_else(|| {
                        rx_open = false;
                        Command::Stop
                    });
                    if cmd == Command::Stop {
                        if kill_at.is_none() {
                            self.send("-exec-interrupt", Pend::Other).await;
                            self.send("-gdb-exit", Pend::Other).await;
                            kill_at = Some(tokio::time::Instant::now() + std::time::Duration::from_secs(2));
                        }
                        continue;
                    }
                    self.on_command(cmd).await;
                }
            }
        }
        let code = match tokio::time::timeout(std::time::Duration::from_secs(3), child.wait()).await
        {
            Ok(Ok(s)) => s.code(),
            _ => {
                let _ = child.start_kill();
                None
            }
        };
        self.emit(DebugEvent::Exited(code));
    }

    async fn on_command(&mut self, cmd: Command) {
        match cmd {
            Command::Continue => self.send("-exec-continue", Pend::Other).await,
            Command::StepOver => self.send("-exec-next", Pend::Other).await,
            Command::StepInto => self.send("-exec-step", Pend::Other).await,
            Command::StepOut => self.send("-exec-finish", Pend::Other).await,
            Command::Pause => self.send("-exec-interrupt", Pend::Other).await,
            Command::SelectFrame(n) => {
                self.frame = n;
                self.send(&format!("-stack-select-frame {n}"), Pend::Other)
                    .await;
                self.send("-stack-list-variables --simple-values", Pend::Locals)
                    .await;
            }
            Command::SetWatches(w) => {
                self.watches = w;
                self.eval_watches().await;
            }
            Command::SetBreakpoints(file, lines) => {
                let old: Vec<(PathBuf, u32)> = self
                    .bp_numbers
                    .keys()
                    .filter(|(f, l)| *f == file && !lines.contains(l))
                    .cloned()
                    .collect();
                for key in old {
                    if let Some(n) = self.bp_numbers.remove(&key) {
                        self.verified.remove(&key);
                        self.send(&format!("-break-delete {n}"), Pend::Other).await;
                    }
                }
                for l in &lines {
                    if !self.bp_numbers.contains_key(&(file.clone(), *l)) {
                        self.insert_breakpoint(&file, *l).await;
                    }
                }
                self.bps.insert(file, lines);
                self.report_breakpoints();
            }
            Command::Stop => {}
        }
    }

    fn report_breakpoints(&self) {
        self.emit(DebugEvent::Breakpoints(
            self.verified
                .iter()
                .map(|((f, l), ok)| (f.clone(), *l, *ok))
                .collect(),
        ));
    }

    async fn on_line(&mut self, line: &str) {
        match mi::parse_line(line) {
            Record::Prompt => {}
            Record::Other(text) => self.emit(DebugEvent::Output(clip(&text), false)),
            Record::Stream { kind, text } => {
                let t = text.trim_end_matches('\n');
                if !t.is_empty() {
                    self.emit(DebugEvent::Output(clip(t), kind != StreamKind::Target));
                }
            }
            Record::Async {
                kind: AsyncKind::Exec,
                class,
                results,
                ..
            } => match class.as_str() {
                "running" => self.emit(DebugEvent::Running),
                "stopped" => {
                    let reason = results.str("reason").unwrap_or("paused").to_string();
                    if reason.starts_with("exited") {
                        let code = results
                            .str("exit-code")
                            .and_then(|c| i32::from_str_radix(c, 8).ok())
                            .or((reason == "exited-normally").then_some(0));
                        self.emit(DebugEvent::Output(format!("program {reason}"), true));
                        self.emit(DebugEvent::Exited(code));
                        self.send("-gdb-exit", Pend::Other).await;
                        return;
                    }
                    let frame = results.get("frame").map(|f| mi_frame(f, 0));
                    self.frame = 0;
                    self.emit(DebugEvent::Stopped { reason, frame });
                    self.refresh().await;
                }
                _ => {}
            },
            Record::Async { .. } => {}
            Record::Result {
                token,
                class,
                results,
            } => {
                let pend = token
                    .and_then(|t| self.pending.remove(&t))
                    .unwrap_or(Pend::Other);
                let error =
                    (class == "error").then(|| results.str("msg").unwrap_or("error").to_string());
                match pend {
                    Pend::Break(file, line) => {
                        if let Some(n) = results.get("bkpt").and_then(|b| b.str("number")) {
                            self.bp_numbers.insert((file.clone(), line), n.to_string());
                        }
                        self.verified.insert((file, line), error.is_none());
                        self.report_breakpoints();
                    }
                    Pend::Stack => {
                        let frames: Vec<Frame> = results
                            .get("stack")
                            .map(|s| {
                                s.items()
                                    .iter()
                                    .take(LIST_MAX)
                                    .enumerate()
                                    .map(|(i, f)| mi_frame(f, i as u32))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let any = !frames.is_empty();
                        self.emit(DebugEvent::Stack(frames));
                        if any {
                            let f = self.frame;
                            self.send(&format!("-stack-select-frame {f}"), Pend::Other)
                                .await;
                            self.send("-stack-list-variables --simple-values", Pend::Locals)
                                .await;
                        }
                    }
                    Pend::Locals => {
                        let vars = results
                            .get("variables")
                            .map(|v| {
                                v.items()
                                    .iter()
                                    .take(LIST_MAX)
                                    .map(|x| Var {
                                        name: clip(x.str("name").unwrap_or("?")),
                                        value: clip(x.str("value").unwrap_or("{…}")),
                                        ty: x.str("type").map(clip),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.emit(DebugEvent::Locals(vars));
                    }
                    Pend::RegNames => {
                        self.reg_names = results
                            .get("register-names")
                            .map(|v| {
                                v.items()
                                    .iter()
                                    .map(|n| n.as_str().unwrap_or("").to_string())
                                    .collect()
                            })
                            .unwrap_or_default();
                        if !self.reg_names.is_empty() {
                            self.send(
                                "-data-list-register-values --skip-unavailable x",
                                Pend::Regs,
                            )
                            .await;
                        }
                    }
                    Pend::Regs => {
                        let regs = results
                            .get("register-values")
                            .map(|v| {
                                v.items()
                                    .iter()
                                    .filter_map(|r| {
                                        let n: usize = r.str("number")?.parse().ok()?;
                                        let name =
                                            self.reg_names.get(n).filter(|s| !s.is_empty())?;
                                        Some(Var {
                                            name: name.clone(),
                                            value: clip(r.str("value")?),
                                            ty: None,
                                        })
                                    })
                                    .take(64)
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.emit(DebugEvent::Registers(regs));
                    }
                    Pend::Watch(i) => {
                        if i < self.watches.len() {
                            let value = error.clone().map_or_else(
                                || clip(results.str("value").unwrap_or("")),
                                |e| format!("<{}>", clip(&e)),
                            );
                            self.emit(DebugEvent::Watches(vec![Var {
                                name: self.watches[i].clone(),
                                value,
                                ty: None,
                            }]));
                        }
                    }
                    Pend::Other => {
                        if let Some(e) = &error {
                            self.emit(DebugEvent::Error(clip(e)));
                        }
                    }
                }
            }
        }
    }
}

fn mi_frame(f: &Value, fallback: u32) -> Frame {
    Frame {
        level: f
            .str("level")
            .and_then(|l| l.parse().ok())
            .unwrap_or(fallback),
        func: clip(f.str("func").unwrap_or("??")),
        file: f
            .str("fullname")
            .or_else(|| f.str("file"))
            .map(PathBuf::from),
        line: f.str("line").and_then(|l| l.parse().ok()),
        addr: f.str("addr").map(str::to_string),
    }
}

// ---- DAP (lldb-dap) ---------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum DPend {
    Init,
    Launch,
    Break(PathBuf, Vec<u32>),
    Stack,
    Scopes,
    Vars(&'static str),
    Watch(usize),
    /// Continue or a step.
    Resume,
    Other,
}

/// Why lldb-dap ended although nobody asked it to.
fn failure(ready: bool, code: Option<i32>) -> String {
    /// Windows: `STATUS_DLL_NOT_FOUND`
    const NO_DLL: i32 = 0xC000_0135_u32 as i32;
    if ready {
        return "the debugger (lldb-dap) stopped unexpectedly; start debugging again".into();
    }
    match code {
        Some(NO_DLL) => "lldb-dap cannot start because a DLL is missing. LLVM for Windows needs the Python version it was built with, in PATH. Install that version, or GDB.".into(),
        Some(c) => format!("lldb-dap cannot start (exit code {c})"),
        None => "lldb-dap cannot start".into(),
    }
}

impl DPend {
    /// Asks about the paused program.
    fn inspects(&self) -> bool {
        matches!(
            self,
            DPend::Stack | DPend::Scopes | DPend::Vars(_) | DPend::Watch(_)
        )
    }
}

/// `lldb-dap` keeps one table of variables without a lock: one thread reads it
/// for our requests, another clears it when the program resumes. A request that
/// arrives while the program runs can crash it. So the program is inspected
/// only while it is `paused`, and answers from an earlier stop lead to nothing.
struct Dap {
    events: UnboundedSender<DebugEvent>,
    stdin: Option<tokio::process::ChildStdin>,
    seq: i64,
    /// Each request with the stop it belongs to.
    pending: HashMap<i64, (u64, DPend)>,
    paused: bool,
    /// Counts stops and resumes.
    stop: u64,
    /// A resume was sent, and nothing has confirmed it yet.
    resuming: bool,
    /// This version sends `continued` events (LLVM 21 and newer do).
    confirms: bool,
    /// The debugger has answered.
    ready: bool,
    /// The user has ended the session, or the program has ended.
    ending: bool,
    bps: BTreeMap<PathBuf, Vec<u32>>,
    watches: Vec<String>,
    thread: Option<i64>,
    frames: Vec<i64>,
    frame: u32,
}

impl Dap {
    fn new(events: UnboundedSender<DebugEvent>) -> Self {
        Self {
            events,
            stdin: None,
            seq: 0,
            pending: HashMap::new(),
            paused: false,
            stop: 0,
            resuming: false,
            confirms: false,
            ready: false,
            ending: false,
            bps: BTreeMap::new(),
            watches: Vec::new(),
            thread: None,
            frames: Vec::new(),
            frame: 0,
        }
    }

    fn emit(&self, e: DebugEvent) {
        let _ = self.events.send(e);
    }

    async fn req(&mut self, command: &str, args: Json, pend: DPend) {
        self.seq += 1;
        let msg = dap::request(self.seq, command, args);
        self.write(msg, pend).await;
    }

    async fn write(&mut self, msg: Json, pend: DPend) {
        if pend.inspects() && !self.paused {
            return;
        }
        let seq = msg["seq"].as_i64().unwrap_or(self.seq);
        self.pending.insert(seq, (self.stop, pend));
        if self.pending.len() > 4096 {
            self.pending.clear();
        }
        if let Some(w) = &mut self.stdin
            && (w.write_all(&dap::frame(&msg)).await.is_err() || w.flush().await.is_err())
        {
            self.stdin = None;
        }
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.stop += 1;
        self.frame = 0;
        self.frames.clear();
    }

    async fn resume(&mut self, command: &str) {
        if !self.paused {
            return;
        }
        self.set_paused(false);
        self.resuming = true;
        let t = json!({"threadId": self.thread.unwrap_or(1)});
        self.req(command, t, DPend::Resume).await;
    }

    async fn load_stack(&mut self) {
        let t = self.thread.unwrap_or(1);
        self.req(
            "stackTrace",
            json!({"threadId": t, "levels": 64}),
            DPend::Stack,
        )
        .await;
    }

    async fn disconnect(&mut self) {
        self.ending = true;
        self.paused = false;
        self.req(
            "disconnect",
            json!({"terminateDebuggee": true}),
            DPend::Other,
        )
        .await;
    }

    fn frame_id(&self) -> Option<i64> {
        self.frames.get(self.frame as usize).copied()
    }

    async fn run(
        mut self,
        mut child: tokio::process::Child,
        mut rx: UnboundedReceiver<Command>,
        program: &Path,
        cwd: &Path,
        args: &[String],
    ) {
        self.stdin = child.stdin.take();
        let Some(mut out) = child.stdout.take() else {
            self.emit(DebugEvent::Exited(None));
            return;
        };
        self.emit(DebugEvent::Started("LLDB (DAP)".into()));
        self.seq += 1;
        self.write(dap::initialize(self.seq), DPend::Init).await;
        self.seq += 1;
        let launch = dap::launch(
            self.seq,
            &program.display().to_string(),
            &cwd.display().to_string(),
            args,
        );
        self.write(launch, DPend::Launch).await;
        let mut reader = dap::Reader::default();
        let mut buf = vec![0u8; 16 * 1024];
        let mut exit_code = None;
        let mut kill_at: Option<tokio::time::Instant> = None;
        let mut rx_open = true;
        loop {
            tokio::select! {
                n = out.read(&mut buf) => {
                    let Ok(n) = n else { break };
                    if n == 0 {
                        break;
                    }
                    reader.push(&buf[..n]);
                    while let Some(msg) = reader.next_message() {
                        match msg {
                            Ok(m) => {
                                if let Some(code) = self.on_message(m).await {
                                    exit_code = Some(code);
                                }
                            }
                            Err(e) => self.emit(DebugEvent::Error(e)),
                        }
                    }
                }
                () = async {
                    match kill_at {
                        Some(t) => tokio::time::sleep_until(t).await,
                        None => std::future::pending().await,
                    }
                } => {
                    let _ = child.start_kill();
                    kill_at = None;
                }
                cmd = rx.recv(), if rx_open => {
                    let cmd = cmd.unwrap_or_else(|| {
                        rx_open = false;
                        Command::Stop
                    });
                    if cmd == Command::Stop {
                        if kill_at.is_none() {
                            self.disconnect().await;
                            kill_at = Some(tokio::time::Instant::now() + std::time::Duration::from_secs(2));
                        }
                        continue;
                    }
                    self.on_command(cmd).await;
                }
            }
        }
        let status = tokio::time::timeout(std::time::Duration::from_secs(3), child.wait()).await;
        if status.is_err() {
            let _ = child.start_kill();
        }
        if !self.ending {
            let code = status.ok().and_then(Result::ok).and_then(|s| s.code());
            self.emit(DebugEvent::Error(failure(self.ready, code)));
        }
        self.emit(DebugEvent::Exited(exit_code));
    }

    async fn on_command(&mut self, cmd: Command) {
        match cmd {
            Command::Continue => self.resume("continue").await,
            Command::StepOver => self.resume("next").await,
            Command::StepInto => self.resume("stepIn").await,
            Command::StepOut => self.resume("stepOut").await,
            Command::Pause => {
                let t = json!({"threadId": self.thread.unwrap_or(1)});
                self.req("pause", t, DPend::Other).await;
            }
            Command::SelectFrame(n) => {
                self.frame = n;
                if let Some(id) = self.frame_id() {
                    self.req("scopes", json!({"frameId": id}), DPend::Scopes)
                        .await;
                    self.eval_watches().await;
                }
            }
            Command::SetWatches(w) => {
                self.watches = w;
                self.eval_watches().await;
            }
            Command::SetBreakpoints(file, lines) => {
                self.bps.insert(file.clone(), lines.clone());
                self.seq += 1;
                let m = dap::set_breakpoints(self.seq, &file.display().to_string(), &lines);
                self.write(m, DPend::Break(file, lines)).await;
            }
            Command::Stop => {}
        }
    }

    async fn eval_watches(&mut self) {
        let frame = self.frame_id();
        for i in 0..self.watches.len() {
            let mut a = json!({"expression": self.watches[i], "context": "watch"});
            if let Some(f) = frame {
                a["frameId"] = f.into();
            }
            self.req("evaluate", a, DPend::Watch(i)).await;
        }
    }

    /// Returns an exit code when the program exited.
    async fn on_message(&mut self, m: Json) -> Option<i32> {
        match m["type"].as_str() {
            Some("event") => {
                let body = &m["body"];
                match m["event"].as_str().unwrap_or("") {
                    "initialized" => {
                        let files: Vec<(PathBuf, Vec<u32>)> = self
                            .bps
                            .iter()
                            .map(|(f, l)| (f.clone(), l.clone()))
                            .collect();
                        for (f, lines) in files {
                            self.seq += 1;
                            let msg =
                                dap::set_breakpoints(self.seq, &f.display().to_string(), &lines);
                            self.write(msg, DPend::Break(f, lines)).await;
                        }
                        self.req("configurationDone", json!({}), DPend::Other).await;
                    }
                    "stopped" => {
                        let thread = body["threadId"].as_i64();
                        // Left over from the stop before this step. As long as
                        // the version is unknown, only other threads count.
                        let late = self.resuming && (self.confirms || thread != self.thread);
                        if self.ending || late {
                            return None;
                        }
                        let reason = body["reason"].as_str().unwrap_or("paused").to_string();
                        // Every thread at a breakpoint reports the same stop.
                        // Stay with the first one, or the one that was stepped.
                        if self.paused
                            && !(reason == "step" && thread.is_some() && thread != self.thread)
                        {
                            return None;
                        }
                        self.thread = thread.or(self.thread);
                        self.resuming = false;
                        self.set_paused(true);
                        self.emit(DebugEvent::Stopped {
                            reason,
                            frame: None,
                        });
                        self.load_stack().await;
                    }
                    "continued" => {
                        self.confirms = true;
                        self.resuming = false;
                        if self.paused {
                            self.set_paused(false);
                        }
                        self.emit(DebugEvent::Running);
                    }
                    "output" => {
                        let cat = body["category"].as_str().unwrap_or("console");
                        if cat != "telemetry" {
                            for l in body["output"].as_str().unwrap_or("").lines() {
                                self.emit(DebugEvent::Output(clip(l), cat != "stdout"));
                            }
                        }
                    }
                    "exited" => {
                        let code = body["exitCode"]
                            .as_i64()
                            .and_then(|c| i32::try_from(c).ok());
                        self.emit(DebugEvent::Output(
                            format!("program exited with code {}", code.unwrap_or(-1)),
                            true,
                        ));
                        self.disconnect().await;
                        return code;
                    }
                    "terminated" => {
                        self.disconnect().await;
                    }
                    _ => {}
                }
                None
            }
            Some("response") => {
                let seq = m["request_seq"].as_i64().unwrap_or(-1);
                let (stop, pend) = self.pending.remove(&seq).unwrap_or((0, DPend::Other));
                if pend.inspects() && (stop != self.stop || !self.paused) {
                    return None;
                }
                let ok = m["success"].as_bool().unwrap_or(false);
                let body = &m["body"];
                let msg = || {
                    m["message"]
                        .as_str()
                        .or(body["error"]["format"].as_str())
                        .unwrap_or("request failed")
                        .to_string()
                };
                self.ready = true;
                match pend {
                    DPend::Init | DPend::Other if !ok => self.emit(DebugEvent::Error(clip(&msg()))),
                    DPend::Resume if ok && !self.confirms => {
                        // older versions confirm only with this response
                        if stop == self.stop && !self.ending {
                            self.resuming = false;
                            self.emit(DebugEvent::Running);
                        }
                    }
                    DPend::Resume if !ok => {
                        self.emit(DebugEvent::Error(clip(&msg())));
                        // still at the old stop
                        if stop == self.stop && !self.ending {
                            self.resuming = false;
                            self.set_paused(true);
                            self.load_stack().await;
                        }
                    }
                    DPend::Launch if !ok => {
                        self.emit(DebugEvent::Error(clip(&msg())));
                        self.disconnect().await;
                    }
                    DPend::Break(file, lines) => {
                        let verified: Vec<bool> = body["breakpoints"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .map(|b| b["verified"].as_bool().unwrap_or(false))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let list = lines
                            .iter()
                            .enumerate()
                            .map(|(i, l)| {
                                (
                                    file.clone(),
                                    *l,
                                    ok && verified.get(i).copied().unwrap_or(false),
                                )
                            })
                            .collect();
                        self.emit(DebugEvent::Breakpoints(list));
                    }
                    DPend::Stack if ok => {
                        let frames: Vec<(i64, Frame)> = body["stackFrames"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .take(LIST_MAX)
                                    .enumerate()
                                    .map(|(i, f)| {
                                        (
                                            f["id"].as_i64().unwrap_or(0),
                                            Frame {
                                                level: i as u32,
                                                func: clip(f["name"].as_str().unwrap_or("??")),
                                                file: f["source"]["path"]
                                                    .as_str()
                                                    .map(PathBuf::from),
                                                line: f["line"]
                                                    .as_u64()
                                                    .and_then(|l| u32::try_from(l).ok())
                                                    .filter(|l| *l > 0),
                                                addr: f["instructionPointerReference"]
                                                    .as_str()
                                                    .map(str::to_string),
                                            },
                                        )
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.frames = frames.iter().map(|(id, _)| *id).collect();
                        let list: Vec<Frame> = frames.into_iter().map(|(_, f)| f).collect();
                        if let Some(top) = list.first().cloned() {
                            self.emit(DebugEvent::Stopped {
                                reason: String::new(),
                                frame: Some(top),
                            });
                        }
                        self.emit(DebugEvent::Stack(list));
                        if let Some(id) = self.frame_id() {
                            self.req("scopes", json!({"frameId": id}), DPend::Scopes)
                                .await;
                        }
                        self.eval_watches().await;
                    }
                    DPend::Scopes if ok => {
                        let scopes = body["scopes"].as_array().cloned().unwrap_or_default();
                        for s in scopes {
                            let name = s["name"].as_str().unwrap_or("").to_ascii_lowercase();
                            let kind = if name.starts_with("local") {
                                "locals"
                            } else if name.starts_with("register") {
                                "registers"
                            } else {
                                continue;
                            };
                            if let Some(r) = s["variablesReference"].as_i64().filter(|r| *r > 0) {
                                self.req(
                                    "variables",
                                    json!({"variablesReference": r}),
                                    DPend::Vars(kind),
                                )
                                .await;
                            }
                        }
                    }
                    DPend::Vars(kind) if ok => {
                        let vars: Vec<Var> = body["variables"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .take(LIST_MAX)
                                    .map(|v| Var {
                                        name: clip(v["name"].as_str().unwrap_or("?")),
                                        value: clip(v["value"].as_str().unwrap_or("")),
                                        ty: v["type"].as_str().map(clip),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        if kind == "locals" {
                            self.emit(DebugEvent::Locals(vars));
                        } else {
                            // LLDB nests register sets: flatten the first (general purpose) one.
                            let first = body["variables"]
                                .as_array()
                                .and_then(|a| a.first())
                                .cloned();
                            match first
                                .as_ref()
                                .and_then(|f| f["variablesReference"].as_i64())
                                .filter(|r| *r > 0)
                            {
                                Some(r) if vars.len() < 8 => {
                                    self.req(
                                        "variables",
                                        json!({"variablesReference": r}),
                                        DPend::Vars("registers-flat"),
                                    )
                                    .await;
                                }
                                _ => self.emit(DebugEvent::Registers(vars)),
                            }
                        }
                    }
                    DPend::Watch(i) if i < self.watches.len() => {
                        let value = if ok {
                            clip(body["result"].as_str().unwrap_or(""))
                        } else {
                            format!("<{}>", clip(&msg()))
                        };
                        self.emit(DebugEvent::Watches(vec![Var {
                            name: self.watches[i].clone(),
                            value,
                            ty: body["type"].as_str().map(clip),
                        }]));
                    }
                    _ => {}
                }
                None
            }
            _ => None,
        }
    }
}

/// macOS asks an administrator before any process may be debugged unless
/// Developer Mode is on (`DevToolsSecurity -enable`); the IDE says so.
pub async fn debugging_allowed() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    match ToolCommand::new("/usr/sbin/DevToolsSecurity")
        .arg("-status")
        .timeout(std::time::Duration::from_secs(3))
        .run()
        .await
    {
        Ok(o) => !o.stdout_lossy().contains("disabled"),
        Err(_) => true,
    }
}

/// Shown when debugging may be blocked by the macOS permission prompt.
pub const MACOS_DEBUG_HINT: &str = "macOS asks an administrator to allow debugging: approve the Developer Tools prompt, or run `sudo DevToolsSecurity -enable` once.";

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> Option<PathBuf> {
        let mut extra = vec![
            PathBuf::from("/Library/Developer/CommandLineTools/usr/bin"),
            PathBuf::from("/Applications/Xcode.app/Contents/Developer/usr/bin"),
        ];
        extra.retain(|p| p.is_dir());
        crate::toolchain::which_in(name, std::env::var_os("PATH").as_deref(), &extra)
    }

    /// Every debugger of this machine. CI names those that have to be there
    /// in `LOWLVL_TEST_DEBUGGERS`.
    async fn debuggers() -> Vec<Backend> {
        let mut found = Vec::new();
        if debugging_allowed().await {
            // GDB cannot debug Apple Silicon programs
            if !cfg!(target_os = "macos") {
                found.extend(tool("gdb").map(Backend::Gdb));
            }
            found.extend(tool("lldb-dap").map(Backend::LldbDap));
        }
        let required = std::env::var("LOWLVL_TEST_DEBUGGERS").unwrap_or_default();
        for name in required.split_whitespace() {
            assert!(
                found
                    .iter()
                    .any(|b| b.program().file_stem().is_some_and(|s| s == name)),
                "{name} is required here, found {found:?}"
            );
        }
        found
    }

    /// Compile a C program for a debugger; `None` without a compiler.
    async fn compile(
        backend: &Backend,
        source: &str,
    ) -> Option<(tempfile::TempDir, PathBuf, PathBuf)> {
        // on Windows GDB cannot read the PDB files that clang writes
        let names: &[&str] = match backend {
            Backend::Gdb(_) if cfg!(windows) => &["gcc"],
            _ if cfg!(windows) => &["clang"],
            _ => &["cc", "clang", "gcc"],
        };
        let cc = names.iter().copied().find_map(tool);
        assert!(
            cc.is_some() || std::env::var_os("LOWLVL_TEST_DEBUGGERS").is_none(),
            "no compiler for {}",
            backend.label()
        );
        let cc = cc?;
        let d = tempfile::tempdir().unwrap();
        // Like the IDE's builds: compile the canonical path (macOS temp dirs
        // live under the /var -> /private/var symlink).
        let dir = std::fs::canonicalize(d.path()).unwrap();
        let dir = lowlvl_core::paths::strip_verbatim(&dir);
        let src = dir.join("t.c");
        std::fs::write(&src, source).unwrap();
        let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
        let mut cmd = ToolCommand::new(&cc).args(["-g", "-O0", "-o"]);
        cmd = cmd.arg(&exe).arg(&src);
        if !cfg!(windows) {
            cmd = cmd.arg("-pthread");
        }
        let built = cmd.run().await.unwrap();
        assert!(built.success(), "{}", built.stderr_lossy());
        Some((d, src, exe))
    }

    fn debug(
        backend: &Backend,
        src: &Path,
        exe: &Path,
        lines: Vec<u32>,
        watch: &str,
    ) -> (DebugSession, UnboundedReceiver<DebugEvent>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let launch = Launch {
            program: exe,
            cwd: exe.parent().unwrap(),
            args: &[],
            breakpoints: &[(src.to_path_buf(), lines)],
            watches: vec![watch.into()],
        };
        (start(backend, launch, tx).unwrap(), rx)
    }

    /// Debug a tiny C program end to end with every debugger that is
    /// installed (skipped on machines without a compiler and debugger).
    #[tokio::test]
    async fn breakpoint_step_and_locals_with_installed_debugger() {
        const SOURCE: &str = "#include <stdio.h>\nint twice(int v) {\n  int r = v * 2;\n  return r;\n}\nint main(void) {\n  int x = 20;\n  x = twice(x);\n  printf(\"x=%d\\n\", x);\n  return 3;\n}\n";
        for backend in debuggers().await {
            if let Some((_dir, src, exe)) = compile(&backend, SOURCE).await {
                step_and_look(&backend, &src, &exe).await;
            }
        }
    }

    async fn step_and_look(backend: &Backend, src: &Path, exe: &Path) {
        let (s, mut rx) = debug(backend, src, exe, vec![8], "x + 1");
        // Act on each stop in turn, as a user does: inspect at the breakpoint,
        // step over once, then continue after the step has stopped. (LLDB
        // ignores a Continue sent while a step is still running.)
        let mut stopped_at = None;
        let mut step_line = None;
        let mut locals = Vec::new();
        let mut watch = None;
        let mut exit = None;
        let mut stepped = false;
        let mut continued = false;
        let mut log = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
        while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
            match ev {
                DebugEvent::Stopped { frame: Some(f), .. } => {
                    if stopped_at.is_none() {
                        stopped_at = f.line;
                    } else if stepped && !continued {
                        step_line = f.line;
                        continued = true;
                        s.send(Command::Continue);
                    }
                }
                DebugEvent::Locals(v) if !v.is_empty() && !stepped => locals = v,
                DebugEvent::Watches(w) if !stepped => watch = w.first().map(|w| w.value.clone()),
                DebugEvent::Exited(c) => {
                    exit = Some(c);
                    break;
                }
                DebugEvent::Output(line, _) => log.push(line),
                other => log.push(format!("{other:?}")),
            }
            if stopped_at.is_some() && !locals.is_empty() && watch.is_some() && !stepped {
                stepped = true;
                s.send(Command::StepOver);
            }
        }
        let log = format!("{}:\n{}", backend.label(), log.join("\n"));
        assert_eq!(
            stopped_at,
            Some(8),
            "never stopped at the breakpoint ({log})"
        );
        assert!(
            locals
                .iter()
                .any(|v| v.name == "x" && v.value.contains("20")),
            "{locals:?} ({log})"
        );
        assert_eq!(watch.as_deref(), Some("21"), "{log}");
        assert_eq!(
            step_line,
            Some(9),
            "Step Over should stop on the next line ({log})"
        );
        assert!(exit.is_some(), "the program never exited ({log})");
    }
    /// Steps as fast as the debugger answers, with requests for the stack,
    /// locals, registers and watches still open, in a program whose threads
    /// stop together. This used to crash lldb-dap.
    #[tokio::test]
    async fn fast_steps_do_not_crash_the_debugger() {
        const STEPS: usize = 40;
        let source = if cfg!(windows) {
            "int main(void) {\n  int sum = 0;\n  for (int i = 0; i < 90; i++) {\n    sum += i;\n    sum ^= 1;\n  }\n  return 5;\n}\n"
        } else {
            "#include <pthread.h>\nstatic void *work(void *arg) {\n  int k = *(int *)arg;\n  k++;\n  return 0;\n}\nint main(void) {\n  pthread_t t[4];\n  int sum = 0;\n  for (int i = 0; i < 4; i++) pthread_create(&t[i], 0, work, &sum);\n  for (int i = 0; i < 4; i++) pthread_join(t[i], 0);\n  for (int i = 0; i < 90; i++) {\n    sum += i;\n    sum ^= 1;\n  }\n  return 5;\n}\n"
        };
        let lines = if cfg!(windows) { vec![4] } else { vec![4, 13] };
        for backend in debuggers().await {
            let Some((_dir, src, exe)) = compile(&backend, source).await else {
                continue;
            };
            let (s, mut rx) = debug(&backend, &src, &exe, lines.clone(), "sum + 1");
            let (mut stops, mut located, mut exit) = (0, 0, None);
            let mut log = Vec::new();
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
            while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
                // At once, with the first answers still open, or when the
                // locals are there but the registers are not.
                let step = match (&ev, stops % 4) {
                    (DebugEvent::Stopped { frame, .. }, 0) => {
                        frame.is_none() || matches!(backend, Backend::Gdb(_))
                    }
                    (DebugEvent::Stopped { frame, .. }, 1) => frame.is_some(),
                    (DebugEvent::Locals(_), 2 | 3) => true,
                    _ => false,
                };
                located += usize::from(matches!(ev, DebugEvent::Locals(_)));
                if step {
                    stops += 1;
                    if stops == STEPS {
                        s.send(Command::SetBreakpoints(src.clone(), Vec::new()));
                    }
                    s.send(if stops < STEPS {
                        Command::StepOver
                    } else {
                        Command::Continue
                    });
                }
                match ev {
                    DebugEvent::Exited(code) => {
                        exit = Some(code);
                        break;
                    }
                    // GDB does not step out of a thread into system code
                    // without line numbers; the user continues
                    DebugEvent::Error(e) if e.contains("bounds of current function") => {
                        s.send(Command::Continue);
                    }
                    other => log.push(format!("{other:?}")),
                }
            }
            let log = format!("{}:\n{}", backend.label(), log.join("\n"));
            assert!(stops >= STEPS && located > 0, "{stops} stops ({log})");
            assert_eq!(exit, Some(Some(5)), "{log}");
        }
    }

    // ---- the order of DAP messages, without a debugger

    struct Adapter {
        dap: Dap,
        events: UnboundedReceiver<DebugEvent>,
    }

    impl Adapter {
        fn new() -> Self {
            let (tx, events) = mpsc::unbounded_channel();
            let mut dap = Dap::new(tx);
            dap.watches = vec!["x".into()];
            Self { dap, events }
        }
        /// The open requests that inspect the program.
        fn asked(&self) -> usize {
            let open = self.dap.pending.values();
            open.filter(|(_, p)| p.inspects()).count()
        }
        async fn event(&mut self, name: &str, body: Json) {
            let m = json!({"type": "event", "event": name, "body": body});
            self.dap.on_message(m).await;
        }
        async fn stopped(&mut self, thread: i64, reason: &str) {
            self.event("stopped", json!({"threadId": thread, "reason": reason}))
                .await;
        }
        async fn answer(&mut self, wanted: fn(&DPend) -> bool, ok: bool, body: Json) {
            let open = self.dap.pending.iter();
            let seq = open.filter(|(_, (_, p))| wanted(p)).map(|(s, _)| *s).max();
            let m = json!({"type": "response", "request_seq": seq.expect("no such request"),
                "success": ok, "body": body});
            self.dap.on_message(m).await;
        }
        async fn stack(&mut self) {
            let body = json!({"stackFrames": [{"id": 7, "name": "main", "line": 3}]});
            self.answer(|p| matches!(p, DPend::Stack), true, body).await;
        }
        async fn scopes(&mut self) {
            let body = json!({"scopes": [{"name": "Locals", "variablesReference": 1},
                {"name": "Registers", "variablesReference": 3}]});
            self.answer(|p| matches!(p, DPend::Scopes), true, body)
                .await;
        }
        fn seen(&mut self) -> Vec<DebugEvent> {
            std::iter::from_fn(|| self.events.try_recv().ok()).collect()
        }
    }

    #[tokio::test]
    async fn a_running_program_is_never_inspected() {
        let mut a = Adapter::new();
        a.stopped(1, "breakpoint").await;
        a.stack().await;
        a.scopes().await;
        assert_eq!(a.asked(), 3, "locals, registers and one watch");
        a.dap.on_command(Command::StepOver).await;
        a.seen();
        // the answer that used to ask for the nested registers
        let set = json!({"variables": [{"name": "General", "variablesReference": 9}]});
        a.answer(|p| *p == DPend::Vars("registers"), true, set)
            .await;
        a.dap.on_command(Command::SelectFrame(0)).await;
        a.dap
            .on_command(Command::SetWatches(vec!["y".into()]))
            .await;
        assert_eq!(a.asked(), 2, "only what was open before the step");
        assert_eq!(a.seen(), []);
        // answers from the old stop change nothing at the next one either
        a.event("continued", json!({"threadId": 1})).await;
        a.stopped(1, "step").await;
        a.seen();
        let old = json!({"variables": [{"name": "old", "value": "1"}]});
        a.answer(|p| *p == DPend::Vars("locals"), true, old).await;
        assert_eq!(a.seen(), []);
        a.stack().await;
        a.scopes().await;
        let new = json!({"variables": [{"name": "x", "value": "2"}]});
        a.answer(|p| *p == DPend::Vars("locals"), true, new).await;
        assert!(matches!(a.seen().last(), Some(DebugEvent::Locals(v)) if v[0].name == "x"));
    }

    #[tokio::test]
    async fn threads_that_stop_together_are_one_stop() {
        let mut a = Adapter::new();
        a.stopped(1, "breakpoint").await;
        a.stopped(2, "breakpoint").await;
        assert_eq!((a.dap.thread, a.asked()), (Some(1), 1));
        a.dap.on_command(Command::StepOver).await;
        a.stopped(3, "breakpoint").await;
        assert!(!a.dap.paused, "a late report, before the version is known");
        a.event("continued", json!({"threadId": 1})).await;
        // another thread still reports its breakpoint before the step
        a.stopped(2, "breakpoint").await;
        a.stopped(1, "step").await;
        assert_eq!(a.dap.thread, Some(1), "the stepped thread keeps the focus");
        // a late report of this stop must not count as the end of the next step
        a.dap.on_command(Command::StepOver).await;
        a.stopped(2, "breakpoint").await;
        assert!(!a.dap.paused);
        a.event("continued", json!({"threadId": 1})).await;
        a.stopped(1, "step").await;
        assert!(a.dap.paused);
    }

    #[test]
    fn a_debugger_that_fails_says_why() {
        assert!(failure(true, None).contains("stopped unexpectedly"));
        assert!(failure(false, Some(-1_073_741_515)).contains("Python"));
        assert!(failure(false, Some(3)).contains("exit code 3"));
    }

    #[tokio::test]
    async fn versions_without_continued_events_and_refused_steps() {
        let mut a = Adapter::new();
        a.stopped(1, "breakpoint").await;
        a.seen();
        a.dap.on_command(Command::StepOver).await;
        a.dap.on_command(Command::StepOver).await;
        let steps = a.dap.pending.values();
        assert_eq!(steps.filter(|(_, p)| *p == DPend::Resume).count(), 1);
        a.answer(|p| *p == DPend::Resume, true, json!({})).await;
        assert_eq!(a.seen(), [DebugEvent::Running]);
        a.stopped(1, "step").await;
        assert!(a.dap.paused);
        // a refused step leaves the program where it is
        a.dap.on_command(Command::StepInto).await;
        a.answer(|p| *p == DPend::Resume, false, json!({})).await;
        assert!(a.dap.paused);
        a.stack().await;
        assert_eq!(a.dap.frame_id(), Some(7));
    }
}
