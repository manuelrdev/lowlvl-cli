// SPDX-License-Identifier: Apache-2.0
//! Unified diagnostic model shared by every producer (compilers, linker,
//! arduino-cli, clangd, clang-tidy, cppcheck) and every presenter.
//!
//! All parsers in this module are *total*: they accept arbitrary bytes and
//! never panic. Lines they do not recognise are simply not diagnostics.

mod arduino;
mod gcc;
mod msvc;
mod tidy;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use arduino::{ArduinoCompileResult, SectionSize, parse_arduino_compile_json};
pub use gcc::parse_gcc;
pub use msvc::parse_msvc_line;
pub use tidy::{CPPCHECK_TEMPLATE, parse_clang_tidy, parse_cppcheck};

/// Severity, ordered so that sorting puts errors first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Note,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Info => "info",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Severity::Error => "✖",
            Severity::Warning => "⚠",
            Severity::Note | Severity::Info => "ℹ",
        }
    }
}

/// Which tool produced a diagnostic. The store keeps one generation per source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Compiler,
    Linker,
    Clangd,
    ClangTidy,
    Cppcheck,
}

/// 1-based line and optional 1-based column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Span {
    pub line: u32,
    pub col: Option<u32>,
}

/// A secondary location attached to a diagnostic (notes, include chain).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Related {
    pub path: Option<PathBuf>,
    pub span: Option<Span>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub source: Source,
    pub severity: Severity,
    pub path: Option<PathBuf>,
    pub span: Option<Span>,
    pub message: String,
    /// Warning flag (`-Wunused-variable`), MSVC code (`C2143`) or check id.
    pub code: Option<String>,
    /// Enclosing context such as `In function 'void loop()'`.
    pub context: Option<String>,
    pub notes: Vec<Related>,
}

impl Diagnostic {
    pub fn new(source: Source, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            source,
            severity,
            path: None,
            span: None,
            message: message.into(),
            code: None,
            context: None,
            notes: Vec::new(),
        }
    }

    /// `blink.ino:42:15` style location, or `-` when unknown.
    pub fn location(&self) -> String {
        let file = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().into_owned());
        match (file, self.span) {
            (Some(f), Some(Span { line, col: Some(c) })) => format!("{f}:{line}:{c}"),
            (Some(f), Some(Span { line, col: None })) => format!("{f}:{line}"),
            (Some(f), None) => f,
            (None, _) => "-".to_string(),
        }
    }

    fn dedup_key(&self) -> (Option<&PathBuf>, Option<Span>, Severity, &str) {
        (
            self.path.as_ref(),
            self.span,
            self.severity,
            self.message.as_str(),
        )
    }
}

/// An ordered, de-duplicated collection of diagnostics from one run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticSet {
    items: Vec<Diagnostic>,
}

impl DiagnosticSet {
    pub fn new(items: Vec<Diagnostic>) -> Self {
        let mut out: Vec<Diagnostic> = Vec::with_capacity(items.len());
        for d in items {
            if !out.iter().any(|o| o.dedup_key() == d.dedup_key()) {
                out.push(d);
            }
        }
        // Stable sort: errors first, then warnings, then by file and line.
        out.sort_by(|a, b| {
            a.severity
                .cmp(&b.severity)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.span.cmp(&b.span))
        });
        Self { items: out }
    }

    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn count(&self, severity: Severity) -> usize {
        self.items.iter().filter(|d| d.severity == severity).count()
    }

    pub fn has_errors(&self) -> bool {
        self.items.iter().any(|d| d.severity == Severity::Error)
    }
}

/// Decode tool output that may contain invalid UTF-8 or CRLF line endings.
pub(crate) fn lossy_lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect()
}

/// Split `path:line[:col]` from the right, tolerating Windows drive letters.
/// Returns `(path, span)`; `path` may be a program name such as `cc1plus`.
pub(crate) fn split_location(loc: &str) -> (Option<PathBuf>, Option<Span>) {
    let loc = loc.trim();
    if loc.is_empty() {
        return (None, None);
    }
    let mut parts = loc.rsplitn(3, ':');
    let last = parts.next().unwrap_or("");
    let mid = parts.next();
    let rest = parts.next();
    let num = |s: &str| -> Option<u32> {
        if !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    match (num(last), mid.and_then(num), rest) {
        (Some(col), Some(line), Some(path)) if !path.is_empty() => (
            Some(PathBuf::from(path)),
            Some(Span {
                line,
                col: Some(col),
            }),
        ),
        (Some(line), _, _) => {
            // `path:line` — everything left of the last colon is the path.
            let path = loc.rsplit_once(':').map(|(p, _)| p).unwrap_or("");
            if path.is_empty() {
                (None, None)
            } else {
                (Some(PathBuf::from(path)), Some(Span { line, col: None }))
            }
        }
        _ => (Some(PathBuf::from(loc)), None),
    }
}

/// Extract a trailing `[-Wflag]` / `[check-name]` code from a message.
pub(crate) fn split_code(message: &str) -> (String, Option<String>) {
    let trimmed = message.trim_end();
    if let Some(stripped) = trimmed.strip_suffix(']')
        && let Some(open) = stripped.rfind(" [")
    {
        let code = &stripped[open + 2..];
        if !code.is_empty() && !code.contains(' ') {
            return (stripped[..open].to_string(), Some(code.to_string()));
        }
    }
    (trimmed.to_string(), None)
}

/// Does this path look like a source file (as opposed to an object file or program)?
pub(crate) fn is_source_path(path: &std::path::Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some(
            "c" | "cc"
                | "cpp"
                | "cxx"
                | "c++"
                | "h"
                | "hh"
                | "hpp"
                | "hxx"
                | "ino"
                | "pde"
                | "s"
                | "tpp"
                | "ipp"
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_location_variants() {
        assert_eq!(
            split_location("src/main.cpp:12:5"),
            (
                Some("src/main.cpp".into()),
                Some(Span {
                    line: 12,
                    col: Some(5)
                })
            )
        );
        assert_eq!(
            split_location(r"C:\Users\me\blink.ino:42:15"),
            (
                Some(r"C:\Users\me\blink.ino".into()),
                Some(Span {
                    line: 42,
                    col: Some(15)
                })
            )
        );
        assert_eq!(
            split_location(r"C:\x\a.S:3"),
            (Some(r"C:\x\a.S".into()), Some(Span { line: 3, col: None }))
        );
        assert_eq!(split_location("cc1plus"), (Some("cc1plus".into()), None));
        assert_eq!(split_location(""), (None, None));
        assert_eq!(split_location(":12"), (None, None));
    }

    #[test]
    fn split_code_variants() {
        assert_eq!(
            split_code("unused variable 'x' [-Wunused-variable]"),
            (
                "unused variable 'x'".to_string(),
                Some("-Wunused-variable".to_string())
            )
        );
        assert_eq!(
            split_code("array [3 items]"),
            ("array [3 items]".into(), None)
        );
        assert_eq!(split_code("plain"), ("plain".into(), None));
    }

    #[test]
    fn set_sorts_and_dedups() {
        let mut w = Diagnostic::new(Source::Compiler, Severity::Warning, "w");
        w.path = Some("a.c".into());
        let mut e = Diagnostic::new(Source::Compiler, Severity::Error, "e");
        e.path = Some("b.c".into());
        let set = DiagnosticSet::new(vec![w.clone(), e.clone(), w]);
        assert_eq!(set.len(), 2);
        assert_eq!(set.items()[0].severity, Severity::Error);
        assert_eq!(set.count(Severity::Warning), 1);
        assert!(set.has_errors());
    }
}
