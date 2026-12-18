// SPDX-License-Identifier: Apache-2.0
//! `arduino-cli compile --format json` result mapping (lenient across 0.x / 1.x).

use super::{Diagnostic, DiagnosticSet, Severity, Source, parse_gcc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionSize {
    pub name: String,
    pub size: u64,
    /// 0 when the board does not declare a maximum.
    pub max_size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArduinoCompileResult {
    pub success: bool,
    pub diagnostics: DiagnosticSet,
    pub build_path: Option<PathBuf>,
    pub sections: Vec<SectionSize>,
    pub compiler_out: String,
    pub compiler_err: String,
    /// Top-level error message (e.g. "Platform 'esp32:esp32' not found").
    pub error: Option<String>,
}

/// Parse the JSON document printed by `arduino-cli compile --format json`.
/// Invalid JSON yields a failed result whose error explains why; never panics.
pub fn parse_arduino_compile_json(bytes: &[u8]) -> ArduinoCompileResult {
    let v: Value = match serde_json::from_slice(bytes) {
        Ok(v) => v,
        Err(e) => {
            // arduino-cli prints plain text when it fails before compiling.
            let text = String::from_utf8_lossy(bytes).trim().to_string();
            let mut res = ArduinoCompileResult {
                error: Some(if text.is_empty() {
                    format!("arduino-cli produced no JSON output ({e})")
                } else {
                    text.clone()
                }),
                compiler_err: text,
                ..Default::default()
            };
            res.diagnostics =
                DiagnosticSet::new(parse_gcc(res.compiler_err.as_bytes(), Source::Compiler));
            return res;
        }
    };

    let s = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let compiler_out = s("compiler_out");
    let compiler_err = s("compiler_err");
    let error = v
        .get("error")
        .and_then(Value::as_str)
        .filter(|e| !e.is_empty())
        .map(str::to_string);

    let builder = v.get("builder_result");
    let build_path = builder
        .and_then(|b| b.get("build_path"))
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    let sections = builder
        .and_then(|b| b.get("executable_sections_size"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| {
                    Some(SectionSize {
                        name: s.get("name")?.as_str()?.to_string(),
                        size: s.get("size").and_then(Value::as_u64).unwrap_or(0),
                        max_size: s.get("max_size").and_then(Value::as_u64).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut diags = parse_gcc(compiler_err.as_bytes(), Source::Compiler);
    // Warnings are sometimes printed on stdout by some cores.
    diags.extend(
        parse_gcc(compiler_out.as_bytes(), Source::Compiler)
            .into_iter()
            .filter(|d| d.severity != Severity::Info),
    );
    let explicit_success = v.get("success").and_then(Value::as_bool);
    let success = explicit_success
        .unwrap_or_else(|| error.is_none() && !diags.iter().any(|d| d.severity == Severity::Error));
    if !success
        && diags.is_empty()
        && let Some(e) = &error
    {
        diags.push(Diagnostic::new(
            Source::Compiler,
            Severity::Error,
            e.clone(),
        ));
    }

    ArduinoCompileResult {
        success,
        diagnostics: DiagnosticSet::new(diags),
        build_path,
        sections,
        compiler_out,
        compiler_err,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_with_sections() {
        let r = parse_arduino_compile_json(
            br#"{"compiler_out":"Sketch uses 924 bytes","compiler_err":"","builder_result":{"build_path":"/tmp/b","executable_sections_size":[{"name":"text","size":924,"max_size":32256},{"name":"data","size":9,"max_size":2048}]},"success":true}"#,
        );
        assert!(r.success);
        assert!(r.diagnostics.is_empty());
        assert_eq!(r.sections.len(), 2);
        assert_eq!(r.sections[0].max_size, 32256);
        assert_eq!(r.build_path, Some(PathBuf::from("/tmp/b")));
    }

    #[test]
    fn failure_parses_compiler_err() {
        let r = parse_arduino_compile_json(
            br#"{"compiler_out":"","compiler_err":"/s/blink.ino: In function 'void loop()':\n/s/blink.ino:9:3: error: expected ';' before '}' token\n","success":false,"error":"exit status 1"}"#,
        );
        assert!(!r.success);
        assert_eq!(r.diagnostics.len(), 1);
        assert_eq!(r.diagnostics.items()[0].location(), "blink.ino:9:3");
    }

    #[test]
    fn plain_text_error() {
        let r =
            parse_arduino_compile_json(b"Error during build: Platform 'esp32:esp32' not found\n");
        assert!(!r.success);
        assert!(r.error.unwrap().contains("not found"));
    }

    #[test]
    fn error_without_diagnostics_is_surfaced() {
        let r = parse_arduino_compile_json(br#"{"success":false,"error":"Invalid FQBN"}"#);
        assert_eq!(r.diagnostics.len(), 1);
        assert_eq!(r.diagnostics.items()[0].message, "Invalid FQBN");
    }

    proptest::proptest! {
        #[test]
        fn never_panics(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            let _ = parse_arduino_compile_json(&bytes);
        }
    }
}
