// SPDX-License-Identifier: Apache-2.0
//! Line-incremental C / C++ / Arduino tokenizer for syntax highlighting.
//!
//! Each line is tokenized from the [`LexState`] left by the previous line, so
//! the editor only re-lexes from the first edited line until the state
//! converges. Token offsets are byte offsets that always fall on UTF-8 char
//! boundaries. The lexer is total: any input produces tokens that exactly
//! cover the line, with no gaps or overlaps.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Keyword,
    Type,
    Function,
    ArduinoBuiltin,
    Identifier,
    String,
    Char,
    Number,
    Comment,
    Preprocessor,
    Operator,
    Punctuation,
    Whitespace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

/// Multi-line constructs carried between lines.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LexState {
    #[default]
    Normal,
    BlockComment,
    /// Inside `R"delim( ... )delim"`; holds the delimiter.
    RawString(String),
}

const MAX_RAW_DELIM: usize = 16;

pub fn tokenize_line(line: &str, state: &LexState) -> (Vec<Token>, LexState) {
    let b = line.as_bytes();
    let n = b.len();
    let mut toks: Vec<Token> = Vec::new();
    let mut i = 0usize;
    let push = |toks: &mut Vec<Token>, kind, start, end| {
        if end > start {
            toks.push(Token { kind, start, end });
        }
    };

    match state {
        LexState::Normal => {}
        LexState::BlockComment => match find(b, 0, b"*/") {
            Some(p) => {
                push(&mut toks, TokenKind::Comment, 0, p + 2);
                i = p + 2;
            }
            None => {
                push(&mut toks, TokenKind::Comment, 0, n);
                return (toks, LexState::BlockComment);
            }
        },
        LexState::RawString(delim) => {
            let close = raw_close(delim);
            match find(b, 0, close.as_bytes()) {
                Some(p) => {
                    let end = p + close.len();
                    push(&mut toks, TokenKind::String, 0, end);
                    i = end;
                }
                None => {
                    push(&mut toks, TokenKind::String, 0, n);
                    return (toks, state.clone());
                }
            }
        }
    }

    let line_start_pp = b[i..]
        .iter()
        .take_while(|c| c.is_ascii_whitespace())
        .count()
        + i;
    let mut after_include = false;

    while i < n {
        let c = b[i];
        let start = i;

        if c.is_ascii_whitespace() {
            while i < n && b[i].is_ascii_whitespace() {
                i += 1;
            }
            push(&mut toks, TokenKind::Whitespace, start, i);
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            push(&mut toks, TokenKind::Comment, start, n);
            return (toks, LexState::Normal);
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            match find(b, i + 2, b"*/") {
                Some(p) => {
                    i = p + 2;
                    push(&mut toks, TokenKind::Comment, start, i);
                    continue;
                }
                None => {
                    push(&mut toks, TokenKind::Comment, start, n);
                    return (toks, LexState::BlockComment);
                }
            }
        }
        if c == b'#' && start == line_start_pp {
            i += 1;
            while i < n && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
            let word_start = i;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            after_include = &line[word_start..i] == "include" || &line[word_start..i] == "import";
            push(&mut toks, TokenKind::Preprocessor, start, i);
            continue;
        }
        if c == b'<' && after_include {
            i = find(b, i + 1, b">").map_or(n, |p| p + 1);
            push(&mut toks, TokenKind::String, start, i);
            after_include = false;
            continue;
        }
        if c == b'"' {
            i = scan_quoted(b, i + 1, b'"');
            push(&mut toks, TokenKind::String, start, i);
            continue;
        }
        if c == b'\'' {
            i = scan_quoted(b, i + 1, b'\'');
            push(&mut toks, TokenKind::Char, start, i);
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            i += 1;
            while i < n {
                let d = b[i];
                let prev = b[i - 1];
                if d.is_ascii_alphanumeric() || d == b'_' || d == b'.' {
                    i += 1;
                } else if d == b'\'' && b.get(i + 1).is_some_and(u8::is_ascii_alphanumeric) {
                    i += 1; // C++14 digit separator
                } else if (d == b'+' || d == b'-') && matches!(prev, b'e' | b'E' | b'p' | b'P') {
                    i += 1;
                } else {
                    break;
                }
            }
            push(&mut toks, TokenKind::Number, start, i);
            continue;
        }
        if is_ident_start(c) {
            while i < n && is_ident_continue(b[i]) {
                i += 1;
            }
            let word = &line[start..i];
            // Raw string literal: R"delim( ... )delim"  (with optional u8/u/U/L prefix)
            if matches!(word, "R" | "u8R" | "uR" | "UR" | "LR") && b.get(i) == Some(&b'"') {
                let open = i + 1;
                let delim_end = b[open..]
                    .iter()
                    .take(MAX_RAW_DELIM + 1)
                    .position(|&x| x == b'(')
                    .map(|p| open + p);
                if let Some(paren) = delim_end
                    && line[open..paren]
                        .bytes()
                        .all(|x| x.is_ascii_graphic() && x != b'\\' && x != b')')
                {
                    let delim = line[open..paren].to_string();
                    let close = raw_close(&delim);
                    return match find(b, paren + 1, close.as_bytes()) {
                        Some(p) => {
                            let end = p + close.len();
                            push(&mut toks, TokenKind::String, start, end);
                            let (rest, st) = tokenize_line(&line[end..], &LexState::Normal);
                            toks.extend(rest.into_iter().map(|t| Token {
                                kind: t.kind,
                                start: t.start + end,
                                end: t.end + end,
                            }));
                            (toks, st)
                        }
                        None => {
                            push(&mut toks, TokenKind::String, start, n);
                            (toks, LexState::RawString(delim))
                        }
                    };
                }
            }
            let kind = classify(word).unwrap_or_else(|| {
                let next = b[i..].iter().find(|x| !x.is_ascii_whitespace());
                if next == Some(&b'(') {
                    TokenKind::Function
                } else {
                    TokenKind::Identifier
                }
            });
            push(&mut toks, kind, start, i);
            continue;
        }
        if b"+-*/%=&|^!<>~?:".contains(&c) {
            while i < n && b"+-*/%=&|^!<>~?:".contains(&b[i]) {
                // don't swallow the start of a comment
                if b[i] == b'/' && matches!(b.get(i + 1), Some(b'/' | b'*')) && i > start {
                    break;
                }
                i += 1;
            }
            push(&mut toks, TokenKind::Operator, start, i);
            continue;
        }
        // Any other ASCII byte is punctuation. (Non-ASCII is handled as identifier.)
        i += 1;
        push(&mut toks, TokenKind::Punctuation, start, i);
    }
    (toks, LexState::Normal)
}

fn raw_close(delim: &str) -> String {
    format!("){delim}\"")
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if from > hay.len() || needle.is_empty() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// Scan to just past the closing quote, honouring backslash escapes.
fn scan_quoted(b: &[u8], mut i: usize, quote: u8) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            x if x == quote => return i + 1,
            _ => i += 1,
        }
    }
    // Escape at end of line may overshoot; also re-align to a char boundary.
    let mut end = i.min(b.len());
    while end < b.len() && (b[end] & 0xC0) == 0x80 {
        end += 1;
    }
    end
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident_continue(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn classify(word: &str) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match word {
        "alignas" | "alignof" | "asm" | "auto" | "break" | "case" | "catch" | "class"
        | "concept" | "const" | "consteval" | "constexpr" | "constinit" | "const_cast"
        | "continue" | "co_await" | "co_return" | "co_yield" | "decltype" | "default"
        | "delete" | "do" | "dynamic_cast" | "else" | "enum" | "explicit" | "export" | "extern"
        | "false" | "final" | "for" | "friend" | "goto" | "if" | "inline" | "mutable"
        | "namespace" | "new" | "noexcept" | "nullptr" | "operator" | "override" | "private"
        | "protected" | "public" | "register" | "reinterpret_cast" | "requires" | "return"
        | "sizeof" | "static" | "static_assert" | "static_cast" | "struct" | "switch"
        | "template" | "this" | "thread_local" | "throw" | "true" | "try" | "typedef"
        | "typeid" | "typename" | "union" | "using" | "virtual" | "volatile" | "while" | "NULL" => {
            Keyword
        }
        "void" | "bool" | "char" | "short" | "int" | "long" | "float" | "double" | "signed"
        | "unsigned" | "wchar_t" | "char8_t" | "char16_t" | "char32_t" | "size_t" | "ssize_t"
        | "TaskHandle_t" | "ptrdiff_t" | "int8_t" | "int16_t" | "int32_t" | "int64_t"
        | "uint8_t" | "uint16_t" | "uint32_t" | "uint64_t" | "intptr_t" | "uintptr_t" | "byte"
        | "word" | "boolean" | "String" => Type,
        "setup"
        | "loop"
        | "pinMode"
        | "digitalWrite"
        | "digitalRead"
        | "analogRead"
        | "analogWrite"
        | "analogReference"
        | "analogReadResolution"
        | "analogWriteResolution"
        | "delay"
        | "delayMicroseconds"
        | "millis"
        | "micros"
        | "tone"
        | "noTone"
        | "pulseIn"
        | "pulseInLong"
        | "shiftIn"
        | "shiftOut"
        | "attachInterrupt"
        | "detachInterrupt"
        | "digitalPinToInterrupt"
        | "interrupts"
        | "noInterrupts"
        | "map"
        | "constrain"
        | "min"
        | "max"
        | "abs"
        | "sq"
        | "random"
        | "randomSeed"
        | "bitRead"
        | "bitWrite"
        | "bitSet"
        | "bitClear"
        | "bit"
        | "lowByte"
        | "highByte"
        | "Serial"
        | "Serial1"
        | "Serial2"
        | "Serial3"
        | "SerialUSB"
        | "Wire"
        | "SPI"
        | "EEPROM"
        | "HIGH"
        | "LOW"
        | "INPUT"
        | "OUTPUT"
        | "INPUT_PULLUP"
        | "INPUT_PULLDOWN"
        | "LED_BUILTIN"
        | "PROGMEM"
        | "F"
        | "yield"
        | "A0"
        | "A1"
        | "A2"
        | "A3"
        | "A4"
        | "A5"
        | "A6"
        | "A7" => ArduinoBuiltin,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use TokenKind::*;

    fn kinds(line: &str) -> Vec<(TokenKind, &str)> {
        tokenize_line(line, &LexState::Normal)
            .0
            .into_iter()
            .filter(|t| t.kind != Whitespace)
            .map(|t| (t.kind, &line[t.start..t.end]))
            .collect()
    }

    #[test]
    fn arduino_line() {
        assert_eq!(
            kinds("  digitalWrite(LED_BUILTIN, HIGH); // on"),
            vec![
                (ArduinoBuiltin, "digitalWrite"),
                (Punctuation, "("),
                (ArduinoBuiltin, "LED_BUILTIN"),
                (Punctuation, ","),
                (ArduinoBuiltin, "HIGH"),
                (Punctuation, ")"),
                (Punctuation, ";"),
                (Comment, "// on"),
            ]
        );
    }

    #[test]
    fn preprocessor_include() {
        assert_eq!(
            kinds("#include <Wire.h>"),
            vec![(Preprocessor, "#include"), (String, "<Wire.h>")]
        );
        assert_eq!(kinds("  #  define X 1")[0], (Preprocessor, "#  define"));
    }

    #[test]
    fn numbers_strings_chars() {
        assert_eq!(
            kinds(r#"x = 1'000 + 0x1Fu + 1.5e-3f; s = "a\"b"; c = '\'';"#),
            vec![
                (Identifier, "x"),
                (Operator, "="),
                (Number, "1'000"),
                (Operator, "+"),
                (Number, "0x1Fu"),
                (Operator, "+"),
                (Number, "1.5e-3f"),
                (Punctuation, ";"),
                (Identifier, "s"),
                (Operator, "="),
                (String, r#""a\"b""#),
                (Punctuation, ";"),
                (Identifier, "c"),
                (Operator, "="),
                (Char, r"'\''"),
                (Punctuation, ";"),
            ]
        );
    }

    #[test]
    fn functions_and_types() {
        assert_eq!(
            kinds("static uint8_t readSensor (int pin)"),
            vec![
                (Keyword, "static"),
                (Type, "uint8_t"),
                (Function, "readSensor"),
                (Punctuation, "("),
                (Type, "int"),
                (Identifier, "pin"),
                (Punctuation, ")"),
            ]
        );
    }

    #[test]
    fn block_comment_spans_lines() {
        let (t1, s1) = tokenize_line("int a; /* start", &LexState::Normal);
        assert_eq!(s1, LexState::BlockComment);
        assert_eq!(t1.last().unwrap().kind, Comment);
        let (t2, s2) = tokenize_line("still */ int b;", &s1);
        assert_eq!(s2, LexState::Normal);
        assert_eq!(
            t2[0],
            Token {
                kind: Comment,
                start: 0,
                end: 8
            }
        );
    }

    #[test]
    fn raw_string_spans_lines() {
        let (_, s1) = tokenize_line(r#"auto j = R"js({"#, &LexState::Normal);
        assert_eq!(s1, LexState::RawString("js".into()));
        let (t2, s2) = tokenize_line(r#""a": 1 })js"; int x;"#, &s1);
        assert_eq!(s2, LexState::Normal);
        assert_eq!(t2[0].kind, String);
        assert_eq!(t2[0].end, 12);
        let (t3, _) = tokenize_line(r#"R"(x)" + 1"#, &LexState::Normal);
        assert_eq!(
            t3[0],
            Token {
                kind: String,
                start: 0,
                end: 6
            }
        );
        assert_eq!(t3.last().unwrap().kind, Number);
    }

    #[test]
    fn unicode_identifiers_and_strings() {
        let line = "Serial.println(\"héllo 🌡\"); int ñ = 1;";
        let (toks, _) = tokenize_line(line, &LexState::Normal);
        for t in &toks {
            assert!(line.is_char_boundary(t.start) && line.is_char_boundary(t.end));
        }
    }

    proptest::proptest! {
        #[test]
        fn tokens_cover_line_exactly(line in "\\PC{0,80}", st in 0u8..3) {
            let state = match st {
                0 => LexState::Normal,
                1 => LexState::BlockComment,
                _ => LexState::RawString("d".into()),
            };
            let (toks, _) = tokenize_line(&line, &state);
            let mut pos = 0;
            for t in &toks {
                proptest::prop_assert_eq!(t.start, pos);
                proptest::prop_assert!(t.end > t.start);
                proptest::prop_assert!(line.is_char_boundary(t.end));
                pos = t.end;
            }
            proptest::prop_assert_eq!(pos, line.len());
        }
    }
}
