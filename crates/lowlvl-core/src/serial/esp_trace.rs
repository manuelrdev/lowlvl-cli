// SPDX-License-Identifier: Apache-2.0
//! Detects ESP32 / ESP32-S/C (RISC-V) / ESP8266 crash output in serial lines
//! and extracts the code addresses worth resolving with `addr2line`.
//! Clean-room: written from the documented panic formats, not from any
//! existing decoder.

/// Upper bound on addresses resolved per trace.
pub const MAX_ADDRESSES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    pub kind: TraceKind,
    pub addresses: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    /// ESP32 `Backtrace: 0xPC:0xSP …`
    Backtrace,
    /// Register dump lines (`PC :`, `MEPC :`, `RA :`, ESP8266 `epc1=`).
    Registers,
    /// ESP8266 `>>>stack>>>` … `<<<stack<<<` block.
    Stack,
}

/// Code lives in 0x4000_0000..0x5000_0000 on every ESP chip
/// (IROM/IRAM/flash-mapped on Xtensa and RISC-V parts, ESP8266 too).
fn is_code(a: u64) -> bool {
    (0x4000_0000..0x5000_0000).contains(&a)
}

fn parse_hex(s: &str) -> Option<u64> {
    let s = s.trim().trim_end_matches(',');
    let digits = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    if digits.is_empty() || digits.len() > 16 {
        return None;
    }
    u64::from_str_radix(digits, 16).ok()
}

#[derive(Debug, Default)]
pub struct EspTraceDetector {
    in_stack: bool,
    stack: Vec<u64>,
}

impl EspTraceDetector {
    /// Feed one complete line; returns a trace when one is complete.
    pub fn feed_line(&mut self, line: &str) -> Option<Trace> {
        let t = line.trim();
        if self.in_stack {
            if t.contains("<<<stack<<<") {
                self.in_stack = false;
                let addrs = std::mem::take(&mut self.stack);
                return (!addrs.is_empty()).then_some(Trace {
                    kind: TraceKind::Stack,
                    addresses: addrs,
                });
            }
            // `3ffffe40:  40201234 3fffdad0 00000000 40100abc`
            if let Some((_, words)) = t.split_once(':') {
                for w in words.split_whitespace() {
                    if let Some(a) = parse_hex(w)
                        && is_code(a)
                        && self.stack.len() < MAX_ADDRESSES
                    {
                        self.stack.push(a);
                    }
                }
            }
            return None;
        }
        if t.contains(">>>stack>>>") {
            self.in_stack = true;
            self.stack.clear();
            return None;
        }
        if let Some(rest) = t.split_once("Backtrace:").map(|(_, r)| r) {
            let addrs: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|tok| parse_hex(tok.split(':').next().unwrap_or("")))
                .filter(|a| is_code(*a))
                .take(MAX_ADDRESSES)
                .collect();
            return (!addrs.is_empty()).then_some(Trace {
                kind: TraceKind::Backtrace,
                addresses: addrs,
            });
        }
        // Register dumps: `PC      : 0x400d1234  PS      : 0x00060a30 …`,
        // RISC-V `MEPC    : 0x42000abc  RA      : 0x42000b10 …`,
        // ESP8266 `epc1=0x40201234 epc2=0x00000000 …`.
        let mut addrs = Vec::new();
        let tokens: Vec<&str> = t.split_whitespace().collect();
        for (i, tok) in tokens.iter().enumerate() {
            let name = tok.trim_end_matches(':');
            if matches!(name, "PC" | "MEPC" | "RA") && tokens.get(i + 1) == Some(&":") {
                if let Some(a) = tokens
                    .get(i + 2)
                    .and_then(|v| parse_hex(v))
                    .filter(|a| is_code(*a))
                {
                    addrs.push(a);
                }
            } else if matches!(name, "PC" | "MEPC" | "RA") && tok.ends_with(':') {
                if let Some(a) = tokens
                    .get(i + 1)
                    .and_then(|v| parse_hex(v))
                    .filter(|a| is_code(*a))
                {
                    addrs.push(a);
                }
            } else if let Some(v) = tok.strip_prefix("epc1=")
                && let Some(a) = parse_hex(v).filter(|a| is_code(*a))
            {
                addrs.push(a);
            }
        }
        (!addrs.is_empty()).then_some(Trace {
            kind: TraceKind::Registers,
            addresses: addrs,
        })
    }
}

/// One resolved frame from `addr2line -pfiaC` output, e.g.
/// `0x400d1234: loop() at /tmp/x/sketch.ino:12`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub address: String,
    pub function: String,
    pub location: String,
}

/// Parse `addr2line -pfiaC` output. Inlined frames (`(inlined by) …`) are kept.
pub fn parse_addr2line(out: &str) -> Vec<Frame> {
    out.lines()
        .filter_map(|l| {
            let l = l.trim();
            if let Some(rest) = l.strip_prefix("(inlined by) ") {
                let (f, loc) = rest.rsplit_once(" at ").unwrap_or((rest, "??"));
                return Some(Frame {
                    address: "  inlined".into(),
                    function: f.into(),
                    location: loc.into(),
                });
            }
            let (addr, rest) = l.split_once(": ")?;
            // resolved: `func() at file:line`; unresolved: `?? ??:0`
            let (f, loc) = rest
                .rsplit_once(" at ")
                .or_else(|| rest.rsplit_once(' '))
                .unwrap_or((rest, "??"));
            Some(Frame {
                address: addr.into(),
                function: f.into(),
                location: loc.into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esp32_backtrace() {
        let mut d = EspTraceDetector::default();
        assert!(
            d.feed_line("Guru Meditation Error: Core  1 panic'ed (LoadProhibited).")
                .is_none()
        );
        let t = d
            .feed_line("Backtrace: 0x400d1a2b:0x3ffb1f50 0x400d2c3d:0x3ffb1f70 0x40088e1d:0x3ffb1f90 |<-CORRUPTED")
            .unwrap();
        assert_eq!(t.kind, TraceKind::Backtrace);
        assert_eq!(t.addresses, vec![0x400d1a2b, 0x400d2c3d, 0x40088e1d]);
    }

    #[test]
    fn register_dumps() {
        let mut d = EspTraceDetector::default();
        let t = d
            .feed_line("PC      : 0x400d1a2b  PS      : 0x00060a30  A0      : 0x800d2c40")
            .unwrap();
        assert_eq!(t.addresses, vec![0x400d1a2b]);
        let t = d
            .feed_line("MEPC    : 0x42000abc  RA      : 0x42000b10  SP      : 0x3fc8f0e0")
            .unwrap();
        assert_eq!(t.addresses, vec![0x42000abc, 0x42000b10]);
        let t = d
            .feed_line("epc1=0x40201234 epc2=0x00000000 epc3=0x00000000 excvaddr=0x00000000")
            .unwrap();
        assert_eq!(t.addresses, vec![0x40201234]);
        assert!(d.feed_line("temperature: 0x00000012").is_none());
    }

    #[test]
    fn esp8266_stack_block() {
        let mut d = EspTraceDetector::default();
        assert!(d.feed_line(">>>stack>>>").is_none());
        assert!(d.feed_line("ctx: cont").is_none());
        assert!(
            d.feed_line("3ffffe40:  40201234 3fffdad0 00000000 40100abc")
                .is_none()
        );
        let t = d.feed_line("<<<stack<<<").unwrap();
        assert_eq!(t.kind, TraceKind::Stack);
        assert_eq!(t.addresses, vec![0x40201234, 0x40100abc]);
    }

    #[test]
    fn addr2line_output() {
        let out = "0x400d1a2b: loop() at /tmp/b/sketch/Blink.ino:12\n (inlined by) helper(int) at /tmp/b/sketch/Blink.ino:30\n0x40088e1d: ?? ??:0\n";
        let f = parse_addr2line(out);
        assert_eq!(f.len(), 3);
        assert_eq!(f[0].function, "loop()");
        assert_eq!(f[0].location, "/tmp/b/sketch/Blink.ino:12");
        assert_eq!(f[1].address, "  inlined");
        assert_eq!(f[2].function, "??");
    }

    proptest::proptest! {
        #[test]
        fn never_panics(lines in proptest::collection::vec(".{0,120}", 0..40)) {
            let mut d = EspTraceDetector::default();
            for l in &lines {
                if let Some(t) = d.feed_line(l) {
                    proptest::prop_assert!(t.addresses.len() <= MAX_ADDRESSES);
                }
            }
        }
    }
}
