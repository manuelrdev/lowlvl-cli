// SPDX-License-Identifier: Apache-2.0
//! The loopback link between `lowlvl-sim` and `lowlvl-cli` / `lowlvl-desktop`.
//!
//! `lowlvl-sim` listens on `127.0.0.1:<random port>` and writes
//! `<cache>/sim-session.json` with that port, its PID and a random token.
//! A client connects, sends [`CliToSim::Hello`] with the token as its first
//! line, and from then on both sides exchange one JSON object per line
//! (NDJSON). A wrong token, an over-long line or anything but `Hello` first
//! closes the connection. Nothing ever listens on a non-loopback address.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// File name of the session file inside the cache directory.
pub const SESSION_FILE: &str = "sim-session.json";
/// Longest accepted line, in bytes (a frame larger than this closes the link).
pub const MAX_LINE: usize = 256 * 1024;
/// Port names of simulated boards start with this.
pub const PORT_SCHEME: &str = "sim://";
/// Protocol version; a client refuses a server with another major version.
pub const PROTOCOL: u32 = 1;

/// What `lowlvl-sim` writes to the session file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimSession {
    pub port: u16,
    pub session_token: String,
    pub pid: u32,
    pub board_name: String,
    pub fqbn: String,
    pub arch: String,
    pub mcu_engine: String,
    pub voltage: f32,
    pub project_name: String,
    #[serde(default)]
    pub protocol: u32,
}

impl SimSession {
    pub fn path(cache_dir: &Path) -> PathBuf {
        cache_dir.join(SESSION_FILE)
    }

    /// `sim://127.0.0.1:<port>`
    pub fn port_name(&self) -> String {
        format!("{PORT_SCHEME}127.0.0.1:{}", self.port)
    }

    /// Parse a session file; `None` for anything malformed or unsafe.
    pub fn parse(src: &str) -> Option<Self> {
        if src.len() > 16 * 1024 {
            return None;
        }
        let s: Self = serde_json::from_str(src).ok()?;
        let token_ok = (32..=128).contains(&s.session_token.len())
            && s.session_token.bytes().all(|b| b.is_ascii_hexdigit());
        (s.port != 0 && s.pid != 0 && token_ok && s.protocol == PROTOCOL).then_some(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// The TCP port of a `sim://127.0.0.1:<port>` name.
pub fn sim_port(name: &str) -> Option<u16> {
    name.strip_prefix(PORT_SCHEME)?
        .strip_prefix("127.0.0.1:")?
        .parse()
        .ok()
        .filter(|p| *p != 0)
}

pub fn is_sim_port(name: &str) -> bool {
    name.starts_with(PORT_SCHEME)
}

/// Firmware formats `lowlvl-sim` can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirmwareFormat {
    /// Intel HEX for the built-in ATmega328P core.
    Hex,
    /// ELF for the built-in ATmega328P core.
    Elf,
    /// A sketch folder compiled on the host against the virtual HAL.
    NativeHal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimAction {
    Run,
    Pause,
    Reset,
}

/// What a client is for: the control link, or a serial monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Control,
    Serial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CliToSim {
    Hello {
        token: String,
        client: String,
        role: Role,
        protocol: u32,
    },
    FlashFirmware {
        format: FirmwareFormat,
        path: PathBuf,
        board_fqbn: String,
        reset: bool,
    },
    SerialTx {
        data: Vec<u8>,
    },
    SetBaud {
        baud: u32,
    },
    SimControl {
        action: SimAction,
    },
    ThemeSync {
        theme: String,
    },
}

/// One board as `lowlvl-sim` describes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BoardInfo {
    pub board_name: String,
    pub fqbn: String,
    pub engine: String,
    pub voltage: f32,
}

impl BoardInfo {
    /// The FQBN's architecture field (`arduino:avr:uno` → `avr`).
    pub fn arch(&self) -> &str {
        self.fqbn.split(':').nth(1).unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SimToCli {
    BoardHello {
        #[serde(flatten)]
        board: BoardInfo,
    },
    BoardChanged {
        #[serde(flatten)]
        board: BoardInfo,
    },
    SerialRx {
        data: Vec<u8>,
    },
    ProbeSample {
        t_ms: f64,
        channels: [Option<f32>; 4],
    },
    SimState {
        running: bool,
        speed: f32,
        fps: f32,
        faults: Vec<String>,
    },
    ThemeSync {
        theme: String,
    },
    /// Result of a `FlashFirmware` request.
    Flashed {
        ok: bool,
        message: String,
    },
}

impl SimToCli {
    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

impl CliToSim {
    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

/// Compare tokens without an early exit on the first differing byte.
pub fn token_matches(expected: &str, given: &str) -> bool {
    let (a, b) = (expected.as_bytes(), given.as_bytes());
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Lines from a byte stream, refusing any line longer than [`MAX_LINE`].
#[derive(Default)]
pub struct LineReader {
    buf: Vec<u8>,
}

impl LineReader {
    /// Append bytes; returns complete lines, or `None` once a line is too long.
    pub fn push(&mut self, bytes: &[u8]) -> Option<Vec<String>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]);
            let text = text.trim_end_matches('\r');
            if !text.is_empty() {
                out.push(text.to_string());
            }
        }
        (self.buf.len() <= MAX_LINE).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> SimSession {
        SimSession {
            port: 40123,
            session_token: "ab".repeat(16),
            pid: 42,
            board_name: "Arduino UNO R3".into(),
            fqbn: "arduino:avr:uno".into(),
            arch: "avr".into(),
            mcu_engine: "avr8".into(),
            voltage: 5.0,
            project_name: "blink".into(),
            protocol: PROTOCOL,
        }
    }

    #[test]
    fn session_round_trip_and_validation() {
        let s = session();
        assert_eq!(SimSession::parse(&s.to_json()), Some(s.clone()));
        assert_eq!(s.port_name(), "sim://127.0.0.1:40123");
        assert_eq!(sim_port(&s.port_name()), Some(40123));
        assert_eq!(sim_port("sim://10.0.0.1:5"), None);
        assert_eq!(sim_port("/dev/cu.usbmodem1"), None);
        let bad = SimSession {
            session_token: "zz".repeat(16),
            ..s.clone()
        };
        assert_eq!(SimSession::parse(&bad.to_json()), None);
        let short = SimSession {
            session_token: "ab".into(),
            ..s.clone()
        };
        assert_eq!(SimSession::parse(&short.to_json()), None);
        let old = SimSession { protocol: 0, ..s };
        assert_eq!(SimSession::parse(&old.to_json()), None);
        assert_eq!(SimSession::parse("{not json"), None);
    }

    #[test]
    fn frames_are_one_json_object_per_line() {
        let f = SimToCli::BoardHello {
            board: BoardInfo {
                board_name: "Seeed XIAO ESP32-C6".into(),
                fqbn: "esp32:esp32:XIAO_ESP32C6".into(),
                engine: "native-hal".into(),
                voltage: 3.3,
            },
        };
        let line = f.to_line();
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert!(line.contains("\"type\":\"BoardHello\""));
        assert!(line.contains("\"board_name\":\"Seeed XIAO ESP32-C6\""));
        let back: SimToCli = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(back, f);
        let c = CliToSim::FlashFirmware {
            format: FirmwareFormat::Hex,
            path: "/tmp/blink.hex".into(),
            board_fqbn: "arduino:avr:uno".into(),
            reset: true,
        };
        let back: CliToSim = serde_json::from_str(c.to_line().trim()).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn tokens_compare_exactly() {
        assert!(token_matches("abcd", "abcd"));
        assert!(!token_matches("abcd", "abce"));
        assert!(!token_matches("abcd", "abc"));
        assert!(!token_matches("", ""));
    }

    #[test]
    fn line_reader_splits_and_caps() {
        let mut r = LineReader::default();
        assert_eq!(r.push(b"{\"a\":1}\r\n{\"b\"").unwrap(), vec!["{\"a\":1}"]);
        assert_eq!(r.push(b":2}\n\n").unwrap(), vec!["{\"b\":2}"]);
        let big = vec![b'x'; MAX_LINE + 1];
        assert!(r.push(&big).is_none());
    }
}
