// SPDX-License-Identifier: Apache-2.0
//! The only way lowlvl-cli starts other programs.
//!
//! Security rules enforced here:
//! * argument arrays only — never `sh -c` / `cmd /C` strings;
//! * the program must be an **absolute path** produced by toolchain
//!   detection or explicit config, so a planted `arduino-cli.exe` in a sketch
//!   folder can never run (Windows searches the CWD first otherwise);
//! * children are killed when their handle is dropped or a timeout fires,
//!   together with everything they started (see [`crate::process_registry`]).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::process_registry::{self, ProcGuard};

/// `CREATE_NO_WINDOW`: a console child of a GUI process (lowlvl-desktop.exe)
/// would otherwise open a console window of its own.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Starts a program without a console window on Windows (a no-op elsewhere).
/// Every background tool (arduino-cli, esptool, arduino-fwuploader, probe-rs,
/// clangd, PowerShell probes, taskkill) goes through this; only launchers
/// that are meant to open a terminal skip it.
pub trait BackgroundCommand {
    fn no_console(&mut self) -> &mut Self;
}

impl BackgroundCommand for std::process::Command {
    fn no_console(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(CREATE_NO_WINDOW);
        }
        self
    }
}

impl BackgroundCommand for Command {
    fn no_console(&mut self) -> &mut Self {
        #[cfg(windows)]
        self.creation_flags(CREATE_NO_WINDOW);
        self
    }
}

/// Free-function form of [`BackgroundCommand::no_console`].
pub fn configure_background_command<C: BackgroundCommand>(cmd: &mut C) {
    cmd.no_console();
}

/// Cap on captured output per stream to keep memory bounded.
pub const MAX_CAPTURE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum ProcError {
    #[error("refusing to run '{0}': executable path must be absolute")]
    NotAbsolute(PathBuf),
    #[error("failed to start {program}: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{program} timed out after {secs}s")]
    Timeout { program: String, secs: u64 },
    #[error("I/O error talking to {program}: {source}")]
    Io {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Clone)]
pub struct ToolCommand {
    program: PathBuf,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    envs: Vec<(OsString, OsString)>,
    timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// `None` when terminated by a signal.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Events from a streaming child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcEvent {
    Stdout(String),
    Stderr(String),
    Exited(Option<i32>),
}

impl ToolCommand {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            envs: Vec::new(),
            timeout: None,
        }
    }

    pub fn arg(mut self, a: impl AsRef<OsStr>) -> Self {
        self.args.push(a.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_os_string()));
        self
    }

    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }

    pub fn env(mut self, k: impl AsRef<OsStr>, v: impl AsRef<OsStr>) -> Self {
        self.envs
            .push((k.as_ref().to_os_string(), v.as_ref().to_os_string()));
        self
    }

    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = Some(t);
        self
    }

    /// The arguments as text (display, tests).
    pub fn arg_strings(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn arg_list(&self) -> &[OsString] {
        &self.args
    }

    fn name(&self) -> String {
        self.program
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.program.display().to_string())
    }

    fn build(&self, stdin: Stdio) -> Result<Command, ProcError> {
        if !self.program.is_absolute() {
            return Err(ProcError::NotAbsolute(self.program.clone()));
        }
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .no_console();
        process_registry::own_group(&mut cmd);
        if let Some(d) = &self.cwd {
            cmd.current_dir(d);
        }
        for (k, v) in &self.envs {
            cmd.env(k, v);
        }
        Ok(cmd)
    }

    fn spawn(
        &self,
        mut cmd: Command,
    ) -> Result<(tokio::process::Child, ProcGuard<'static>), ProcError> {
        let child = cmd.spawn().map_err(|source| ProcError::Spawn {
            program: self.name(),
            source,
        })?;
        let guard = process_registry::global().register(child.id().unwrap_or(0), self.name());
        Ok((child, guard))
    }

    /// Run to completion, capturing stdout/stderr (each capped).
    pub async fn run(&self) -> Result<Output, ProcError> {
        self.run_limited(MAX_CAPTURE_BYTES).await
    }
    pub async fn run_limited(&self, limit: usize) -> Result<Output, ProcError> {
        let name = self.name();
        let (mut child, guard) = self.spawn(self.build(Stdio::null())?)?;
        let out = child.stdout.take();
        let err = child.stderr.take();
        let io = |source| ProcError::Io {
            program: name.clone(),
            source,
        };
        let work = async {
            let (o, e, status) = tokio::join!(
                read_capped(out, limit),
                read_capped(err, limit),
                child.wait()
            );
            Ok::<_, std::io::Error>((o?, e?, status?))
        };
        let (stdout, stderr, status) = match self.timeout {
            Some(t) => match tokio::time::timeout(t, work).await {
                Ok(r) => r.map_err(io)?,
                Err(_) => {
                    // `child` is dropped here → killed (kill_on_drop).
                    return Err(ProcError::Timeout {
                        program: name,
                        secs: t.as_secs(),
                    });
                }
            },
            None => work.await.map_err(io)?,
        };
        guard.exited();
        Ok(Output {
            code: status.code(),
            stdout,
            stderr,
        })
    }

    /// Spawn and stream output line by line into `tx`. Resolves with the
    /// exit code once the child exits and both streams are drained.
    /// Dropping the returned future kills the child.
    pub async fn stream(&self, tx: mpsc::Sender<ProcEvent>) -> Result<Option<i32>, ProcError> {
        self.stream_recorded(tx, None).await
    }

    /// Tee raw bytes to private diagnostic files before line splitting.
    pub async fn stream_recorded(
        &self,
        tx: mpsc::Sender<ProcEvent>,
        record: Option<(&std::fs::File, &std::fs::File)>,
    ) -> Result<Option<i32>, ProcError> {
        let name = self.name();
        let (mut child, guard) = self.spawn(self.build(Stdio::null())?)?;
        let out = child.stdout.take();
        let err = child.stderr.take();
        let tx_out = tx.clone();
        let tx_err = tx.clone();
        let work = async {
            tokio::join!(
                pump_recorded(out, ProcEvent::Stdout, tx_out, record.map(|r| r.0)),
                pump_recorded(err, ProcEvent::Stderr, tx_err, record.map(|r| r.1)),
            );
            child.wait().await
        };
        let status = match self.timeout {
            Some(t) => match tokio::time::timeout(t, work).await {
                Ok(s) => s,
                Err(_) => {
                    return Err(ProcError::Timeout {
                        program: name,
                        secs: t.as_secs(),
                    });
                }
            },
            None => work.await,
        }
        .map_err(|source| ProcError::Io {
            program: name,
            source,
        })?;
        guard.exited();
        let code = status.code();
        let _ = tx.send(ProcEvent::Exited(code)).await;
        Ok(code)
    }
}

/// A running child with a writable stdin (host programs run from the IDE).
pub struct Interactive {
    pub stdin: Option<tokio::process::ChildStdin>,
    /// Resolves with the exit code; aborting it kills the child.
    pub task: tokio::task::JoinHandle<Result<Option<i32>, ProcError>>,
}

impl ToolCommand {
    /// Spawn with piped stdin/stdout and discarded stderr (LSP servers).
    /// Keep the guard as long as the child; drop it first.
    pub fn spawn_piped(&self) -> Result<(tokio::process::Child, ProcGuard<'static>), ProcError> {
        let mut cmd = self.build(Stdio::piped())?;
        cmd.stderr(Stdio::null());
        self.spawn(cmd)
    }

    /// Spawn with stdin, stdout and stderr piped (debuggers: the program's
    /// own stderr arrives on the debugger's stderr).
    pub fn spawn_piped_all(
        &self,
    ) -> Result<(tokio::process::Child, ProcGuard<'static>), ProcError> {
        self.spawn(self.build(Stdio::piped())?)
    }

    /// Run with `input` written to stdin (e.g. clang-format on a buffer).
    pub async fn run_with_input(&self, input: Vec<u8>) -> Result<Output, ProcError> {
        use tokio::io::AsyncWriteExt;
        let name = self.name();
        let (mut child, guard) = self.spawn(self.build(Stdio::piped())?)?;
        let stdin = child.stdin.take();
        let out = child.stdout.take();
        let err = child.stderr.take();
        let io = |source| ProcError::Io {
            program: name.clone(),
            source,
        };
        let work = async {
            let feed = async {
                if let Some(mut w) = stdin {
                    // A child that exits early closes the pipe; that is not our error.
                    let _ = w.write_all(&input).await;
                    let _ = w.shutdown().await;
                }
                Ok::<_, std::io::Error>(())
            };
            let (_, o, e, status) = tokio::join!(
                feed,
                read_capped(out, MAX_CAPTURE_BYTES),
                read_capped(err, MAX_CAPTURE_BYTES),
                child.wait()
            );
            Ok::<_, std::io::Error>((o?, e?, status?))
        };
        let t = self.timeout.unwrap_or(Duration::from_secs(60));
        let (stdout, stderr, status) = match tokio::time::timeout(t, work).await {
            Ok(r) => r.map_err(io)?,
            Err(_) => {
                return Err(ProcError::Timeout {
                    program: name,
                    secs: t.as_secs(),
                });
            }
        };
        guard.exited();
        Ok(Output {
            code: status.code(),
            stdout,
            stderr,
        })
    }

    /// Spawn with piped stdin, streaming output lines into `tx`.
    pub fn spawn_interactive(&self, tx: mpsc::Sender<ProcEvent>) -> Result<Interactive, ProcError> {
        let name = self.name();
        let (mut child, guard) = self.spawn(self.build(Stdio::piped())?)?;
        let stdin = child.stdin.take();
        let out = child.stdout.take();
        let err = child.stderr.take();
        let task = tokio::spawn(async move {
            let tx_out = tx.clone();
            let tx_err = tx.clone();
            tokio::join!(
                pump(out, ProcEvent::Stdout, tx_out),
                pump(err, ProcEvent::Stderr, tx_err),
            );
            let status = child.wait().await.map_err(|source| ProcError::Io {
                program: name,
                source,
            })?;
            guard.exited();
            let code = status.code();
            let _ = tx.send(ProcEvent::Exited(code)).await;
            Ok(code)
        });
        Ok(Interactive { stdin, task })
    }
}

async fn read_capped<R: AsyncRead + Unpin>(r: Option<R>, limit: usize) -> std::io::Result<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let Some(mut r) = r else {
        return Ok(Vec::new());
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = r.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        // Keep draining past the cap so the child never blocks on a full pipe.
        let room = limit.saturating_sub(buf.len());
        buf.extend_from_slice(&chunk[..n.min(room)]);
    }
    Ok(buf)
}

async fn pump<R, F>(r: Option<R>, wrap: F, tx: mpsc::Sender<ProcEvent>)
where
    R: AsyncRead + Unpin,
    F: Fn(String) -> ProcEvent,
{
    let Some(r) = r else { return };
    pump_recorded(Some(r), wrap, tx, None).await;
}
async fn pump_recorded<R: AsyncRead + Unpin, F: Fn(String) -> ProcEvent>(
    r: Option<R>,
    wrap: F,
    tx: mpsc::Sender<ProcEvent>,
    record: Option<&std::fs::File>,
) {
    let Some(r) = r else { return };
    let mut reader = BufReader::new(r);
    let mut buf = Vec::new();
    while let Ok(chunk) = reader.fill_buf().await {
        if chunk.is_empty() {
            break;
        }
        if let Some(mut file) = record {
            let _ = std::io::Write::write_all(&mut file, chunk);
        }
        let n = chunk.len();
        for &byte in chunk {
            if matches!(byte, b'\r' | b'\n') || buf.len() == 65536 {
                if !buf.is_empty() {
                    let _ = tx
                        .send(wrap(String::from_utf8_lossy(&buf).into_owned()))
                        .await;
                    buf.clear();
                }
                if matches!(byte, b'\r' | b'\n') {
                    continue;
                }
            }
            buf.push(byte);
        }
        reader.consume(n);
    }
    if !buf.is_empty() {
        let _ = tx
            .send(wrap(String::from_utf8_lossy(&buf).into_owned()))
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn progress_is_delivered_before_newline_or_exit() {
        use tokio::io::AsyncWriteExt;
        let (mut writer, reader) = tokio::io::duplex(64);
        let (tx, mut rx) = mpsc::channel(4);
        let task = tokio::spawn(pump(Some(reader), ProcEvent::Stdout, tx));
        writer.write_all(b"flash 12%\rflash 45%\r\n").await.unwrap();
        for expected in ["flash 12%", "flash 45%"] {
            let event = tokio::time::timeout(Duration::from_secs(2), rx.recv())
                .await
                .unwrap();
            assert!(matches!(event,Some(ProcEvent::Stdout(s)) if s==expected));
        }
        drop(writer);
        task.await.unwrap();
        assert!(rx.recv().await.is_none());
    }

    /// A cancelled job (its future dropped, as when the user presses Cancel or
    /// quits) takes everything it started with it, not just the direct child.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancelled_stream_kills_grandchildren_and_unregisters() {
        let (tx, mut rx) = mpsc::channel(16);
        let cmd = ToolCommand::new("/bin/sh").args(["-c", "sleep 30 & echo $!; wait"]);
        let before = process_registry::global()
            .snapshot()
            .iter()
            .filter(|t| t.label == "sh")
            .count();
        let job = tokio::spawn(async move { cmd.stream(tx).await });
        let Some(ProcEvent::Stdout(line)) = rx.recv().await else {
            panic!("no pid line");
        };
        let grandchild: u32 = line.trim().parse().unwrap();
        let alive = |pid: u32| {
            std::process::Command::new("/bin/kill")
                .args(["-0", &pid.to_string()])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        assert!(alive(grandchild));
        job.abort();
        let _ = job.await;
        let t = std::time::Instant::now();
        while alive(grandchild) && t.elapsed() < Duration::from_secs(3) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(
            !alive(grandchild),
            "grandchild {grandchild} outlived its job"
        );
        let after = process_registry::global()
            .snapshot()
            .iter()
            .filter(|t| t.label == "sh")
            .count();
        assert_eq!(after, before, "the guard unregistered");
    }

    #[tokio::test]
    async fn relative_program_is_refused() {
        let err = ToolCommand::new("arduino-cli").run().await.unwrap_err();
        assert!(matches!(err, ProcError::NotAbsolute(_)));
    }

    #[tokio::test]
    async fn missing_program_is_spawn_error() {
        let p = if cfg!(windows) {
            r"C:\definitely\not\here.exe"
        } else {
            "/definitely/not/here"
        };
        let err = ToolCommand::new(p).run().await.unwrap_err();
        assert!(matches!(err, ProcError::Spawn { .. }));
    }
}
