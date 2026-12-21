// SPDX-License-Identifier: Apache-2.0
//! Integrated debugger: one session API over GDB/MI (`gdb`, `lldb-mi`) and
//! the Debug Adapter Protocol (`lldb-dap`, the debugger Xcode and LLVM ship).
//!
//! The IDE sends [`Command`]s; the session answers with [`DebugEvent`]s.
//! After every stop it reports the call stack, locals, registers and watch
//! expressions on its own, so the panel is always current.

pub mod dap;
pub mod mi;
mod session;

pub use session::{DebugSession, Launch, MACOS_DEBUG_HINT, debugging_allowed, start};

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backend {
    /// `gdb --interpreter=mi2`
    Gdb(PathBuf),
    /// `lldb-mi` (MI front end for LLDB)
    LldbMi(PathBuf),
    /// `lldb-dap` (DAP)
    LldbDap(PathBuf),
}

impl Backend {
    pub fn label(&self) -> &'static str {
        match self {
            Backend::Gdb(_) => "GDB/MI",
            Backend::LldbMi(_) => "LLDB/MI",
            Backend::LldbDap(_) => "LLDB (DAP)",
        }
    }
    pub fn program(&self) -> &Path {
        match self {
            Backend::Gdb(p) | Backend::LldbMi(p) | Backend::LldbDap(p) => p,
        }
    }
}

/// Pick a debugger: LLDB first on macOS (GDB cannot debug Apple Silicon
/// programs without code signing), GDB first elsewhere.
pub fn pick_backend(
    gdb: Option<PathBuf>,
    lldb_mi: Option<PathBuf>,
    lldb_dap: Option<PathBuf>,
    macos: bool,
) -> Option<Backend> {
    let dap = lldb_dap.map(Backend::LldbDap);
    let mi = lldb_mi.map(Backend::LldbMi);
    let g = gdb.map(Backend::Gdb);
    if macos {
        dap.or(mi).or(g)
    } else {
        g.or(dap).or(mi)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub level: u32,
    pub func: String,
    pub file: Option<PathBuf>,
    pub line: Option<u32>,
    pub addr: Option<String>,
}

impl Frame {
    pub fn location(&self) -> String {
        match (&self.file, self.line) {
            (Some(f), Some(l)) => format!(
                "{}:{l}",
                f.file_name().map_or_else(
                    || f.display().to_string(),
                    |n| n.to_string_lossy().into_owned()
                )
            ),
            _ => self.addr.clone().unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub value: String,
    pub ty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Breakpoints of one file (replaces that file's set).
    SetBreakpoints(PathBuf, Vec<u32>),
    SetWatches(Vec<String>),
    Continue,
    StepOver,
    StepInto,
    StepOut,
    Pause,
    /// Show another frame's locals.
    SelectFrame(u32),
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugEvent {
    Started(String),
    Running,
    Stopped {
        reason: String,
        frame: Option<Frame>,
    },
    Stack(Vec<Frame>),
    Locals(Vec<Var>),
    Registers(Vec<Var>),
    Watches(Vec<Var>),
    /// Program or debugger output (`true` for stderr / debugger log).
    Output(String, bool),
    /// `(file, line, verified)` after the debugger placed breakpoints.
    Breakpoints(Vec<(PathBuf, u32, bool)>),
    Error(String),
    Exited(Option<i32>),
}

/// Rows kept per list (locals, registers, frames).
pub const LIST_MAX: usize = 256;
/// Characters kept per value.
pub const VALUE_MAX: usize = 512;

pub(crate) fn clip(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(VALUE_MAX)
        .collect();
    s.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_order() {
        let g = Some(PathBuf::from("/usr/bin/gdb"));
        let d = Some(PathBuf::from("/usr/bin/lldb-dap"));
        assert_eq!(
            pick_backend(g.clone(), None, d.clone(), true),
            Some(Backend::LldbDap(d.clone().unwrap()))
        );
        assert_eq!(
            pick_backend(g.clone(), None, d.clone(), false),
            Some(Backend::Gdb(g.clone().unwrap()))
        );
        assert_eq!(
            pick_backend(None, None, d.clone(), false).unwrap().label(),
            "LLDB (DAP)"
        );
        assert_eq!(pick_backend(None, None, None, true), None);
        assert_eq!(clip("a\u{1b}[31mb\nc"), "a[31mb c");
        let f = Frame {
            level: 0,
            func: "main".into(),
            file: Some("/x/main.c".into()),
            line: Some(3),
            addr: None,
        };
        assert_eq!(f.location(), "main.c:3");
    }
}
