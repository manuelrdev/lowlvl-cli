// SPDX-License-Identifier: Apache-2.0
//! MSVC (`cl.exe` / `link.exe`) diagnostic lines:
//! `C:\p\main.cpp(12,3): error C2143: syntax error: missing ';'`
//! `main.obj : error LNK2019: unresolved external symbol foo`

use super::{Diagnostic, Severity, Source, Span, is_source_path};
use std::path::PathBuf;

const MARKERS: &[(&str, Severity)] = &[
    (": fatal error ", Severity::Error),
    (": error ", Severity::Error),
    (": warning ", Severity::Warning),
    (": note", Severity::Note),
];

/// Parse a single MSVC-style line. Returns `None` if it is not one.
pub fn parse_msvc_line(t: &str) -> Option<Diagnostic> {
    let (pos, len, severity) = MARKERS
        .iter()
        .filter_map(|(m, s)| t.find(m).map(|p| (p, m.len(), *s)))
        .min_by_key(|(p, _, _)| *p)?;
    let left = t[..pos].trim_end();
    let right = &t[pos + len..];
    let (code, message) = match right.split_once(": ") {
        Some((c, m))
            if !c.is_empty() && c.len() <= 12 && c.chars().all(|ch| ch.is_ascii_alphanumeric()) =>
        {
            (Some(c.to_string()), m.to_string())
        }
        _ if severity == Severity::Note => (None, right.trim_start_matches(':').trim().to_string()),
        _ => return None,
    };

    let (path, span) = match left.strip_suffix(')').and_then(|l| l.rsplit_once('(')) {
        Some((p, nums)) => {
            let mut it = nums.split(',').map(|n| n.trim().parse::<u32>().ok());
            match (it.next().flatten(), it.next()) {
                (Some(line), None) => (Some(PathBuf::from(p)), Some(Span { line, col: None })),
                (Some(line), Some(Some(col))) => (
                    Some(PathBuf::from(p)),
                    Some(Span {
                        line,
                        col: Some(col),
                    }),
                ),
                _ => return None,
            }
        }
        None => {
            let p = PathBuf::from(left);
            (is_source_path(&p).then_some(p), None)
        }
    };
    if path.is_none() && code.is_none() {
        return None;
    }

    let source = if code.as_deref().is_some_and(|c| c.starts_with("LNK")) {
        Source::Linker
    } else {
        Source::Compiler
    };
    let mut d = Diagnostic::new(source, severity, message);
    d.path = path;
    d.span = span;
    d.code = code;
    Some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_error_with_column() {
        let d = parse_msvc_line(
            r"C:\proj\src\main.cpp(12,3): error C2143: syntax error: missing ';' before '}'",
        )
        .unwrap();
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code.as_deref(), Some("C2143"));
        assert_eq!(d.message, "syntax error: missing ';' before '}'");
        assert_eq!(
            d.span,
            Some(Span {
                line: 12,
                col: Some(3)
            })
        );
    }

    #[test]
    fn warning_without_column() {
        let d = parse_msvc_line(r"a.c(7): warning C4244: '=': conversion from 'double' to 'int'")
            .unwrap();
        assert_eq!(d.severity, Severity::Warning);
        assert_eq!(d.span, Some(Span { line: 7, col: None }));
    }

    #[test]
    fn linker_error() {
        let d = parse_msvc_line(
            "main.obj : error LNK2019: unresolved external symbol foo referenced in function main",
        )
        .unwrap();
        assert_eq!(d.source, Source::Linker);
        assert_eq!(d.path, None);
    }

    #[test]
    fn rejects_plain_text() {
        assert!(parse_msvc_line("Compiling: there was an error somewhere").is_none());
        assert!(parse_msvc_line("x : error is fine").is_none());
    }
}
