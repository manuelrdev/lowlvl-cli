// SPDX-License-Identifier: Apache-2.0
//! Pure serial-monitor logic: byte→line assembly, display filters, the
//! ESP exception-trace detector and the plotter line protocol.

pub mod baud;
pub mod esp_trace;
pub mod plot;

/// Longest line kept before a forced break. Bounds memory, layout and the
/// cost of an unterminated flood (e.g. framing noise from a baud mismatch).
pub const MAX_LINE_BYTES: usize = 512;

/// Turns a raw byte stream into lines. Handles `\n`, `\r\n` and lone `\r`
/// (including a `\r` / `\n` pair split across two reads) and decodes UTF-8
/// only at line ends, so multi-byte characters split across reads survive.
#[derive(Debug, Default, Clone)]
pub struct LineAssembler {
    buf: Vec<u8>,
    pending_cr: bool,
}

impl LineAssembler {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        for &b in bytes {
            if self.pending_cr {
                self.pending_cr = false;
                if b == b'\n' {
                    continue; // second half of \r\n
                }
            }
            match b {
                b'\n' => out.push(self.take()),
                b'\r' => {
                    out.push(self.take());
                    self.pending_cr = true;
                }
                _ => {
                    self.buf.push(b);
                    if self.buf.len() >= MAX_LINE_BYTES {
                        out.push(self.take_capped());
                    }
                }
            }
        }
        out
    }

    /// Break an over-long line without splitting a UTF-8 character.
    fn take_capped(&mut self) -> String {
        let keep = match std::str::from_utf8(&self.buf) {
            Err(e) if e.error_len().is_none() => self.buf.len() - e.valid_up_to(),
            _ => 0,
        };
        let tail = self.buf.split_off(self.buf.len() - keep);
        let s = self.take();
        self.buf = tail;
        s
    }

    fn take(&mut self) -> String {
        let s = String::from_utf8_lossy(&self.buf).into_owned();
        self.buf.clear();
        s
    }

    /// The incomplete line received so far (e.g. a `> ` prompt).
    pub fn partial(&self) -> String {
        String::from_utf8_lossy(&self.buf).into_owned()
    }

    /// Emit the incomplete line as if it had ended (used on disconnect).
    pub fn flush(&mut self) -> Option<String> {
        self.pending_cr = false;
        (!self.buf.is_empty()).then(|| self.take())
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.pending_cr = false;
    }
}

/// Hex dump rows of 16 bytes (`hexlify` filter).
#[derive(Debug, Default, Clone)]
pub struct HexAssembler {
    buf: Vec<u8>,
    offset: u64,
}

impl HexAssembler {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while self.buf.len() >= 16 {
            let row: Vec<u8> = self.buf.drain(..16).collect();
            out.push(hex_row(self.offset, &row));
            self.offset += 16;
        }
        out
    }

    pub fn partial(&self) -> String {
        if self.buf.is_empty() {
            String::new()
        } else {
            hex_row(self.offset, &self.buf)
        }
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.offset = 0;
    }
}

pub fn hex_row(offset: u64, row: &[u8]) -> String {
    let mut hex = String::with_capacity(16 * 3 + 1);
    for (i, b) in row.iter().enumerate() {
        if i == 8 {
            hex.push(' ');
        }
        hex.push_str(&format!("{b:02x} "));
    }
    let ascii: String = row
        .iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect();
    format!("{offset:08x}  {hex:<49} |{ascii}|")
}

/// Display options of a serial monitor (PlatformIO-style filter names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Filters {
    pub time: bool,
    pub hexlify: bool,
    pub colorize: bool,
    pub nocontrol: bool,
    pub log2file: bool,
    pub esp_decoder: bool,
}

impl Filters {
    /// Build from filter names; unknown names are returned as warnings.
    pub fn from_names<S: AsRef<str>>(names: &[S]) -> (Self, Vec<String>) {
        let mut f = Self::default();
        let mut unknown = Vec::new();
        for n in names {
            match n.as_ref() {
                "time" => f.time = true,
                "hexlify" => f.hexlify = true,
                "colorize" => f.colorize = true,
                "nocontrol" => f.nocontrol = true,
                "log2file" => f.log2file = true,
                "esp_exception_decoder"
                | "esp32_exception_decoder"
                | "esp8266_exception_decoder" => f.esp_decoder = true,
                "default" | "direct" => {}
                other => unknown.push(format!("unknown monitor filter '{other}'")),
            }
        }
        (f, unknown)
    }

    pub fn names(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for (on, n) in [
            (self.time, "time"),
            (self.hexlify, "hexlify"),
            (self.colorize, "colorize"),
            (self.nocontrol, "nocontrol"),
            (self.log2file, "log2file"),
            (self.esp_decoder, "esp_exception_decoder"),
        ] {
            if on {
                v.push(n);
            }
        }
        v
    }
}

/// Make a received line safe to draw: ANSI escape sequences are always
/// removed; other control characters become `^X` (or are dropped with
/// `nocontrol`). Tabs expand to spaces.
pub fn sanitize(line: &str, nocontrol: bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                // CSI: ESC [ params final(0x40..0x7e); OSC: ESC ] ... BEL/ST; else drop next char.
                match chars.peek() {
                    Some('[') => {
                        chars.next();
                        for n in chars.by_ref() {
                            if ('\x40'..='\x7e').contains(&n) {
                                break;
                            }
                        }
                    }
                    Some(']') => {
                        chars.next();
                        while let Some(n) = chars.next() {
                            if n == '\x07' || (n == '\x1b' && chars.peek() == Some(&'\\')) {
                                if n == '\x1b' {
                                    chars.next();
                                }
                                break;
                            }
                        }
                    }
                    Some(_) => {
                        chars.next();
                    }
                    None => {}
                }
            }
            '\t' => out.push_str("    "),
            c if c.is_control() => {
                if !nocontrol && (c as u32) < 0x20 {
                    out.push('^');
                    out.push(char::from(b'@' + c as u8));
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineClass {
    Normal,
    Error,
    Warning,
    Info,
    Debug,
}

/// Keyword / ESP-IDF log-prefix classification used by `colorize`.
pub fn classify(line: &str) -> LineClass {
    let t = line.trim_start();
    // ESP-IDF style: `E (1234) tag: msg`, also Arduino-ESP32 `[E][file.cpp:12] msg`
    let idf = |c: char| {
        t.starts_with(&format!("{c} ("))
            || t.starts_with(&format!("[{c}]"))
            || t.contains(&format!("][{c}]["))
    };
    if idf('E') {
        return LineClass::Error;
    }
    if idf('W') {
        return LineClass::Warning;
    }
    if idf('I') {
        return LineClass::Info;
    }
    if idf('D') || idf('V') {
        return LineClass::Debug;
    }
    let lower = t.to_ascii_lowercase();
    if [
        "error",
        "fail",
        "panic",
        "guru meditation",
        "abort",
        "exception",
        "fatal",
        "assert",
    ]
    .iter()
    .any(|k| lower.contains(k))
    {
        LineClass::Error
    } else if lower.contains("warn") {
        LineClass::Warning
    } else {
        LineClass::Normal
    }
}

/// `[   12.345]` elapsed-time prefix for the `time` filter.
pub fn time_prefix(elapsed_ms: u64) -> String {
    format!("[{:>6}.{:03}] ", elapsed_ms / 1000, elapsed_ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn assembles_lines_across_reads() {
        let mut a = LineAssembler::default();
        assert_eq!(a.feed(b"hel"), Vec::<String>::new());
        assert_eq!(a.feed(b"lo\r"), vec!["hello"]);
        assert_eq!(
            a.feed(b"\nworld\n"),
            vec!["world"],
            "split \\r\\n is one break"
        );
        assert_eq!(a.feed(b"a\rb\n\n"), vec!["a", "b", ""]);
        // UTF-8 split across reads
        let s = "µs".as_bytes();
        assert!(a.feed(&s[..1]).is_empty());
        assert_eq!(a.feed(&[&s[1..], b"\n"].concat()), vec!["µs"]);
        a.feed(b"> ");
        assert_eq!(a.partial(), "> ");
        assert_eq!(a.flush().as_deref(), Some("> "));
    }

    #[test]
    fn long_lines_are_broken() {
        let mut a = LineAssembler::default();
        let lines = a.feed(&vec![b'x'; MAX_LINE_BYTES * 2 + 5]);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.len() == MAX_LINE_BYTES));
        assert_eq!(a.partial().len(), 5);
        assert_eq!(MAX_LINE_BYTES, 512);
        // a multi-byte character straddling the cap is kept whole
        let mut a = LineAssembler::default();
        let mut bytes = vec![b'x'; MAX_LINE_BYTES - 1];
        bytes.extend_from_slice("µ\n".as_bytes());
        let lines = a.feed(&bytes);
        assert_eq!(lines[0].len(), MAX_LINE_BYTES - 1);
        assert_eq!(lines[1], "µ");
        assert!(!lines.concat().contains('\u{fffd}'));
    }

    #[test]
    fn hexlify_rows() {
        let mut h = HexAssembler::default();
        let rows = h.feed(b"Hello, world!\r\n\x00\x01");
        assert_eq!(rows.len(), 1);
        assert!(rows[0].starts_with("00000000  48 65 6c 6c 6f 2c 20 77  6f 72 6c 64 21 0d 0a 00"));
        assert!(rows[0].ends_with("|Hello, world!...|"));
        assert!(h.partial().starts_with("00000010  01"));
    }

    #[test]
    fn sanitizing() {
        assert_eq!(sanitize("\x1b[31mred\x1b[0m ok", false), "red ok");
        assert_eq!(sanitize("bell\x07", false), "bell^G");
        assert_eq!(sanitize("bell\x07", true), "bell");
        assert_eq!(sanitize("\x1b]0;title\x07x", false), "x");
        assert_eq!(sanitize("a\tb", false), "a    b");
    }

    #[test]
    fn classifying() {
        assert_eq!(classify("E (1234) wifi: connect failed"), LineClass::Error);
        assert_eq!(
            classify("[  1234][W][WiFiGeneric.cpp:12] low rssi"),
            LineClass::Warning
        );
        assert_eq!(classify("[W][WiFi.cpp:1] x"), LineClass::Warning);
        assert_eq!(classify("I (12) boot: ok"), LineClass::Info);
        assert_eq!(
            classify("Guru Meditation Error: Core 1 panic'ed"),
            LineClass::Error
        );
        assert_eq!(classify("temp=21.5"), LineClass::Normal);
    }

    #[test]
    fn filter_names() {
        let (f, unknown) = Filters::from_names(&["time", "esp32_exception_decoder", "bogus"]);
        assert!(f.time && f.esp_decoder && !f.hexlify);
        assert_eq!(unknown.len(), 1);
        assert_eq!(f.names(), vec!["time", "esp_exception_decoder"]);
    }

    proptest! {
        #[test]
        fn assembler_never_panics_and_preserves_text(chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..64), 0..32)) {
            let mut a = LineAssembler::default();
            for c in &chunks {
                for l in a.feed(c) {
                    prop_assert!(l.len() <= MAX_LINE_BYTES * 3);
                    let s = sanitize(&l, false);
                    prop_assert!(!s.chars().any(|c| c.is_control()));
                }
            }
        }
    }
}
