// SPDX-License-Identifier: Apache-2.0
//! `.ino` sketch → C++ translation unit, as the Arduino builder does it:
//! `#include <Arduino.h>`, the sketch, and auto-generated prototypes
//! inserted before the first function definition. Used for clangd's shadow
//! documents and for `lowlvl-sim`'s virtual-HAL builds. [`LineMap`]
//! converts line numbers both ways.

use crate::lex::{LexState, TokenKind, tokenize_line};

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
