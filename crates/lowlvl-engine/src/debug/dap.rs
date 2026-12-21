// SPDX-License-Identifier: Apache-2.0
//! Debug Adapter Protocol framing and the few messages the IDE uses.

use serde_json::{Value, json};

/// Largest DAP message accepted (a huge `variables` reply is cut off).
pub const MAX_MESSAGE: usize = 8 << 20;

pub fn frame(v: &Value) -> Vec<u8> {
    let body = v.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Incremental reader: push bytes, take complete messages.
#[derive(Debug, Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next complete message, `Some(Err)` for a broken stream.
    pub fn next_message(&mut self) -> Option<Result<Value, String>> {
        let end = self.buf.windows(4).position(|w| w == b"\r\n\r\n")?;
        let header = String::from_utf8_lossy(&self.buf[..end]).to_string();
        let len = header.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())?
        });
        let Some(len) = len.filter(|n| *n <= MAX_MESSAGE) else {
            self.buf.clear();
            return Some(Err("bad DAP header".into()));
        };
        let start = end + 4;
        if self.buf.len() < start + len {
            if end > 4096 {
                self.buf.clear();
                return Some(Err("bad DAP header".into()));
            }
            return None;
        }
        let body = self.buf[start..start + len].to_vec();
        self.buf.drain(..start + len);
        Some(serde_json::from_slice(&body).map_err(|e| e.to_string()))
    }
}

pub fn request(seq: i64, command: &str, arguments: Value) -> Value {
    json!({"seq": seq, "type": "request", "command": command, "arguments": arguments})
}

pub fn initialize(seq: i64) -> Value {
    request(
        seq,
        "initialize",
        json!({
            "clientID": "lowlvl-cli",
            "clientName": "lowlvl-cli",
            "adapterID": "lldb-dap",
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "pathFormat": "path",
            "supportsVariableType": true,
            "supportsRunInTerminalRequest": false
        }),
    )
}

pub fn launch(seq: i64, program: &str, cwd: &str, args: &[String]) -> Value {
    request(
        seq,
        "launch",
        json!({"program": program, "cwd": cwd, "args": args, "stopOnEntry": false}),
    )
}

pub fn set_breakpoints(seq: i64, file: &str, lines: &[u32]) -> Value {
    let bps: Vec<Value> = lines.iter().map(|l| json!({"line": l})).collect();
    request(
        seq,
        "setBreakpoints",
        json!({"source": {"path": file}, "breakpoints": bps, "lines": lines}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_round_trip_and_partial_reads() {
        let a = frame(&json!({"seq": 1, "type": "event", "event": "initialized"}));
        let b = frame(&json!({"seq": 2, "type": "response", "command": "launch", "success": true}));
        let mut r = Reader::default();
        let mut all = a.clone();
        all.extend_from_slice(&b);
        r.push(&all[..10]);
        assert!(r.next_message().is_none());
        r.push(&all[10..a.len() + 3]);
        assert_eq!(r.next_message().unwrap().unwrap()["event"], "initialized");
        assert!(r.next_message().is_none());
        r.push(&all[a.len() + 3..]);
        assert_eq!(r.next_message().unwrap().unwrap()["command"], "launch");
        r.push(b"Content-Length: 99999999999\r\n\r\n");
        assert!(r.next_message().unwrap().is_err());
        r.push(b"Content-Length: 2\r\n\r\n{x");
        assert!(r.next_message().unwrap().is_err());
        let sb = set_breakpoints(3, "/a/main.c", &[4, 9]);
        assert_eq!(sb["arguments"]["breakpoints"][1]["line"], 9);
        assert_eq!(
            launch(4, "/a/x", "/a", &[])["arguments"]["stopOnEntry"],
            false
        );
        assert_eq!(initialize(1)["arguments"]["linesStartAt1"], true);
    }
}
