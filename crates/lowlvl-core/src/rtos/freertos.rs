// SPDX-License-Identifier: Apache-2.0
//! `FreeRTOSConfig.h` editor: reads `#define configX value` lines, edits
//! the known settings and writes the file back with every other line,
//! comment and blank kept exactly as it was.

/// A setting the Kernel Configurator edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub default: &'static str,
    pub help: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Bool,
    /// Whole number within `min..=max`.
    Int {
        min: u64,
        max: u64,
    },
    /// One of a fixed list.
    Choice(&'static [&'static str]),
}

pub const FIELDS: &[Field] = &[
    Field {
        key: "configUSE_PREEMPTION",
        label: "Preemptive scheduling",
        kind: FieldKind::Bool,
        default: "1",
        help: "1: a higher-priority task that becomes ready runs at once. 0: tasks yield cooperatively.",
    },
    Field {
        key: "configTICK_RATE_HZ",
        label: "Tick rate (Hz)",
        kind: FieldKind::Int {
            min: 10,
            max: 10_000,
        },
        default: "1000",
        help: "Scheduler ticks per second; vTaskDelay(pdMS_TO_TICKS(ms)) uses it. 1000 = 1 ms resolution.",
    },
    Field {
        key: "configMAX_PRIORITIES",
        label: "Max priorities",
        kind: FieldKind::Int { min: 2, max: 32 },
        default: "5",
        help: "Priorities 0 (idle) to N-1. Every level costs RAM; 5-8 is plenty.",
    },
    Field {
        key: "configMINIMAL_STACK_SIZE",
        label: "Minimal stack (words)",
        kind: FieldKind::Int {
            min: 32,
            max: 65_536,
        },
        default: "128",
        help: "Idle task stack in words (4 bytes on 32-bit MCUs, 1 byte on AVR).",
    },
    Field {
        key: "configTOTAL_HEAP_SIZE",
        label: "Total heap (bytes)",
        kind: FieldKind::Int {
            min: 256,
            max: 1 << 30,
        },
        default: "16384",
        help: "RAM reserved for heap_1, heap_2, heap_4 and heap_5. heap_3 uses malloc() instead.",
    },
    Field {
        key: "configCHECK_FOR_STACK_OVERFLOW",
        label: "Stack overflow check",
        kind: FieldKind::Choice(&["0", "1", "2"]),
        default: "2",
        help: "0 off, 1 checks the stack pointer on a switch, 2 also checks a fill pattern. Needs vApplicationStackOverflowHook().",
    },
    Field {
        key: "configUSE_MUTEXES",
        label: "Mutexes",
        kind: FieldKind::Bool,
        default: "1",
        help: "xSemaphoreCreateMutex(): mutexes with priority inheritance against priority inversion.",
    },
    Field {
        key: "configUSE_RECURSIVE_MUTEXES",
        label: "Recursive mutexes",
        kind: FieldKind::Bool,
        default: "0",
        help: "A task can take the same mutex several times.",
    },
    Field {
        key: "configUSE_TIMERS",
        label: "Software timers",
        kind: FieldKind::Bool,
        default: "1",
        help: "xTimerCreate(): callbacks run in the timer service (daemon) task.",
    },
    Field {
        key: "configUSE_TRACE_FACILITY",
        label: "Trace facility",
        kind: FieldKind::Bool,
        default: "1",
        help: "Needed by vTaskList() / uxTaskGetSystemState() for the Task Inspector.",
    },
    Field {
        key: "configGENERATE_RUN_TIME_STATS",
        label: "Run-time stats (CPU %)",
        kind: FieldKind::Bool,
        default: "0",
        help: "CPU % per task in the Task Inspector; needs a timer (portCONFIGURE_TIMER_FOR_RUN_TIME_STATS).",
    },
];

/// Heap implementations (`portable/MemMang/heap_N.c`).
pub const HEAP_SCHEMES: &[(u8, &str)] = &[
    (
        1,
        "heap_1: allocate only, never free (simplest, deterministic)",
    ),
    (2, "heap_2: free without merging (legacy; prefer heap_4)"),
    (3, "heap_3: wraps malloc()/free() (uses the C library heap)"),
    (
        4,
        "heap_4: first fit with merging of free blocks (recommended)",
    ),
    (5, "heap_5: like heap_4 across several RAM regions"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Text(String),
    /// `#define <key> <value>` plus any trailing comment, kept verbatim.
    Define {
        /// Indent, `#define`, the key and the spacing before the value.
        prefix: String,
        key: String,
        value: String,
        tail: String,
        /// The line ended with `\n` (false only for a last line without one).
        nl: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeRtosConfig {
    lines: Vec<Line>,
}

impl FreeRtosConfig {
    pub fn parse(text: &str) -> Self {
        let lines = text
            .split_inclusive('\n')
            .map(|raw| {
                let body = raw.strip_suffix('\n').unwrap_or(raw);
                // keep `\r\n` files intact: the `\r` stays in the tail
                let (body, cr) = match body.strip_suffix('\r') {
                    Some(b) => (b, "\r"),
                    None => (body, ""),
                };
                match parse_define(body, raw.ends_with('\n')) {
                    Some(Line::Define {
                        prefix,
                        key,
                        value,
                        tail,
                        nl,
                    }) => Line::Define {
                        prefix,
                        key,
                        value,
                        tail: format!("{tail}{cr}"),
                        nl,
                    },
                    _ => Line::Text(raw.to_string()),
                }
            })
            .collect();
        Self { lines }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines.iter().rev().find_map(|l| match l {
            Line::Define { key: k, value, .. } if k == key => Some(value.as_str()),
            _ => None,
        })
    }

    /// Value or the field's default.
    pub fn value(&self, f: &Field) -> String {
        self.get(f.key)
            .map_or_else(|| f.default.to_string(), str::to_string)
    }

    /// Set a value: replaces an existing `#define` or adds one before the
    /// closing `#endif` include guard (or at the end).
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        if let Some(f) = FIELDS.iter().find(|f| f.key == key) {
            validate(f, value)?;
        } else if value.is_empty() || value.contains(['\n', '\r']) {
            return Err(format!("invalid value for {key}"));
        }
        for l in self.lines.iter_mut().rev() {
            if let Line::Define {
                key: k, value: v, ..
            } = l
                && k == key
            {
                *v = value.to_string();
                return Ok(());
            }
        }
        let new = Line::Define {
            prefix: format!("#define {key} "),
            key: key.to_string(),
            value: value.to_string(),
            tail: String::new(),
            nl: true,
        };
        let guard = self
            .lines
            .iter()
            .rposition(|l| matches!(l, Line::Text(t) if t.trim_start().starts_with("#endif")));
        match guard {
            Some(i) => self.lines.insert(i, new),
            None => {
                match self.lines.last_mut() {
                    Some(Line::Text(t)) if !t.ends_with('\n') => t.push('\n'),
                    Some(Line::Define { nl, .. }) => *nl = true,
                    _ => {}
                }
                self.lines.push(new);
            }
        }
        Ok(())
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for l in &self.lines {
            match l {
                Line::Text(t) => out.push_str(t),
                Line::Define {
                    prefix,
                    value,
                    tail,
                    nl,
                    ..
                } => {
                    out.push_str(prefix);
                    out.push_str(value);
                    out.push_str(tail);
                    if *nl {
                        out.push('\n');
                    }
                }
            }
        }
        out
    }
}

fn parse_define(body: &str, nl: bool) -> Option<Line> {
    let rest = body.trim_start().strip_prefix('#')?.trim_start();
    let rest = rest.strip_prefix("define")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start();
    let key_len = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    let key = &rest[..key_len];
    if !key.starts_with("config") || rest[key_len..].starts_with('(') {
        return None;
    }
    let after = &rest[key_len..];
    let value_part = after.trim_start();
    if value_part.is_empty() || !after.starts_with([' ', '\t']) {
        return None;
    }
    let prefix = &body[..body.len() - value_part.len()];
    // A trailing `/* ... */` or `// ...` comment is kept as is.
    let cut = [value_part.find("/*"), value_part.find("//")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(value_part.len());
    let value = value_part[..cut].trim_end();
    let tail_start = value.len();
    let tail = &value_part[tail_start..];
    Some(Line::Define {
        prefix: prefix.to_string(),
        key: key.to_string(),
        value: value.to_string(),
        tail: tail.to_string(),
        nl,
    })
}

/// `( ( size_t ) ( 16 * 1024 ) )` → 16384; plain numbers and `U`/`UL`
/// suffixes too. `None` for anything that is not simple arithmetic.
pub fn eval_number(expr: &str) -> Option<u64> {
    let mut s: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    for cast in [
        "(size_t)",
        "(TickType_t)",
        "(uint32_t)",
        "(uint16_t)",
        "(unsigned)",
    ] {
        s = s.replace(cast, "");
    }
    let s = s.replace("UL", "").replace(['U', 'u'], "");
    let mut p = Parser {
        s: s.as_bytes(),
        i: 0,
    };
    let v = p.expr()?;
    (p.i == p.s.len()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn expr(&mut self) -> Option<u64> {
        let mut v = self.term()?;
        while let Some(&op) = self.s.get(self.i) {
            match op {
                b'+' => {
                    self.i += 1;
                    v = v.checked_add(self.term()?)?;
                }
                b'-' => {
                    self.i += 1;
                    v = v.checked_sub(self.term()?)?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn term(&mut self) -> Option<u64> {
        let mut v = self.atom()?;
        while let Some(&op) = self.s.get(self.i) {
            match op {
                b'*' => {
                    self.i += 1;
                    v = v.checked_mul(self.atom()?)?;
                }
                b'/' => {
                    self.i += 1;
                    v = v.checked_div(self.atom()?)?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<u64> {
        if self.s.get(self.i) == Some(&b'(') {
            self.i += 1;
            let v = self.expr()?;
            (self.s.get(self.i) == Some(&b')')).then(|| self.i += 1)?;
            return Some(v);
        }
        let start = self.i;
        if self.s[self.i..].starts_with(b"0x") || self.s[self.i..].starts_with(b"0X") {
            self.i += 2;
            let hs = self.i;
            while self.s.get(self.i).is_some_and(u8::is_ascii_hexdigit) {
                self.i += 1;
            }
            return u64::from_str_radix(std::str::from_utf8(&self.s[hs..self.i]).ok()?, 16).ok();
        }
        while self.s.get(self.i).is_some_and(u8::is_ascii_digit) {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()?
            .parse()
            .ok()
    }
}

pub fn validate(f: &Field, value: &str) -> Result<(), String> {
    match f.kind {
        FieldKind::Bool if matches!(value, "0" | "1") => Ok(()),
        FieldKind::Bool => Err(format!("{} must be 0 or 1", f.label)),
        FieldKind::Choice(list) if list.contains(&value) => Ok(()),
        FieldKind::Choice(list) => Err(format!("{} must be one of {}", f.label, list.join(", "))),
        FieldKind::Int { min, max } => match eval_number(value) {
            Some(n) if (min..=max).contains(&n) => Ok(()),
            Some(n) => Err(format!("{} must be {min}..={max}, not {n}", f.label)),
            None => Err(format!("{} must be a number", f.label)),
        },
    }
}

/// The heap scheme a FreeRTOS CMake project builds
/// (`set(FREERTOS_HEAP "4" CACHE STRING "")`).
pub fn cmake_heap(cmake: &str) -> Option<u8> {
    cmake.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("set(FREERTOS_HEAP")?;
        rest.chars()
            .find(char::is_ascii_digit)?
            .to_digit(10)
            .map(|d| d as u8)
    })
}

/// Rewrite the `FREERTOS_HEAP` line (or add one) in a `CMakeLists.txt`.
pub fn set_cmake_heap(cmake: &str, scheme: u8) -> Result<String, String> {
    if !(1..=5).contains(&scheme) {
        return Err("heap scheme must be 1..5".into());
    }
    let line = format!("set(FREERTOS_HEAP \"{scheme}\" CACHE STRING \"FreeRTOS heap_N.c\" FORCE)");
    let mut found = false;
    let mut out: Vec<String> = cmake
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("set(FREERTOS_HEAP") {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        let at = out
            .iter()
            .position(|l| l.trim_start().starts_with("project("))
            .map_or(out.len(), |i| i + 1);
        out.insert(at, line);
    }
    Ok(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "#ifndef FREERTOS_CONFIG_H\n#define FREERTOS_CONFIG_H\n\n/* Scheduler */\n#define configUSE_PREEMPTION 1\n#define configTICK_RATE_HZ   ( ( TickType_t ) 1000 ) /* 1 ms */\n#define configTOTAL_HEAP_SIZE ( ( size_t ) ( 16 * 1024 ) )\n  #define configMAX_PRIORITIES 5 // levels\n#define configASSERT( x ) if( ( x ) == 0 ) { for( ;; ); }\n#define INCLUDE_vTaskDelay 1\n\n#endif /* FREERTOS_CONFIG_H */\n";

    #[test]
    fn round_trip_is_byte_exact() {
        let c = FreeRtosConfig::parse(SAMPLE);
        assert_eq!(c.render(), SAMPLE);
        assert_eq!(c.get("configMAX_PRIORITIES"), Some("5"));
        assert_eq!(c.get("configASSERT"), None, "function-like macros are text");
        assert_eq!(
            eval_number(c.get("configTOTAL_HEAP_SIZE").unwrap()),
            Some(16384)
        );
        assert_eq!(
            eval_number(c.get("configTICK_RATE_HZ").unwrap()),
            Some(1000)
        );
    }

    #[test]
    fn edits_keep_comments_and_add_before_guard() {
        let mut c = FreeRtosConfig::parse(SAMPLE);
        c.set("configTICK_RATE_HZ", "500").unwrap();
        c.set("configMAX_PRIORITIES", "7").unwrap();
        c.set("configUSE_MUTEXES", "1").unwrap();
        let out = c.render();
        assert!(
            out.contains("#define configTICK_RATE_HZ   500 /* 1 ms */\n"),
            "{out}"
        );
        assert!(out.contains("  #define configMAX_PRIORITIES 7 // levels\n"));
        assert!(
            out.contains("#define configUSE_MUTEXES 1\n\n#endif")
                || out.contains("#define configUSE_MUTEXES 1\n#endif"),
            "{out}"
        );
        assert!(out.contains("configASSERT( x )"));
        let again = FreeRtosConfig::parse(&out);
        assert_eq!(again.render(), out);
        assert_eq!(again.get("configUSE_MUTEXES"), Some("1"));
    }

    #[test]
    fn validation() {
        let mut c = FreeRtosConfig::parse("");
        assert!(c.set("configTICK_RATE_HZ", "0").is_err());
        assert!(c.set("configTICK_RATE_HZ", "abc").is_err());
        assert!(c.set("configUSE_MUTEXES", "2").is_err());
        assert!(c.set("configCHECK_FOR_STACK_OVERFLOW", "3").is_err());
        assert!(c.set("configTOTAL_HEAP_SIZE", "( 8 * 1024 )").is_ok());
        assert!(c.set("configFOO", "1\n#define x").is_err());
        assert_eq!(c.render(), "#define configTOTAL_HEAP_SIZE ( 8 * 1024 )\n");
        assert_eq!(eval_number("0x400"), Some(1024));
        assert_eq!(eval_number("10UL"), Some(10));
        assert_eq!(eval_number("(1"), None);
        assert_eq!(eval_number("1/0"), None);
    }

    #[test]
    fn cmake_heap_line() {
        let src = "cmake_minimum_required(VERSION 3.20)\nproject(demo C)\n";
        assert_eq!(cmake_heap(src), None);
        let out = set_cmake_heap(src, 4).unwrap();
        assert_eq!(cmake_heap(&out), Some(4));
        let out = set_cmake_heap(&out, 1).unwrap();
        assert_eq!(cmake_heap(&out), Some(1));
        assert_eq!(out.matches("FREERTOS_HEAP").count(), 1);
        assert!(set_cmake_heap(src, 9).is_err());
    }
}
