// SPDX-License-Identifier: Apache-2.0
//! Zephyr `prj.conf` (Kconfig fragment) editor and Devicetree overlay
//! snippets. Comments, blank lines and unknown options are kept as they are.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptKind {
    Bool,
    Int { min: i64, max: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opt {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: OptKind,
    /// Value when the option is not in `prj.conf` (Zephyr's usual default).
    pub default: &'static str,
    pub help: &'static str,
}

pub const OPTIONS: &[Opt] = &[
    Opt {
        key: "CONFIG_SYS_CLOCK_TICKS_PER_SEC",
        label: "Tick rate (Hz)",
        kind: OptKind::Int {
            min: 10,
            max: 100_000,
        },
        default: "10000",
        help: "Kernel ticks per second (many boards default to 10000; 1000 is common for RTOS-style timing).",
    },
    Opt {
        key: "CONFIG_NUM_PREEMPT_PRIORITIES",
        label: "Preemptible priorities",
        kind: OptKind::Int { min: 1, max: 128 },
        default: "15",
        help: "Thread priorities 0..N-1 can be preempted; negative priorities are cooperative.",
    },
    Opt {
        key: "CONFIG_MAIN_STACK_SIZE",
        label: "main() stack (bytes)",
        kind: OptKind::Int {
            min: 256,
            max: 1 << 20,
        },
        default: "1024",
        help: "Stack of the thread that runs main().",
    },
    Opt {
        key: "CONFIG_HEAP_MEM_POOL_SIZE",
        label: "System heap (bytes)",
        kind: OptKind::Int {
            min: 0,
            max: 1 << 30,
        },
        default: "0",
        help: "k_malloc() pool. 0 disables it.",
    },
    Opt {
        key: "CONFIG_THREAD_NAME",
        label: "Thread names",
        kind: OptKind::Bool,
        default: "n",
        help: "Keep thread names for the shell, debugger and Task Inspector.",
    },
    Opt {
        key: "CONFIG_THREAD_ANALYZER",
        label: "Thread analyzer",
        kind: OptKind::Bool,
        default: "n",
        help: "Prints stack use and CPU % per thread: feeds the Task Inspector over serial.",
    },
    Opt {
        key: "CONFIG_THREAD_ANALYZER_AUTO",
        label: "Thread analyzer (periodic)",
        kind: OptKind::Bool,
        default: "n",
        help: "Run the analyzer every CONFIG_THREAD_ANALYZER_AUTO_INTERVAL seconds.",
    },
    Opt {
        key: "CONFIG_STACK_SENTINEL",
        label: "Stack sentinel",
        kind: OptKind::Bool,
        default: "n",
        help: "Check a canary word at the end of each stack on every switch.",
    },
    Opt {
        key: "CONFIG_HW_STACK_PROTECTION",
        label: "HW stack protection",
        kind: OptKind::Bool,
        default: "n",
        help: "Use the MPU to fault on stack overflow (where supported).",
    },
    Opt {
        key: "CONFIG_GPIO",
        label: "GPIO driver",
        kind: OptKind::Bool,
        default: "n",
        help: "Enable the GPIO API (LEDs, buttons).",
    },
    Opt {
        key: "CONFIG_SERIAL",
        label: "Serial driver",
        kind: OptKind::Bool,
        default: "y",
        help: "UART drivers for the console.",
    },
    Opt {
        key: "CONFIG_LOG",
        label: "Logging",
        kind: OptKind::Bool,
        default: "n",
        help: "LOG_INF()/LOG_ERR() subsystem.",
    },
    Opt {
        key: "CONFIG_SHELL",
        label: "Shell",
        kind: OptKind::Bool,
        default: "n",
        help: "Interactive shell on the console (`kernel threads`, `kernel stacks`).",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Text(String),
    Set {
        key: String,
        value: String,
    },
    /// `# CONFIG_X is not set`
    Unset {
        key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PrjConf {
    lines: Vec<Line>,
}

impl PrjConf {
    pub fn parse(text: &str) -> Self {
        let lines = text
            .lines()
            .map(|l| {
                let t = l.trim();
                if let Some(rest) = t.strip_prefix("# ")
                    && let Some(key) = rest.strip_suffix(" is not set")
                    && key.starts_with("CONFIG_")
                    && l == t
                {
                    return Line::Unset { key: key.into() };
                }
                if l == t
                    && let Some((k, v)) = t.split_once('=')
                    && k.starts_with("CONFIG_")
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Line::Set {
                        key: k.into(),
                        value: v.into(),
                    };
                }
                Line::Text(l.to_string())
            })
            .collect();
        Self { lines }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines.iter().rev().find_map(|l| match l {
            Line::Set { key: k, value } if k == key => Some(value.as_str()),
            Line::Unset { key: k } if k == key => Some("n"),
            _ => None,
        })
    }

    pub fn value(&self, o: &Opt) -> String {
        self.get(o.key).unwrap_or(o.default).to_string()
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        if !key.starts_with("CONFIG_")
            || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!("invalid Kconfig symbol {key}"));
        }
        if let Some(o) = OPTIONS.iter().find(|o| o.key == key) {
            validate(o, value)?;
        } else if value.is_empty() || value.contains(['\n', '\r']) {
            return Err(format!("invalid value for {key}"));
        }
        let new = Line::Set {
            key: key.into(),
            value: value.into(),
        };
        match self.lines.iter().rposition(
            |l| matches!(l, Line::Set { key: k, .. } | Line::Unset { key: k } if k == key),
        ) {
            Some(i) => self.lines[i] = new,
            None => self.lines.push(new),
        }
        Ok(())
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for l in &self.lines {
            match l {
                Line::Text(t) => out.push_str(t),
                Line::Set { key, value } => {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(value);
                }
                Line::Unset { key } => {
                    out.push_str("# ");
                    out.push_str(key);
                    out.push_str(" is not set");
                }
            }
            out.push('\n');
        }
        out
    }
}

pub fn validate(o: &Opt, value: &str) -> Result<(), String> {
    match o.kind {
        OptKind::Bool if matches!(value, "y" | "n") => Ok(()),
        OptKind::Bool => Err(format!("{} must be y or n", o.label)),
        OptKind::Int { min, max } => match value.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(()),
            Ok(n) => Err(format!("{} must be {min}..={max}, not {n}", o.label)),
            Err(_) => Err(format!("{} must be a whole number", o.label)),
        },
    }
}

/// Devicetree overlay snippets the configurator can append to
/// `app.overlay` (or `boards/<board>.overlay`).
pub const OVERLAY_SNIPPETS: &[(&str, &str)] = &[
    (
        "LED alias on GPIO0 pin 13",
        "/ {\n\taliases {\n\t\tled0 = &user_led;\n\t};\n\tleds {\n\t\tcompatible = \"gpio-leds\";\n\t\tuser_led: led_0 {\n\t\t\tgpios = <&gpio0 13 GPIO_ACTIVE_HIGH>;\n\t\t};\n\t};\n};\n",
    ),
    (
        "Enable I2C0 with a sensor at 0x76",
        "&i2c0 {\n\tstatus = \"okay\";\n\tclock-frequency = <I2C_BITRATE_STANDARD>;\n\tbme280@76 {\n\t\tcompatible = \"bosch,bme280\";\n\t\treg = <0x76>;\n\t};\n};\n",
    ),
    (
        "Console on UART1",
        "/ {\n\tchosen {\n\t\tzephyr,console = &uart1;\n\t\tzephyr,shell-uart = &uart1;\n\t};\n};\n\n&uart1 {\n\tstatus = \"okay\";\n\tcurrent-speed = <115200>;\n};\n",
    ),
];

/// Append a snippet to an overlay file's text (with a blank line between).
pub fn append_snippet(existing: &str, snippet: &str) -> String {
    let mut out = existing.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(snippet);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Blinky\nCONFIG_GPIO=y\n\n# CONFIG_LOG is not set\nCONFIG_MAIN_STACK_SIZE=2048\nCONFIG_BT_DEVICE_NAME=\"lowlvl\"\n  CONFIG_INDENTED=y\n";

    #[test]
    fn round_trip_and_edit() {
        let mut c = PrjConf::parse(SAMPLE);
        assert_eq!(c.render(), SAMPLE);
        assert_eq!(c.get("CONFIG_GPIO"), Some("y"));
        assert_eq!(c.get("CONFIG_LOG"), Some("n"));
        assert_eq!(c.get("CONFIG_BT_DEVICE_NAME"), Some("\"lowlvl\""));
        assert_eq!(c.get("CONFIG_INDENTED"), None, "indented lines stay text");
        c.set("CONFIG_LOG", "y").unwrap();
        c.set("CONFIG_THREAD_ANALYZER", "y").unwrap();
        c.set("CONFIG_MAIN_STACK_SIZE", "4096").unwrap();
        let out = c.render();
        assert!(out.contains("\nCONFIG_LOG=y\n") && !out.contains("is not set"));
        assert!(out.ends_with("CONFIG_THREAD_ANALYZER=y\n"));
        assert!(out.contains("CONFIG_MAIN_STACK_SIZE=4096"));
        assert!(out.starts_with("# Blinky\n"));
        assert_eq!(PrjConf::parse(&out).render(), out);
    }

    #[test]
    fn validation() {
        let mut c = PrjConf::default();
        assert!(c.set("CONFIG_GPIO", "maybe").is_err());
        assert!(c.set("CONFIG_MAIN_STACK_SIZE", "12").is_err());
        assert!(c.set("CONFIG_MAIN_STACK_SIZE", "x").is_err());
        assert!(c.set("NOT_CONFIG", "y").is_err());
        assert!(c.set("CONFIG_X; rm", "y").is_err());
        assert!(c.set("CONFIG_CUSTOM", "a\nb").is_err());
        assert!(c.set("CONFIG_CUSTOM", "42").is_ok());
        assert_eq!(c.value(&OPTIONS[0]), "10000");
    }

    #[test]
    fn overlay_snippets() {
        let out = append_snippet("&uart0 {};\n\n\n", OVERLAY_SNIPPETS[0].1);
        assert!(out.starts_with("&uart0 {};\n\n/ {"));
        assert!(out.ends_with("};\n"));
        assert_eq!(append_snippet("", "x"), "x\n");
        for (_, s) in OVERLAY_SNIPPETS {
            assert_eq!(s.matches('{').count(), s.matches('}').count());
        }
    }
}
