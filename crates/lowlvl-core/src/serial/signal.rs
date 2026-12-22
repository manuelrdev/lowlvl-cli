// SPDX-License-Identifier: Apache-2.0
//! Sketch monitor configuration and bounded, incremental noise detection.

/// Match literal calls without allocating a copy of the editor rope.
pub fn sketch_baud(source: impl Iterator<Item = char>) -> Option<u32> {
    let mut it = source.peekable();
    let mut state = 0;
    let mut rate = 0;
    while let Some(c) = it.next() {
        match c {
            c if c.is_whitespace() => continue,
            '/' if it.peek() == Some(&'/') => {
                it.by_ref().take_while(|c| *c != '\n').for_each(drop);
                continue;
            }
            '/' if it.peek() == Some(&'*') => {
                it.next();
                let mut star = false;
                for ch in it.by_ref() {
                    if star && ch == '/' {
                        break;
                    }
                    star = ch == '*';
                }
                continue;
            }
            '"' | '\'' => {
                while let Some(ch) = it.next() {
                    if ch == '\\' {
                        it.next();
                    } else if ch == c {
                        break;
                    }
                }
                state = 0;
            }
            '.' if state == 1 => state = 2,
            '(' if state == 3 => state = 4,
            ')' | ',' if state == 5 && (300..=5_000_000).contains(&rate) => return Some(rate),
            '0'..='9' if state == 4 => {
                rate = c as u32 - '0' as u32;
                while let Some(d) = it.next_if(char::is_ascii_digit) {
                    rate = rate
                        .saturating_mul(10)
                        .saturating_add(d as u32 - '0' as u32);
                }
                while it
                    .next_if(|ch| matches!(ch, 'u' | 'U' | 'L' | 'l'))
                    .is_some()
                {}
                state = 5;
            }
            ch if ch.is_ascii_alphanumeric() || ch == '_' => {
                let mut token = [0u8; 6];
                token[0] = ch as u8;
                let mut len = 1;
                while let Some(d) = it.next_if(|v| v.is_ascii_alphanumeric() || *v == '_') {
                    if len < 6 {
                        token[len] = d as u8;
                    }
                    len += 1;
                }
                state = if len == 6 && &token == b"Serial" {
                    1
                } else if state == 2 && len == 5 && &token[..5] == b"begin" {
                    3
                } else {
                    0
                };
            }
            _ => state = 0,
        }
    }
    None
}

#[derive(Default)]
pub struct NoiseWindow {
    recent: std::collections::VecDeque<bool>,
    bad: usize,
    tail: Vec<u8>,
}
impl NoiseWindow {
    fn observe(&mut self, bad: bool) {
        if self.recent.len() == 256 && self.recent.pop_front() == Some(true) {
            self.bad -= 1;
        }
        self.bad += usize::from(bad);
        self.recent.push_back(bad);
    }
    pub fn feed(&mut self, mut bytes: &[u8]) -> bool {
        while !bytes.is_empty() {
            if self.tail.is_empty() && bytes[0].is_ascii() {
                let b = bytes[0];
                bytes = &bytes[1..];
                self.observe(b.is_ascii_control() && !matches!(b, b'\r' | b'\t' | b'\n'));
                continue;
            }
            self.tail.push(bytes[0]);
            bytes = &bytes[1..];
            while !self.tail.is_empty() {
                match std::str::from_utf8(&self.tail) {
                    Ok(s) => {
                        let c = s.chars().next().unwrap();
                        self.observe(c == '\u{fffd}' || c.is_control());
                        self.tail.clear();
                    }
                    Err(e) => {
                        if let Some(n) = e.error_len() {
                            self.observe(true);
                            self.tail.drain(..n);
                        } else {
                            break;
                        }
                    }
                }
            }
        }
        self.recent.len() >= 32 && self.bad * 100 > 35 * self.recent.len()
    }
}

#[test]
fn detect_literal_rates() {
    for baud in [9600, 57600, 115200, 230400, 921600] {
        let s = format!(
            "// Serial.begin(300);\n/*Serial.begin(400);*/ \"Serial.begin(500)\"; Serial1.begin(600); Serial . begin ( {baud}UL, SERIAL_8N1 );"
        );
        assert_eq!(sketch_baud(s.chars()), Some(baud));
    }
    assert_eq!(sketch_baud("Serial.begin(BAUD);".chars()), None);
}
#[test]
fn bounded_framing() {
    let mut w = NoiseWindow::default();
    for chunk in "温度".repeat(80).as_bytes().chunks(2) {
        assert!(!w.feed(chunk));
    }
    assert!(w.feed(&[255; 512]));
    assert!(!w.feed(&[b'x'; 256]));
    assert!(w.feed("�".repeat(200).as_bytes()));
    assert!(w.feed(&[0; 512]));
    let mut lines = super::LineAssembler::default();
    assert_eq!(lines.feed(&[b'a'; 512 * 8 + 3]).len(), 8);
    assert_eq!(lines.partial(), "aaa");
    lines.clear();
    let msg = format!("{}℃\r\n", "a".repeat(511));
    assert_eq!(lines.feed(msg.as_bytes()).concat(), msg.trim());
}
