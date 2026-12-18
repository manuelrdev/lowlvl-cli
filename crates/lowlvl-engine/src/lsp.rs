// SPDX-License-Identifier: Apache-2.0
//! Minimal LSP client for `clangd` over stdio (JSON-RPC with
//! `Content-Length` framing). Supports diagnostics, completion, hover and
//! go-to-definition. Positions use UTF-32 (code points) when the server
//! agrees, which matches the editor's char-based columns.

use crate::proc::{ProcError, ToolCommand};
use lowlvl_core::diag::{Diagnostic, Severity, Source, Span};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

const MAX_MESSAGE: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub insert: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub enum LspEvent {
    Ready {
        utf32: bool,
    },
    Diagnostics {
        path: PathBuf,
        diagnostics: Vec<Diagnostic>,
    },
    Completion {
        items: Vec<CompletionItem>,
    },
    Hover {
        text: String,
    },
    Definition {
        path: PathBuf,
        line: u32,
        col: u32,
    },
    Exited(String),
}

#[derive(Debug, Clone, Copy)]
enum Pending {
    Initialize,
    Completion,
    Hover,
    Definition,
    Other,
}

/// Handle to a running language server. Cheap to clone.
#[derive(Clone)]
pub struct LspClient {
    out: mpsc::UnboundedSender<Value>,
    next_id: Arc<Mutex<i64>>,
    pending: Arc<Mutex<HashMap<i64, Pending>>>,
}

/// `file://` URI for an absolute path (percent-encoding reserved bytes).
pub fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/');
    }
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    // `/C:/x` → `C:/x` on Windows
    let s = if s.len() > 2 && s.as_bytes()[2] == b':' && s.starts_with('/') {
        s[1..].to_string()
    } else {
        s
    };
    Some(PathBuf::from(s))
}

fn frame(v: &Value) -> Vec<u8> {
    let body = v.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Convert an LSP `publishDiagnostics` params object.
pub fn parse_diagnostics(params: &Value) -> Option<(PathBuf, Vec<Diagnostic>)> {
    let path = uri_to_path(params.get("uri")?.as_str()?)?;
    let list = params.get("diagnostics")?.as_array()?;
    let diags = list
        .iter()
        .filter_map(|d| {
            let start = d.get("range")?.get("start")?;
            let line = start.get("line")?.as_u64()? as u32;
            let col = start.get("character")?.as_u64()? as u32;
            let severity = match d.get("severity").and_then(Value::as_u64).unwrap_or(1) {
                1 => Severity::Error,
                2 => Severity::Warning,
                3 => Severity::Info,
                _ => Severity::Note,
            };
            let mut x = Diagnostic::new(
                Source::Clangd,
                severity,
                d.get("message")?.as_str()?.to_string(),
            );
            x.path = Some(path.clone());
            x.span = Some(Span {
                line: line + 1,
                col: Some(col + 1),
            });
            x.code = d.get("code").and_then(|c| {
                c.as_str()
                    .map(str::to_string)
                    .or_else(|| c.as_i64().map(|n| n.to_string()))
            });
            Some(x)
        })
        .collect();
    Some((path, diags))
}

fn parse_completion(result: &Value) -> Vec<CompletionItem> {
    let items = result
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| result.as_array());
    items
        .map(|arr| {
            arr.iter()
                .take(200)
                .filter_map(|it| {
                    let label = it.get("label")?.as_str()?.trim().to_string();
                    let insert = it
                        .get("textEdit")
                        .and_then(|t| t.get("newText"))
                        .or_else(|| it.get("insertText"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            it.get("filterText")
                                .and_then(Value::as_str)
                                .unwrap_or(&label)
                                .to_string()
                        });
                    Some(CompletionItem {
                        label,
                        insert,
                        detail: it
                            .get("detail")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_location(result: &Value) -> Option<(PathBuf, u32, u32)> {
    let loc = if result.is_array() {
        result.get(0)?
    } else {
        result
    };
    let uri = loc.get("uri").or_else(|| loc.get("targetUri"))?.as_str()?;
    let range = loc
        .get("range")
        .or_else(|| loc.get("targetSelectionRange"))?;
    let start = range.get("start")?;
    Some((
        uri_to_path(uri)?,
        start.get("line")?.as_u64()? as u32,
        start.get("character")?.as_u64()? as u32,
    ))
}

fn hover_text(result: &Value) -> Option<String> {
    let c = result.get("contents")?;
    let s = c
        .get("value")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| c.as_str().map(str::to_string))?;
    Some(s.chars().take(4000).collect())
}

impl LspClient {
    /// Start `clangd` for `root`. Events (diagnostics, replies) go to `events`.
    pub fn start(
        clangd: &Path,
        root: &Path,
        extra_args: &[String],
        events: mpsc::UnboundedSender<LspEvent>,
    ) -> Result<Self, ProcError> {
        let mut args = vec![
            "--log=error".to_string(),
            "--header-insertion=never".to_string(),
            "--background-index=false".to_string(),
            "--pch-storage=memory".to_string(),
        ];
        args.extend(extra_args.iter().cloned());
        let (mut child, guard) = ToolCommand::new(clangd)
            .args(&args)
            .cwd(root)
            .spawn_piped()?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
        let client = Self {
            out: out_tx,
            next_id: Arc::new(Mutex::new(1)),
            pending: Arc::new(Mutex::new(HashMap::new())),
        };

        // writer
        tokio::spawn(async move {
            let Some(mut w) = stdin else { return };
            while let Some(v) = out_rx.recv().await {
                if w.write_all(&frame(&v)).await.is_err() || w.flush().await.is_err() {
                    break;
                }
            }
        });

        // reader
        let pending = client.pending.clone();
        let reply = client.out.clone();
        tokio::spawn(async move {
            let Some(r) = stdout else { return };
            let mut reader = BufReader::new(r);
            let reason = loop {
                let mut len: Option<usize> = None;
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line).await {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(_) => break,
                    }
                    let t = line.trim_end();
                    if t.is_empty() {
                        break;
                    }
                    if let Some(v) = t.strip_prefix("Content-Length:") {
                        len = v.trim().parse().ok();
                    }
                    if line.len() > 1024 {
                        break;
                    }
                }
                let Some(n) = len.filter(|n| *n <= MAX_MESSAGE) else {
                    break "server closed the connection".to_string();
                };
                let mut body = vec![0u8; n];
                if reader.read_exact(&mut body).await.is_err() {
                    break "short read".to_string();
                }
                let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
                    continue;
                };
                let method = msg.get("method").and_then(Value::as_str);
                let id = msg.get("id").cloned();
                match (method, id) {
                    (Some("textDocument/publishDiagnostics"), _) => {
                        if let Some(params) = msg.get("params")
                            && let Some((path, diagnostics)) = parse_diagnostics(params)
                        {
                            let _ = events.send(LspEvent::Diagnostics { path, diagnostics });
                        }
                    }
                    (Some(_), Some(id)) => {
                        // Server → client request: acknowledge so the server never waits.
                        let _ = reply.send(json!({"jsonrpc": "2.0", "id": id, "result": null}));
                    }
                    (None, Some(id)) => {
                        let kind = id.as_i64().and_then(|i| pending.lock().ok()?.remove(&i));
                        let result = msg.get("result").cloned().unwrap_or(Value::Null);
                        let ev = match kind {
                            Some(Pending::Initialize) => {
                                let enc = result
                                    .pointer("/capabilities/positionEncoding")
                                    .and_then(Value::as_str);
                                let _ = reply.send(json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
                                Some(LspEvent::Ready {
                                    utf32: enc == Some("utf-32"),
                                })
                            }
                            Some(Pending::Completion) => Some(LspEvent::Completion {
                                items: parse_completion(&result),
                            }),
                            Some(Pending::Hover) => {
                                hover_text(&result).map(|text| LspEvent::Hover { text })
                            }
                            Some(Pending::Definition) => parse_location(&result)
                                .map(|(path, line, col)| LspEvent::Definition { path, line, col }),
                            _ => None,
                        };
                        if let Some(ev) = ev {
                            let _ = events.send(ev);
                        }
                    }
                    _ => {}
                }
            };
            let _ = events.send(LspEvent::Exited(reason));
            // keep `child` alive until the reader ends; dropping kills it
            // (the guard first, so anything clangd started goes too).
            drop(guard);
            drop(child);
        });

        client.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": path_to_uri(root),
                "capabilities": {
                    "general": {"positionEncodings": ["utf-32", "utf-16"]},
                    "textDocument": {
                        "publishDiagnostics": {"relatedInformation": false},
                        "completion": {"completionItem": {"snippetSupport": false}},
                        "hover": {"contentFormat": ["plaintext"]},
                        "synchronization": {"didSave": true}
                    }
                },
                "clientInfo": {"name": "lowlvl-cli"}
            }),
            Pending::Initialize,
        );
        Ok(client)
    }

    fn request(&self, method: &str, params: Value, kind: Pending) -> i64 {
        let id = {
            let mut g = self
                .next_id
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *g += 1;
            *g
        };
        if let Ok(mut p) = self.pending.lock() {
            p.insert(id, kind);
        }
        let _ = self
            .out
            .send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        id
    }

    fn notify(&self, method: &str, params: Value) {
        let _ = self
            .out
            .send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    pub fn did_open(&self, path: &Path, version: i32, text: &str) {
        let lang = match path.extension().and_then(|e| e.to_str()) {
            Some("c") => "c",
            _ => "cpp",
        };
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {"uri": path_to_uri(path), "languageId": lang, "version": version, "text": text}}),
        );
    }

    pub fn did_change(&self, path: &Path, version: i32, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": path_to_uri(path), "version": version}, "contentChanges": [{"text": text}]}),
        );
    }

    pub fn did_save(&self, path: &Path) {
        self.notify(
            "textDocument/didSave",
            json!({"textDocument": {"uri": path_to_uri(path)}}),
        );
    }

    pub fn did_close(&self, path: &Path) {
        self.notify(
            "textDocument/didClose",
            json!({"textDocument": {"uri": path_to_uri(path)}}),
        );
    }

    fn pos(path: &Path, line: u32, col: u32) -> Value {
        json!({"textDocument": {"uri": path_to_uri(path)}, "position": {"line": line, "character": col}})
    }

    pub fn completion(&self, path: &Path, line: u32, col: u32) {
        self.request(
            "textDocument/completion",
            Self::pos(path, line, col),
            Pending::Completion,
        );
    }

    pub fn hover(&self, path: &Path, line: u32, col: u32) {
        self.request(
            "textDocument/hover",
            Self::pos(path, line, col),
            Pending::Hover,
        );
    }

    pub fn definition(&self, path: &Path, line: u32, col: u32) {
        self.request(
            "textDocument/definition",
            Self::pos(path, line, col),
            Pending::Definition,
        );
    }

    pub fn shutdown(&self) {
        self.request("shutdown", Value::Null, Pending::Other);
        self.notify("exit", Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_round_trip() {
        let p = if cfg!(windows) {
            PathBuf::from(r"C:\My Sketches\blink.ino")
        } else {
            PathBuf::from("/home/u/My Sketches/blink#1.ino")
        };
        let uri = path_to_uri(&p);
        assert!(uri.starts_with("file:///"));
        assert!(uri.contains("%20"));
        let back = uri_to_path(&uri).unwrap();
        assert_eq!(
            back.to_string_lossy().replace('\\', "/"),
            p.to_string_lossy().replace('\\', "/")
        );
        assert!(uri_to_path("http://x").is_none());
        assert!(uri_to_path("file:///bad%2").is_some());
    }

    #[test]
    fn diagnostics_and_replies() {
        let params = json!({"uri": "file:///p/a.cpp", "diagnostics": [
            {"range": {"start": {"line": 4, "character": 2}, "end": {"line": 4, "character": 5}}, "severity": 1, "message": "use of undeclared identifier 'x'", "code": "undeclared_var_use"},
            {"range": {"start": {"line": 0, "character": 0}}, "severity": 2, "message": "unused"}
        ]});
        let (path, d) = parse_diagnostics(&params).unwrap();
        assert_eq!(path, PathBuf::from("/p/a.cpp"));
        assert_eq!(d.len(), 2);
        assert_eq!(
            d[0].span,
            Some(Span {
                line: 5,
                col: Some(3)
            })
        );
        assert_eq!(d[1].severity, Severity::Warning);

        let c = parse_completion(&json!({"isIncomplete": false, "items": [
            {"label": " digitalWrite(uint8_t pin, uint8_t val)", "insertText": "digitalWrite", "detail": "void"},
            {"label": "delay", "textEdit": {"newText": "delay", "range": {}}}
        ]}));
        assert_eq!(c[0].insert, "digitalWrite");
        assert_eq!(c[1].insert, "delay");

        let loc = parse_location(
            &json!([{"uri": "file:///p/b.h", "range": {"start": {"line": 9, "character": 4}}}]),
        )
        .unwrap();
        assert_eq!(loc, (PathBuf::from("/p/b.h"), 9, 4));
        assert_eq!(
            hover_text(&json!({"contents": {"kind": "plaintext", "value": "int x"}})).as_deref(),
            Some("int x")
        );
        let f = frame(&json!({"a": 1}));
        assert!(
            String::from_utf8(f)
                .unwrap()
                .starts_with("Content-Length: 7\r\n\r\n")
        );
    }
}
