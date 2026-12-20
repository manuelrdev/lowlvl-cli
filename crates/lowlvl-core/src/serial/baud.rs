// SPDX-License-Identifier: Apache-2.0
//! Baud-rate helpers: read `Serial.begin(<baud>)` from a sketch and notice
//! when incoming bytes look like a baud mismatch (framing garbage).

/// Baud rates offered by `plotter.baud_rate` and the `Plotter baud rate` card.
pub const PLOTTER_BAUDS: [u32; 8] = [
    9600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600,
];

/// Fallback when nothing better is known (Arduino IDE default for new sketches).
pub const FALLBACK_BAUD: u32 = 115_200;

/// Share of noise above which a stream counts as garbled.
pub const GARBLE_RATIO: f64 = 0.35;
/// Bytes needed before the ratio is trusted.
const GARBLE_MIN_BYTES: u32 = 64;
/// The window halves once it holds this many bytes, so old data fades out.
const GARBLE_WINDOW: u32 = 2048;

/// Remove `//` and `/* */` comments and string/char literal contents, keeping
/// line structure, so a commented-out `Serial.begin(9600)` is ignored.
fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_block = false;
    while let Some(c) = chars.next() {
        if in_block {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block = false;
                out.push(' ');
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        match c {
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                in_block = true;
            }
            // a `'` after a digit is a C++14 digit separator (`921'600`)
            '\'' if out.chars().next_back().is_some_and(|p| p.is_ascii_digit()) => out.push(c),
            '"' | '\'' => {
                // skip the literal so `"Serial.begin(1)"` in a string does not count
                let quote = c;
                out.push(' ');
                while let Some(c) = chars.next() {
                    if c == '\\' {
                        chars.next();
                    } else if c == quote || c == '\n' {
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The baud rate the sketch opens `Serial` (the USB/UART console) at: the
/// first `Serial.begin(<integer>)` outside comments, within 300..=5 000 000.
/// `Serial1.begin`, `SerialUSB.begin` and calls with a non-literal argument
/// are ignored.
pub fn sketch_baud(src: &str) -> Option<u32> {
    let code = strip_comments(src);
    let mut rest = code.as_str();
    while let Some(i) = rest.find("Serial") {
        let before = rest[..i].chars().next_back();
        let after = &rest[i + "Serial".len()..];
        rest = after;
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let Some(args) = after
            .trim_start()
            .strip_prefix('.')
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix("begin"))
            .map(str::trim_start)
            .and_then(|s| s.strip_prefix('('))
        else {
            continue;
        };
        let arg = args.split([')', ',']).next().unwrap_or("").trim();
        let digits: String = arg
            .trim_end_matches(['u', 'U', 'l', 'L'])
            .chars()
            .filter(|c| *c != '\'' && *c != '_')
            .collect();
        if let Ok(b) = digits.parse::<u32>()
            && (300..=5_000_000).contains(&b)
        {
            return Some(b);
        }
    }
    None
}

/// Rolling estimate of how much of a byte stream is noise: invalid UTF-8
/// (what shows up as `U+FFFD`) and control bytes other than `\t \r \n`.
#[derive(Debug, Default, Clone)]
pub struct GarbleMeter {
    noise: u32,
    total: u32,
    /// UTF-8 continuation bytes still expected for the current character.
    pending: u8,
}

impl GarbleMeter {
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            let bad = if self.pending > 0 {
                if b & 0xC0 == 0x80 {
                    self.pending -= 1;
                    false
                } else {
                    // the sequence broke: its lead byte decodes as U+FFFD too
                    self.pending = 0;
                    self.noise += 1;
                    self.classify_start(b)
                }
            } else {
                self.classify_start(b)
            };
            self.total += 1;
            if bad {
                self.noise += 1;
            }
            self.noise = self.noise.min(self.total);
            if self.total >= GARBLE_WINDOW {
                self.total /= 2;
                self.noise /= 2;
            }
        }
    }

    fn classify_start(&mut self, b: u8) -> bool {
        match b {
            b'\t' | b'\r' | b'\n' | 0x20..=0x7E => false,
            0xC2..=0xDF => {
                self.pending = 1;
                false
            }
            0xE0..=0xEF => {
                self.pending = 2;
                false
            }
            0xF0..=0xF4 => {
                self.pending = 3;
                false
            }
            // other C0 controls, DEL, stray continuation bytes, invalid leads
            _ => true,
        }
    }

    /// Noise share in the window (0.0 until enough bytes arrived).
    pub fn ratio(&self) -> f64 {
        if self.total < GARBLE_MIN_BYTES {
            0.0
        } else {
            f64::from(self.noise) / f64::from(self.total)
        }
    }

    pub fn garbled(&self) -> bool {
        self.ratio() > GARBLE_RATIO
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The baud rate to offer when `current` looks wrong: the sketch's
/// `Serial.begin` rate when it differs, else 115200, else 9600.
pub fn suggest_baud(current: u32, sketch: Option<u32>) -> u32 {
    match sketch {
        Some(b) if b != current => b,
        _ if current != FALLBACK_BAUD => FALLBACK_BAUD,
        _ => 9600,
    }
}

/// Next value of `PLOTTER_BAUDS` after (or before) `current`.
pub fn cycle_plotter_baud(current: u32, reverse: bool) -> u32 {
    let n = PLOTTER_BAUDS.len();
    let i = PLOTTER_BAUDS.iter().position(|b| *b == current);
    let next = match (i, reverse) {
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
        // an unlisted rate: jump to the nearest listed one above (or the top)
        (None, false) => PLOTTER_BAUDS.iter().position(|b| *b > current).unwrap_or(0),
        (None, true) => PLOTTER_BAUDS
            .iter()
            .rposition(|b| *b < current)
            .unwrap_or(n - 1),
    };
    PLOTTER_BAUDS[next]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_serial_begin() {
        let sketch = "void setup() {\n  Serial.begin(115200);\n}\n";
        assert_eq!(sketch_baud(sketch), Some(115_200));
        assert_eq!(sketch_baud("Serial . begin ( 9600UL ) ;"), Some(9600));
        assert_eq!(sketch_baud("Serial.begin(921'600);"), Some(921_600));
        assert_eq!(
            sketch_baud("Serial.begin(115200, SERIAL_8N1);"),
            Some(115_200)
        );
    }

    #[test]
    fn ignores_comments_strings_and_other_ports() {
        let sketch = "// Serial.begin(921600);\n/* Serial.begin(57600);\n */\nconst char* s = \"Serial.begin(300)\";\nSerial1.begin(9600);\nmySerial.begin(4800);\nSerialUSB.begin(2000000);\n  Serial.begin(115200); // was 9600\n";
        assert_eq!(sketch_baud(sketch), Some(115_200));
        assert_eq!(sketch_baud("// Serial.begin(9600);"), None);
        assert_eq!(sketch_baud("Serial.begin(BAUD);"), None);
        assert_eq!(sketch_baud("Serial.begin(7);"), None);
        assert_eq!(sketch_baud(""), None);
    }

    #[test]
    fn garble_meter_flags_framing_noise() {
        let mut m = GarbleMeter::default();
        m.feed(b"sin:0.482 cos:0.876\r\n");
        assert_eq!(m.ratio(), 0.0, "too few bytes to judge");
        for _ in 0..20 {
            m.feed("sin:0.482 cos:0.876 µs ✓\r\n".as_bytes());
        }
        assert!(!m.garbled(), "clean UTF-8 text is fine: {}", m.ratio());

        let mut g = GarbleMeter::default();
        // what a 115200 stream looks like when read at 921600
        let noise: Vec<u8> = (0..600u32)
            .map(|i| [0x80, 0xfe, 0x00, 0x1b, b'x', 0xf8, 0x06][i as usize % 7])
            .collect();
        g.feed(&noise);
        assert!(g.garbled(), "ratio {}", g.ratio());
        // recovers once the data is clean again
        for _ in 0..200 {
            g.feed(b"temp:21.5,hum:40.2\n");
        }
        assert!(!g.garbled(), "ratio {}", g.ratio());
        g.clear();
        assert_eq!(g.ratio(), 0.0);
    }

    #[test]
    fn suggestions_and_cycling() {
        assert_eq!(suggest_baud(921_600, Some(115_200)), 115_200);
        assert_eq!(suggest_baud(921_600, None), 115_200);
        assert_eq!(suggest_baud(115_200, Some(115_200)), 9600);
        assert_eq!(cycle_plotter_baud(115_200, false), 230_400);
        assert_eq!(cycle_plotter_baud(921_600, false), 9600);
        assert_eq!(cycle_plotter_baud(9600, true), 921_600);
        assert_eq!(cycle_plotter_baud(74_880, false), 115_200);
        assert_eq!(cycle_plotter_baud(74_880, true), 57_600);
    }
}
