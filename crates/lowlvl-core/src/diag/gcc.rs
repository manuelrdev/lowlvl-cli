// SPDX-License-Identifier: Apache-2.0
//! GCC / Clang / GNU as / GNU ld text diagnostic parser.
//!
//! Covers host gcc/clang, avr-gcc, arm-none-eabi-gcc, xtensa/riscv ESP
//! toolchains and arduino-cli's `compiler_err` stream. Compilers should be
//! invoked with `-fdiagnostics-color=never`; stray ANSI escapes are stripped anyway.

use super::{
    Diagnostic, Related, Severity, Source, is_source_path, lossy_lines, parse_msvc_line,
    split_code, split_location,
};

const MARKERS: &[(&str, Severity)] = &[
    (": fatal error: ", Severity::Error),
    (": error: ", Severity::Error),
    (": Error: ", Severity::Error),
    (": warning: ", Severity::Warning),
    (": Warning: ", Severity::Warning),
    (": note: ", Severity::Note),
    (": remark: ", Severity::Info),
];

/// Parse compiler/linker output. `source` is used for ordinary diagnostics;
/// linker diagnostics are always tagged [`Source::Linker`].
pub fn parse_gcc(bytes: &[u8], source: Source) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    let mut last_primary: Option<usize> = None;
    let mut includes: Vec<Related> = Vec::new();
    let mut context: Option<(String, String)> = None;

    for raw in lossy_lines(bytes) {
        let line = strip_ansi(&raw);
        let t = line.trim_end();
        if t.trim().is_empty() {
            continue;
        }

        if let Some(rest) = t.strip_prefix("In file included from ") {
            includes.clear();
            includes.push(include_related(rest));
            continue;
        }
        if !includes.is_empty()
            && t.starts_with(' ')
            && let Some(rest) = t.trim_start().strip_prefix("from ")
        {
            includes.push(include_related(rest));
            continue;
        }
        // Source excerpts and caret lines are indented; real diagnostics never are.
        if t.starts_with(char::is_whitespace) {
            continue;
        }
        if let Some(ctx) = context_line(t) {
            context = ctx;
            continue;
        }
        if let Some(d) = linker_line(t) {
            if d.severity == Severity::Note {
                if let Some(i) = last_primary {
                    out[i].notes.push(Related {
                        path: d.path,
                        span: d.span,
                        message: d.message,
                    });
                }
                continue;
            }
            let mut d = d;
            if let Some((_, text)) = &context {
                d.context = Some(text.clone());
            }
            out.push(d);
            last_primary = Some(out.len() - 1);
            continue;
        }

        let Some((pos, len, severity)) = find_marker(t) else {
            if let Some(d) = parse_msvc_line(t) {
                out.push(d);
                last_primary = Some(out.len() - 1);
            }
            continue;
        };
        let (path, span) = split_location(&t[..pos]);
        // Program-name prefixes (`cc1plus:`, `collect2:`, `avr-g++:`) are not files.
        let path = path.filter(|p| span.is_some() || is_source_path(p));
        let (message, code) = split_code(&t[pos + len..]);

        if severity == Severity::Note
            && let Some(i) = last_primary
        {
            out[i].notes.push(Related {
                path,
                span,
                message,
            });
            continue;
        }

        let src = if message.contains("ld returned") {
            Source::Linker
        } else {
            source
        };
        let mut d = Diagnostic::new(src, severity, message);
        d.code = code;
        if let (Some((ctx_path, text)), Some(p)) = (&context, &path)
            && p.to_string_lossy() == ctx_path.as_str()
        {
            d.context = Some(text.clone());
        }
        d.path = path;
        d.span = span;
        d.notes.append(&mut includes);
        out.push(d);
        last_primary = Some(out.len() - 1);
    }
    out
}

fn find_marker(t: &str) -> Option<(usize, usize, Severity)> {
    MARKERS
        .iter()
        .filter_map(|(m, s)| t.find(m).map(|p| (p, m.len(), *s)))
        .min_by_key(|(p, _, _)| *p)
}

fn include_related(rest: &str) -> Related {
    let loc = rest.trim().trim_end_matches([',', ':']);
    let (path, span) = split_location(loc);
    Related {
        path,
        span,
        message: "included from here".to_string(),
    }
}

/// `file: In function 'void loop()':` → `Some(Some((file, text)))`;
/// `file: At global scope:` → `Some(None)` (clears context).
fn context_line(t: &str) -> Option<Option<(String, String)>> {
    let body = t.strip_suffix(':')?;
    if body.ends_with(": At global scope") {
        return Some(None);
    }
    for marker in [": In ", ": in "] {
        if let Some(idx) = body.find(marker) {
            let text = &body[idx + 2..];
            let looks_like_ctx = [
                "In function",
                "In member function",
                "In constructor",
                "In destructor",
                "In instantiation",
                "In static member function",
                "In lambda function",
                "In copy constructor",
                "in function",
            ]
            .iter()
            .any(|k| text.starts_with(k));
            if looks_like_ctx {
                let path = body[..idx].rsplit(": ").next().unwrap_or("").to_string();
                return Some(Some((path, text.to_string())));
            }
        }
    }
    None
}

fn linker_line(t: &str) -> Option<Diagnostic> {
    for (needle, severity) in [
        ("undefined reference to", Severity::Error),
        ("multiple definition of", Severity::Error),
        ("first defined here", Severity::Note),
    ] {
        if let Some(p) = t.find(needle) {
            let mut d = Diagnostic::new(Source::Linker, severity, t[p..].trim_end());
            let mut prefix = t[..p].trim_end().trim_end_matches(':').trim_end();
            if prefix.ends_with(')')
                && let Some(cut) = prefix.rfind(":(")
            {
                prefix = &prefix[..cut];
            }
            let prefix = prefix.rsplit(": ").next().unwrap_or("");
            let (path, span) = split_location(prefix);
            if let Some(path) = path.filter(|p| is_source_path(p)) {
                d.path = Some(path);
                d.span = span;
            }
            return Some(d);
        }
    }
    if (t.contains("region") && t.contains("overflowed by")) || t.contains("will not fit in region")
    {
        let start = t
            .find("region")
            .into_iter()
            .chain(t.find("section"))
            .min()
            .unwrap_or(0);
        return Some(Diagnostic::new(
            Source::Linker,
            Severity::Error,
            t[start..].trim_end(),
        ));
    }
    None
}

/// Remove CSI escape sequences (`ESC [ ... final`) defensively.
fn strip_ansi(s: &str) -> String {
    if !s.contains('\u{1b}') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Span;
    use std::path::PathBuf;

    fn parse(s: &str) -> Vec<Diagnostic> {
        parse_gcc(s.as_bytes(), Source::Compiler)
    }

    #[test]
    fn avr_gcc_missing_semicolon_with_context() {
        let out = parse(
            "/home/u/blink/blink.ino: In function 'void loop()':\n\
             /home/u/blink/blink.ino:42:15: error: expected ';' before 'digitalWrite'\n\
                delay(1000)\n\
                           ^\n\
                           ;\n\
             exit status 1\n",
        );
        assert_eq!(out.len(), 1);
        let d = &out[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.path, Some(PathBuf::from("/home/u/blink/blink.ino")));
        assert_eq!(
            d.span,
            Some(Span {
                line: 42,
                col: Some(15)
            })
        );
        assert_eq!(d.message, "expected ';' before 'digitalWrite'");
        assert_eq!(d.context.as_deref(), Some("In function 'void loop()'"));
        assert_eq!(d.location(), "blink.ino:42:15");
    }

    #[test]
    fn modern_gcc_excerpt_and_warning_flag_and_note() {
        let out = parse(
            "main.c:5:9: warning: unused variable 'x' [-Wunused-variable]\n\
             \x20   5 |     int x = 3;\n\
             \x20     |         ^\n\
             main.c:9:3: error: too few arguments to function 'f'\n\
             main.c:2:6: note: declared here\n\
             1 warning and 1 error generated.\n",
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].code.as_deref(), Some("-Wunused-variable"));
        assert_eq!(out[0].message, "unused variable 'x'");
        assert_eq!(out[1].notes.len(), 1);
        assert_eq!(out[1].notes[0].message, "declared here");
        assert_eq!(
            out[1].notes[0].span,
            Some(Span {
                line: 2,
                col: Some(6)
            })
        );
    }

    #[test]
    fn windows_paths_and_crlf() {
        let out = parse(
            "C:\\Users\\me\\Documents\\Arduino\\blink\\blink.ino:42:15: error: 'foo' was not declared in this scope\r\n",
        );
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].path,
            Some(PathBuf::from(
                "C:\\Users\\me\\Documents\\Arduino\\blink\\blink.ino"
            ))
        );
        assert_eq!(out[0].message, "'foo' was not declared in this scope");
    }

    #[test]
    fn include_chain_becomes_notes() {
        let out = parse(
            "In file included from src/a.h:3,\n\
             \x20                from src/main.cpp:1:\n\
             src/b.h:7:1: error: unknown type name 'uint8'\n",
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].notes.len(), 2);
        assert_eq!(out[0].notes[1].path, Some(PathBuf::from("src/main.cpp")));
        assert_eq!(out[0].notes[1].span, Some(Span { line: 1, col: None }));
    }

    #[test]
    fn fatal_missing_header() {
        let out = parse(
            "sketch.ino:1:10: fatal error: Servo2.h: No such file or directory\n\
             compilation terminated.\n",
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].message, "Servo2.h: No such file or directory");
    }

    #[test]
    fn program_prefix_has_no_path() {
        let out = parse("cc1plus: error: unrecognized command-line option '-mfoo'\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].path, None);
    }

    #[test]
    fn linker_errors() {
        let out = parse(
            "/usr/bin/ld: /tmp/ccA.o: in function `main':\n\
             main.c:(.text+0x9): undefined reference to `foo'\n\
             /tmp/x/sketch.ino.cpp.o: (.text.loop+0x4): undefined reference to `bar()'\n\
             collect2: error: ld returned 1 exit status\n",
        );
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|d| d.source == Source::Linker));
        assert_eq!(out[0].path, Some(PathBuf::from("main.c")));
        assert_eq!(out[0].message, "undefined reference to `foo'");
        assert_eq!(out[0].context.as_deref(), Some("in function `main'"));
        assert_eq!(out[1].path, None);
        assert_eq!(out[2].path, None);
    }

    #[test]
    fn linker_line_with_debug_line() {
        let out = parse("/src/main.c:5:(.text+0x9): undefined reference to `foo'\n");
        assert_eq!(out[0].path, Some(PathBuf::from("/src/main.c")));
        assert_eq!(out[0].span, Some(Span { line: 5, col: None }));
    }

    #[test]
    fn region_overflow() {
        let out = parse(
            "/x/bin/ld: firmware.elf section `.text' will not fit in region `text'\n\
             /x/bin/ld: region `text' overflowed by 1234 bytes\n",
        );
        assert_eq!(out.len(), 2);
        assert!(
            out[1]
                .message
                .starts_with("region `text' overflowed by 1234")
        );
    }

    #[test]
    fn assembler_capitalised() {
        let out = parse("boot.S:12: Error: bad instruction `mvo r1,r2'\n");
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].span,
            Some(Span {
                line: 12,
                col: None
            })
        );
    }

    #[test]
    fn ansi_is_stripped() {
        let out = parse("\x1b[01m\x1b[Ka.c:1:2:\x1b[m \x1b[01;31m\x1b[Kerror: \x1b[m\x1b[Kboom\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].message, "boom");
    }

    #[test]
    fn msvc_fallback() {
        let out =
            parse("C:\\p\\main.cpp(12,3): error C2143: syntax error: missing ';' before '}'\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code.as_deref(), Some("C2143"));
    }

    proptest::proptest! {
        #[test]
        fn never_panics(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..2048)) {
            let _ = parse_gcc(&bytes, Source::Compiler);
        }

        #[test]
        fn never_panics_on_marker_soup(s in "[a-z:0-9 \\\\/.()\\[\\]-]{0,40}(: error: |: note: |: warning: )[a-z:0-9 \\[\\]-]{0,40}") {
            let _ = parse_gcc(s.as_bytes(), Source::Compiler);
        }
    }
}
