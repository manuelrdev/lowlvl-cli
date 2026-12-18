// SPDX-License-Identifier: Apache-2.0
//! Clean-room `.ino` → C++ "shadow" translation so clangd can analyse
//! Arduino sketches (no code from arduino-language-server is used).
//!
//! The shadow is `#include <Arduino.h>` + the sketch, with auto-generated
//! prototypes inserted before the first function definition (as the Arduino
//! builder does). [`LineMap`] converts positions both ways.

use lowlvl_core::lex::{LexState, TokenKind, tokenize_line};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMap {
    header: usize,
    insert_at: usize,
    protos: usize,
}

impl LineMap {
    /// Sketch line (0-based) → shadow line.
    pub fn to_shadow(&self, line: usize) -> usize {
        if line < self.insert_at {
            line + self.header
        } else {
            line + self.header + self.protos
        }
    }

    /// Shadow line → sketch line, or `None` for generated lines.
    pub fn to_sketch(&self, line: usize) -> Option<usize> {
        let first_gen = self.insert_at + self.header;
        if line < self.header {
            None
        } else if line < first_gen {
            Some(line - self.header)
        } else if line < first_gen + self.protos {
            None
        } else {
            Some(line - self.header - self.protos)
        }
    }
}

#[derive(Debug, Clone)]
pub struct Shadow {
    pub text: String,
    pub map: LineMap,
}

const NOT_FUNCS: &[&str] = &[
    "if", "for", "while", "switch", "else", "return", "do", "sizeof", "catch", "case",
];

/// Build the shadow C++ for sketch text.
pub fn build(sketch: &str) -> Shadow {
    let lines: Vec<&str> = sketch.split('\n').collect();
    let mut depth: i32 = 0;
    let mut state = LexState::Normal;
    let mut protos: Vec<String> = Vec::new();
    let mut insert_at: Option<usize> = None;

    for (i, line) in lines.iter().enumerate() {
        let (toks, next) = tokenize_line(line, &state);
        let start_depth = depth;
        let mut first_ident: Option<&str> = None;
        let mut func_name: Option<&str> = None;
        for t in &toks {
            let text = &line[t.start..t.end];
            match t.kind {
                TokenKind::Punctuation if text == "{" => depth += 1,
                TokenKind::Punctuation if text == "}" => depth = (depth - 1).max(0),
                TokenKind::Whitespace | TokenKind::Comment => {}
                _ => {
                    if first_ident.is_none() {
                        first_ident = Some(text);
                    }
                    if matches!(
                        t.kind,
                        TokenKind::Function | TokenKind::ArduinoBuiltin | TokenKind::Identifier
                    ) && func_name.is_none()
                        && line[t.end..].trim_start().starts_with('(')
                    {
                        func_name = Some(text);
                    }
                }
            }
        }
        state = next;
        if start_depth != 0 {
            continue;
        }
        let trimmed = line.trim();
        let opens_here = trimmed.ends_with('{');
        let opens_next = lines
            .get(i + 1)
            .is_some_and(|n| n.trim_start().starts_with('{'));
        let is_def = func_name.is_some()
            && (opens_here || opens_next)
            && !trimmed.starts_with('#')
            && !trimmed.ends_with(';')
            && first_ident.is_some_and(|f| !NOT_FUNCS.contains(&f) && f != func_name.unwrap_or(""))
            && trimmed.contains(')');
        if is_def {
            insert_at.get_or_insert(i);
            if let Some(close) = trimmed.rfind(')') {
                let sig = trimmed[..=close].trim().to_string();
                // Default arguments may only appear once; skip such prototypes.
                if !sig.contains('=') && !protos.contains(&format!("{sig};")) {
                    protos.push(format!("{sig};"));
                }
            }
        }
    }

    let header = ["#include <Arduino.h>"];
    let insert_at = insert_at.unwrap_or(0);
    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + header.len() + protos.len());
    out.extend(header);
    out.extend(&lines[..insert_at.min(lines.len())]);
    out.extend(protos.iter().map(String::as_str));
    out.extend(&lines[insert_at.min(lines.len())..]);
    Shadow {
        text: out.join("\n"),
        map: LineMap {
            header: header.len(),
            insert_at,
            protos: protos.len(),
        },
    }
}

/// Shadow file path for a sketch inside the project's `.lowlvl/clangd/`.
pub fn shadow_path(project_root: &Path, ino: &Path) -> PathBuf {
    let name = ino
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sketch.ino".into());
    project_root
        .join(".lowlvl")
        .join("clangd")
        .join(format!("{name}.cpp"))
}

/// Rewrite arduino-cli's `compile_commands.json` (from `build_dir`) so the
/// entry for `<build>/sketch/<name>.ino.cpp` points at our shadow file and
/// other sketch sources point back at the real files. Returns the new DB.
pub fn rewrite_compile_db(
    db: &Value,
    build_dir: &Path,
    sketch_root: &Path,
    shadow: &Path,
) -> Value {
    let build_sketch = build_dir.join("sketch");
    let bs = build_sketch.to_string_lossy().replace('\\', "/");
    let shadow_s = shadow.to_string_lossy().into_owned();
    let entries = db.as_array().cloned().unwrap_or_default();
    let out: Vec<Value> = entries
        .into_iter()
        .filter_map(|mut e| {
            let file = e.get("file")?.as_str()?.replace('\\', "/");
            let rel = file.strip_prefix(&bs)?.trim_start_matches('/').to_string();
            let target = if rel.ends_with(".ino.cpp") {
                shadow_s.clone()
            } else {
                sketch_root.join(&rel).to_string_lossy().into_owned()
            };
            let orig = e.get("file")?.as_str()?.to_string();
            if let Some(args) = e.get_mut("arguments").and_then(Value::as_array_mut) {
                for a in args.iter_mut() {
                    if a.as_str() == Some(orig.as_str()) {
                        *a = Value::String(target.clone());
                    }
                }
            }
            if let Some(cmd) = e
                .get("command")
                .and_then(Value::as_str)
                .map(|c| c.replace(&orig, &target))
            {
                e["command"] = Value::String(cmd);
            }
            e["file"] = Value::String(target);
            Some(e)
        })
        .collect();
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKETCH: &str = "#define LED 13\nint count = 0;\n\nvoid setup() {\n  blinkTimes(3);\n}\n\nvoid loop()\n{\n  if (x) {\n  }\n}\n\nstatic int blinkTimes(int n) {\n  return n; // }\n}\n";

    #[test]
    fn prototypes_and_map() {
        let s = build(SKETCH);
        let lines: Vec<&str> = s.text.lines().collect();
        assert_eq!(lines[0], "#include <Arduino.h>");
        // inserted before `void setup()` (sketch line 3)
        assert_eq!(lines[4], "void setup();");
        assert_eq!(lines[5], "void loop();");
        assert_eq!(lines[6], "static int blinkTimes(int n);");
        assert_eq!(s.map.to_shadow(0), 1);
        assert_eq!(s.map.to_shadow(3), 7);
        assert_eq!(lines[7], "void setup() {");
        assert_eq!(s.map.to_sketch(7), Some(3));
        assert_eq!(s.map.to_sketch(5), None);
        assert_eq!(s.map.to_sketch(0), None);
        assert_eq!(s.map.to_sketch(2), Some(1));
        for l in 0..SKETCH.lines().count() {
            assert_eq!(s.map.to_sketch(s.map.to_shadow(l)), Some(l));
        }
    }

    #[test]
    fn no_functions() {
        let s = build("int x;\n");
        assert_eq!(s.map.to_shadow(0), 1);
        assert!(s.text.starts_with("#include <Arduino.h>\nint x;"));
    }

    #[test]
    fn rewrite_db() {
        let db = serde_json::json!([
            {"directory": "/b", "file": "/b/sketch/Blink.ino.cpp", "arguments": ["avr-g++", "-c", "/b/sketch/Blink.ino.cpp", "-o", "/b/x.o"]},
            {"directory": "/b", "file": "/b/sketch/util.cpp", "arguments": ["avr-g++", "-c", "/b/sketch/util.cpp"]},
            {"directory": "/b", "file": "/b/core/wiring.c", "arguments": ["avr-gcc"]}
        ]);
        let out = rewrite_compile_db(
            &db,
            Path::new("/b"),
            Path::new("/s/Blink"),
            Path::new("/s/Blink/.lowlvl/clangd/Blink.ino.cpp"),
        );
        let arr = out.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["file"], "/s/Blink/.lowlvl/clangd/Blink.ino.cpp");
        assert_eq!(
            arr[0]["arguments"][2],
            "/s/Blink/.lowlvl/clangd/Blink.ino.cpp"
        );
        assert!(arr[1]["file"].as_str().unwrap().ends_with("util.cpp"));
    }
}
