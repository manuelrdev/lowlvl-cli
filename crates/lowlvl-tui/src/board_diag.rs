// SPDX-License-Identifier: Apache-2.0
//! Board tool failures. Keep raw streams on disk, including repeated diagnostics.
use crate::{brand, jobs::JobTx};
use lowlvl_engine::{
    boards::BoardCheck,
    proc::{ProcEvent, ToolCommand},
};
use std::{
    fs::File,
    io::{Seek, Write},
    path::{Path, PathBuf},
    time::Duration,
};
pub const SILICON: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));
#[cfg(test)]
const INSTALL: &str = "softwareupdate --install-rosetta --agree-to-license";
pub const INTEL: &str = "Arduino's bundled flashing tool (bossac) is Intel-only (x86_64) and requires Rosetta 2 on Apple Silicon.";

#[derive(Debug, Default)]
pub struct Failure {
    pub reason: String,
    pub fix: String,
    /// The real cause, shown in the popup: `exit code 1: <last stderr line>`,
    /// or which core arduino-cli reports at which version.
    pub detail: String,
    pub path: Option<PathBuf>,
    pub retry: bool,
    pub step: usize,
}

fn slug(s: &str) -> String {
    let name = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    if name.is_empty() {
        "board".into()
    } else {
        name.chars()
            .take(80)
            .collect::<String>()
            .trim_end_matches('-')
            .into()
    }
}

async fn probe(program: &str, args: &[&str]) -> Option<String> {
    let program = if program == "powershell.exe" {
        PathBuf::from(std::env::var_os("SystemRoot")?)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join(program)
    } else {
        ["/usr/bin", "/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(program))
            .find(|p| p.is_file())?
    };
    ToolCommand::new(program)
        .args(args.iter().copied())
        .timeout(Duration::from_secs(6))
        .run()
        .await
        .ok()
        .filter(|o| o.success())
        .map(|o| o.stdout_lossy().trim().to_owned())
}
pub async fn translated() -> bool {
    SILICON
        && probe("/usr/bin/arch", &["-x86_64", "/usr/bin/true"])
            .await
            .is_some()
}
pub async fn timestamp() -> String {
    let stamp = if cfg!(windows) {
        probe(
            "powershell.exe",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss')",
            ],
        )
        .await
    } else {
        probe("date", &["-u", "+%Y%m%d-%H%M%S"]).await
    };
    stamp.unwrap_or_else(|| lowlvl_engine::updater::now_secs().to_string())
}
async fn context() -> (String, String, String, String) {
    let (stamp, local, os, status) = if cfg!(windows) {
        let result=probe("powershell.exe",&["-NoProfile","-NonInteractive","-Command","(Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss'); (Get-Date).ToString('o'); [Environment]::OSVersion.VersionString; [System.IO.Ports.SerialPort]::GetPortNames() -join ','"]).await.unwrap_or_default();
        let mut it = result.lines();
        (
            it.next().map(str::to_owned),
            it.next().map(str::to_owned),
            it.next().map(str::to_owned),
            format!(
                "COM ports reported by driver: {}. Serial handle released. Lock status from tool diagnostics.",
                it.next().unwrap_or("unknown")
            ),
        )
    } else {
        (
            probe("date", &["-u", "+%Y%m%d-%H%M%S"]).await,
            probe("date", &["+%Y-%m-%dT%H:%M:%S%z"]).await,
            probe("uname", &["-sr"]).await,
            if SILICON {
                format!("Rosetta 2 available: {}", translated().await)
            } else if cfg!(target_os = "linux") {
                format!(
                    "groups (dialout/uucp): {}",
                    probe("id", &["-Gn"]).await.unwrap_or_default()
                )
            } else {
                "native Intel".into()
            },
        )
    };
    (
        stamp
            .filter(|s| {
                s.len() == 15
                    && s.bytes().enumerate().all(|(i, b)| {
                        if i == 8 {
                            b == b'-'
                        } else {
                            b.is_ascii_digit()
                        }
                    })
            })
            .unwrap_or_else(|| lowlvl_engine::updater::now_secs().to_string()),
        local.unwrap_or_default(),
        os.unwrap_or_default(),
        status,
    )
}

fn diagnose(s: &str, install: bool, silicon: bool) -> (&'static str, &'static str, bool) {
    if install {
        return (
            "Rosetta installation or verification failed",
            "Check network access, admin rights and MDM restrictions. Run softwareupdate --install-rosetta --agree-to-license",
            false,
        );
    }
    if s.contains("bad cpu type") || s.contains("exec format error") {
        return if silicon {
            ("Intel-only flashing tool", INTEL, true)
        } else {
            (
                "Wrong executable architecture",
                "Install tools built for this operating system and CPU.",
                false,
            )
        };
    }
    if s.contains("access is denied")
        || s.contains("port busy")
        || s.contains("resource busy")
        || s.contains("access denied")
    {
        return (
            "Port busy or driver unavailable",
            "Close other serial monitors, check the USB driver and reconnect the board.",
            false,
        );
    }
    if s.contains("permission denied") {
        return (
            "Permission denied",
            "On Linux check dialout or uucp membership, udev rules and tool execute permissions.",
            false,
        );
    }
    if s.contains("not found") || s.contains("no such file") {
        return (
            "Tool or device missing",
            "Reconnect USB and verify tool paths in Environment Doctor.",
            false,
        );
    }
    (
        "Board update failed",
        "Check USB, network access and tool versions. See the diagnostic log.",
        false,
    )
}

fn save(
    dir: &Path,
    check: &BoardCheck,
    stamp: &str,
    metadata: &str,
    failure: &Failure,
    raw: Option<(&mut File, &mut File)>,
) -> std::io::Result<PathBuf> {
    let brand = brand::icon(&check.board).0;
    let dir = dir.join("board-updates").join(brand);
    std::fs::create_dir_all(&dir)?;
    let mut f = tempfile::NamedTempFile::new_in(&dir)?;
    writeln!(
        f,
        "Bug Report Summary\nUTC: {stamp}\nVersion: {}\nOS: {} {}\nBrand: {brand}\nBoard: {}\nFQBN: {}\nPort: {}\nCategory: {}\nSuggested fix: {}\n{metadata}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        check.board,
        check.fqbn.as_deref().unwrap_or("unknown"),
        check.port,
        failure.reason,
        failure.fix
    )?;
    if let Some((stdout, stderr)) = raw {
        for (key, stream) in [("stdout", stdout), ("stderr", stderr)] {
            writeln!(f, "\n--- {key} ---")?;
            stream.rewind()?;
            std::io::copy(stream, &mut f)?;
        }
    }
    let path = dir.join(format!("{}-{stamp}-error.log", slug(&check.board)));
    f.persist(&path).map_err(|e| e.error)?;
    Ok(path)
}

/// A stderr line that says something: not blank, not a progress bar, not
/// an "a new version is available" notice.
fn meaningful(line: &str) -> bool {
    let l = line.trim().to_ascii_lowercase();
    !l.is_empty()
        && l.chars().any(char::is_alphabetic)
        && !l.contains("new version")
        && (!l.starts_with('[') || l.contains("error"))
}

/// `exit code 1: Failed to open serial port COM5` — what the popup shows.
pub fn root_cause(code: Option<i32>, last_error: &str, detail: &str) -> String {
    let code = code.map_or_else(|| "did not finish".to_owned(), |c| format!("exit code {c}"));
    let why = if last_error.is_empty() {
        detail
    } else {
        last_error
    };
    if why.is_empty() {
        code
    } else {
        format!("{code}: {why}")
    }
}

pub struct Runner<'a> {
    pub check: &'a BoardCheck,
    pub jt: &'a JobTx,
    pub logs: &'a Path,
    pub step: usize,
    pub retrying: bool,
}
impl Runner<'_> {
    /// Every update command succeeded but arduino-cli does not list the core
    /// at the expected version. `detail` names the core and both versions.
    pub async fn verification_failure(&self, detail: String) -> Failure {
        let mut f = Failure {
            reason: "Installed core could not be verified".into(),
            fix: "The update commands finished, but arduino-cli reports a different version. Press R to retry; the log has the full output.".into(),
            detail,
            path: None,
            retry: false,
            step: self.step,
        };
        let (stamp, local, os, status) = context().await;
        f.path = save(
            self.logs,
            self.check,
            &stamp,
            &format!(
                "Local: {local}\nOS: {os}\nAll update commands exited with code 0\nVerification: {}\nPort: {status}",
                f.detail
            ),
            &f,
            None,
        )
        .ok();
        f
    }
    pub async fn run(
        &self,
        cmd: &ToolCommand,
        install: bool,
        preflight: bool,
    ) -> Result<(), Failure> {
        let mut files = tempfile::tempfile()
            .and_then(|out| Ok((out, tempfile::tempfile()?)))
            .ok();
        let mut detail = String::new();
        let mut diagnosis = String::new();
        let mut seen = std::collections::VecDeque::new();
        let mut last_error = String::new();
        let result = if preflight {
            detail = "bad CPU type in executable (bossac preflight, command not run)".into();
            None
        } else {
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);
            let read = async {
                while let Some(ev) = rx.recv().await {
                    let error = matches!(ev, ProcEvent::Stderr(_));
                    let line = match ev {
                        ProcEvent::Stdout(v) | ProcEvent::Stderr(v) => v,
                        _ => continue,
                    };
                    let lower = line.to_ascii_lowercase();
                    if error && meaningful(&line) {
                        last_error = line.trim().chars().take(240).collect();
                    }
                    if diagnosis.is_empty()
                        || lower.contains("bad cpu type")
                        || (!diagnosis.contains("bad cpu type")
                            && diagnose(&lower, false, false).0 != "Board update failed")
                    {
                        diagnosis = lower;
                    }
                    let short: String = line.chars().take(220).collect();
                    if seen.contains(&short) {
                        continue;
                    }
                    if seen.len() == 12 {
                        seen.pop_front();
                    }
                    seen.push_back(short.clone());
                    if !diagnosis.contains("bad cpu type") {
                        self.jt.line(short, error);
                    }
                }
            };
            let (res, ()) = tokio::join!(
                cmd.stream_recorded(tx, files.as_ref().map(|(a, b)| (a, b))),
                read
            );
            match res {
                Ok(code) => code,
                Err(e) => {
                    detail = e.to_string();
                    None
                }
            }
        };
        if result == Some(0) {
            if !install || translated().await {
                return Ok(());
            }
            detail = "Rosetta verification failed after softwareupdate".into();
        }
        let (reason, fix, retry) = diagnose(
            &format!("{diagnosis} {}", detail.to_lowercase()),
            install,
            SILICON && !self.retrying,
        );
        let mut failure = Failure {
            reason: reason.into(),
            fix: fix.into(),
            detail: root_cause(result, &last_error, &detail),
            step: self.step,
            retry,
            path: None,
        };
        let (stamp, local, os, status) = context().await;
        let metadata = format!(
            "Local: {local}\nOS version: {os}\nPreflight: {status}\nCommand: {:?} {:?}\nExit code: {result:?}\n{detail}",
            cmd.program(),
            cmd.arg_list()
        );
        match save(
            self.logs,
            self.check,
            &stamp,
            &metadata,
            &failure,
            files.as_mut().map(|(a, b)| (a, b)),
        ) {
            Ok(path) => failure.path = Some(path),
            Err(e) => failure.fix.push_str(&format!(" Could not save log: {e}")),
        }
        Err(failure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn utc_filename_is_portable() {
        let (utc, local, _, _) = context().await;
        assert_eq!(utc.len(), 15);
        assert!(!local.is_empty());
    }
    #[test]
    fn retry_once() {
        assert!(diagnose("bossac: bad cpu type in executable", false, true).2);
        assert!(!diagnose("bad cpu type in executable", false, false).2);
        assert!(
            diagnose("permission denied", false, false)
                .1
                .contains("udev")
        );
        assert!(
            diagnose("access is denied", false, false)
                .1
                .contains("driver")
        );
        assert!(diagnose("", true, true).1.contains(INSTALL));
    }
    #[test]
    fn popup_shows_exit_code_and_last_real_error() {
        assert!(!meaningful(
            "[2026-12-20T17:06:18Z INFO ] A new version of espflash is available"
        ));
        assert!(!meaningful("   "));
        assert!(meaningful(
            "Error: reboot mode: upload commands sketch: opening port at 1200bps"
        ));
        assert_eq!(
            root_cause(Some(1), "Device or resource busy", ""),
            "exit code 1: Device or resource busy"
        );
        assert_eq!(
            root_cause(None, "", "timed out"),
            "did not finish: timed out"
        );
        assert_eq!(root_cause(Some(7), "", ""), "exit code 7");
    }
    #[test]
    fn diagnostic_path_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let c = BoardCheck {
            board: "Arduino UNO R4 WiFi /:*".into(),
            port: "COM14".into(),
            fqbn: None,
            key: String::new(),
            updates: vec![],
        };
        let mut out = tempfile::tempfile().unwrap();
        out.write_all(b"raw\n").unwrap();
        let mut err = tempfile::tempfile().unwrap();
        err.write_all(b"err\r\nerr\r\n").unwrap();
        let f = Failure {
            reason: "Port busy".into(),
            fix: "close monitor".into(),
            detail: String::new(),
            path: None,
            retry: false,
            step: 0,
        };
        let p = save(
            dir.path(),
            &c,
            "20261222-002200",
            "exit",
            &f,
            Some((&mut out, &mut err)),
        )
        .unwrap();
        assert!(
            p.ends_with(
                Path::new("board-updates")
                    .join("arduino")
                    .join("arduino-uno-r4-wifi-20261222-002200-error.log")
            )
        );
        let text = std::fs::read_to_string(p).unwrap();
        for k in ["Bug Report Summary", "COM14", "raw", "err\r\nerr\r\n"] {
            assert!(text.contains(k));
        }
    }
}
