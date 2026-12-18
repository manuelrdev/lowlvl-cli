// SPDX-License-Identifier: Apache-2.0
//! Static analyzers: clang-tidy (GCC-style output) and cppcheck (custom template).

use super::{Diagnostic, Severity, Source, lossy_lines, parse_gcc, split_code, split_location};

/// Template passed to `cppcheck --template=...` so its output is parseable.
pub const CPPCHECK_TEMPLATE: &str = "{file}:{line}:{column}: {severity}: {message} [{id}]";

pub fn parse_clang_tidy(bytes: &[u8]) -> Vec<Diagnostic> {
    let mut out = parse_gcc(bytes, Source::ClangTidy);
    for d in &mut out {
        if d.source == Source::Compiler {
            d.source = Source::ClangTidy;
        }
    }
    out
}

/// Parse cppcheck output produced with [`CPPCHECK_TEMPLATE`].
pub fn parse_cppcheck(bytes: &[u8]) -> Vec<Diagnostic> {
    const SEVS: &[(&str, Severity)] = &[
        (": error: ", Severity::Error),
        (": warning: ", Severity::Warning),
        (": style: ", Severity::Warning),
        (": performance: ", Severity::Warning),
        (": portability: ", Severity::Warning),
        (": information: ", Severity::Info),
    ];
    let mut out = Vec::new();
    for line in lossy_lines(bytes) {
        let Some((pos, len, sev)) = SEVS
            .iter()
            .filter_map(|(m, s)| line.find(m).map(|p| (p, m.len(), *s)))
            .min_by_key(|(p, _, _)| *p)
        else {
            continue;
        };
        let (path, span) = split_location(&line[..pos]);
        let (message, code) = split_code(&line[pos + len..]);
        // cppcheck emits `nofile:0:0:` for global findings.
        let (path, span) = if span.is_some_and(|s| s.line == 0) {
            (None, None)
        } else {
            (path, span)
        };
        let mut d = Diagnostic::new(Source::Cppcheck, sev, message);
        d.path = path;
        d.span = span;
        d.code = code;
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cppcheck_template() {
        let out = parse_cppcheck(
            b"src/a.cpp:10:5: style: Variable 'x' is assigned a value that is never used. [unreadVariable]\n\
              nofile:0:0: information: Too many #ifdef configurations [toomanyconfigs]\n\
              Checking src/a.cpp ...\n",
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].severity, Severity::Warning);
        assert_eq!(out[0].code.as_deref(), Some("unreadVariable"));
        assert_eq!(out[1].path, None);
    }

    #[test]
    fn clang_tidy_tags_source() {
        let out =
            parse_clang_tidy(b"/p/main.cpp:3:7: warning: use nullptr [modernize-use-nullptr]\n");
        assert_eq!(out[0].source, Source::ClangTidy);
        assert_eq!(out[0].code.as_deref(), Some("modernize-use-nullptr"));
    }
}
