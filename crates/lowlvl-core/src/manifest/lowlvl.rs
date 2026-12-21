// SPDX-License-Identifier: Apache-2.0
//! Per-project `lowlvl.toml`.
//!
//! ```toml
//! [project]
//! name = "weather-node"
//! default_env = "xiao_esp32s3"
//!
//! [env.xiao_esp32s3]
//! fqbn = "esp32:esp32:XIAO_ESP32S3"
//! libraries = ["Adafruit BME280 Library@2.2.4"]
//! monitor_baud = 115200
//! ```

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const MANIFEST_FILE: &str = "lowlvl.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EnvKind {
    /// Built and uploaded via arduino-cli (requires `fqbn`).
    #[default]
    Arduino,
    /// Compiled and run on this computer with a host C/C++ compiler.
    Host,
    /// Delegated to PlatformIO Core (`pio run -e <name>`).
    Pio,
    /// CMake project (`cmake --preset` / `cmake --build`), host or cross.
    Cmake,
    /// Zephyr application built with `west build -b <board>`.
    West,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectSection {
    pub name: String,
    pub default_env: Option<String>,
    /// `arduino`, `cpp` or `rtos` (inferred from the files when absent).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<crate::project_mode::ProjectMode>,
    /// `freertos`, `zephyr`, `qnx` or `vxworks` for RTOS projects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtos: Option<crate::project_mode::RtosKind>,
    /// How firmware reaches the target: `usb`, `probe`, `ssh` or `sim`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport: Option<crate::project_mode::Transport>,
    /// `user@host[:port]` for the SSH transport.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh_target: Option<String>,
    /// Debug probe backend for the probe transport: `probe-rs`, `openocd`, `pyocd`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Env {
    pub kind: EnvKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fqbn: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub board_options: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub build_flags: Vec<String>,
    /// `Name` or `Name@1.2.3`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<String>,
    /// `"auto"` or a port such as `COM3` / `/dev/ttyACM0`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_port: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_speed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub programmer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitor_baud: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub monitor_filters: Vec<String>,
    /// Host envs: `auto | clang | gcc | msvc | zig`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compiler: Option<String>,
    /// Host envs: `c11`, `c++17`, ...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub std: Option<String>,
    /// Host envs: source globs relative to the project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// CMake envs: `debug`, `release` or `relwithdebinfo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// CMake envs: the executable target to build and run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// West envs: Zephyr board (`xiao_esp32c6/esp32c6/hpcore`, `native_sim`).
    /// CMake cross envs: the BSP or QEMU target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    /// CMake cross envs: toolchain file relative to the project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toolchain_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Manifest {
    pub project: ProjectSection,
    pub env: BTreeMap<String, Env>,
}

pub const KNOWN_FILTERS: &[&str] = &[
    "time",
    "hexlify",
    "colorize",
    "nocontrol",
    "log2file",
    "esp_exception_decoder",
];

/// A library requirement such as `Servo@1.2.1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySpec {
    pub name: String,
    pub version: Option<String>,
}

impl LibrarySpec {
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let (name, version) = match s.rsplit_once('@') {
            Some((n, v)) => (n.trim(), Some(v.trim())),
            None => (s, None),
        };
        if name.is_empty()
            || name.len() > 128
            || name.starts_with('-')
            || name.chars().any(char::is_control)
        {
            return Err(format!("invalid library name '{name}'"));
        }
        if let Some(v) = version
            && (v.is_empty()
                || !v
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')))
        {
            return Err(format!("invalid version '{v}' for library '{name}'"));
        }
        Ok(Self {
            name: name.to_string(),
            version: version.map(str::to_string),
        })
    }

    /// Argument form for `arduino-cli lib install`.
    pub fn to_arg(&self) -> String {
        match &self.version {
            Some(v) => format!("{}@{}", self.name, v),
            None => self.name.clone(),
        }
    }
}

/// `vendor:arch:board[:opt=val,...]`
pub fn is_valid_fqbn(fqbn: &str) -> bool {
    let parts: Vec<&str> = fqbn.splitn(4, ':').collect();
    let ident = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    };
    parts.len() >= 3
        && parts[..3].iter().all(|p| ident(p))
        && parts.get(3).is_none_or(|opts| {
            opts.split(',').all(|kv| {
                kv.split_once('=').is_some_and(|(k, v)| {
                    ident(k)
                        && !v.is_empty()
                        && v.chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                })
            })
        })
}

/// CMake build presets written by `lowlvl-cli` (`CMakePresets.json`).
pub const CMAKE_PRESETS: &[&str] = &["debug", "release", "relwithdebinfo"];

/// A CMake target, Zephyr board (`xiao_esp32c6/esp32c6/hpcore`,
/// `arduino_uno_r4@wifi`) or BSP name: never an option or a path escape.
pub fn is_valid_target(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with(['-', '/', '.'])
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/' | '@' | '.' | '+'))
}

pub fn is_valid_env_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

impl Manifest {
    pub fn parse(src: &str) -> Result<Self, String> {
        let m: Manifest =
            toml::from_str(src).map_err(|e: toml::de::Error| e.message().to_string())?;
        m.validate()?;
        Ok(m)
    }

    pub fn load(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join(MANIFEST_FILE);
        match std::fs::read_to_string(&path) {
            Ok(src) => Self::parse(&src)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    /// Validate all envs; returns the first problem in a user-facing form.
    pub fn validate(&self) -> Result<(), String> {
        if self.env.is_empty() {
            return Err("no [env.<name>] sections defined".into());
        }
        if let Some(d) = &self.project.default_env
            && !self.env.contains_key(d)
        {
            return Err(format!(
                "project.default_env '{d}' does not match any [env.*]"
            ));
        }
        for (name, env) in &self.env {
            let ctx = |msg: String| format!("[env.{name}] {msg}");
            if !is_valid_env_name(name) {
                return Err(ctx("name must use only letters, digits, '_' or '-'".into()));
            }
            match env.kind {
                EnvKind::Arduino => match &env.fqbn {
                    None => return Err(ctx("needs `fqbn` (e.g. \"arduino:avr:uno\")".into())),
                    Some(f) if !is_valid_fqbn(f) => return Err(ctx(format!("invalid fqbn '{f}'"))),
                    Some(_) => {}
                },
                EnvKind::Host => {
                    if env.fqbn.is_some() {
                        return Err(ctx("host environments must not set `fqbn`".into()));
                    }
                    if let Some(c) = &env.compiler
                        && !matches!(c.as_str(), "auto" | "clang" | "gcc" | "msvc" | "zig")
                    {
                        return Err(ctx(format!("unknown compiler '{c}'")));
                    }
                }
                EnvKind::Pio => {}
                EnvKind::Cmake => {
                    if env.fqbn.is_some() {
                        return Err(ctx("cmake environments must not set `fqbn`".into()));
                    }
                    if let Some(p) = &env.preset
                        && !CMAKE_PRESETS.contains(&p.as_str())
                    {
                        return Err(ctx(format!(
                            "unknown preset '{p}' (known: {})",
                            CMAKE_PRESETS.join(", ")
                        )));
                    }
                    for (key, v) in [("target", &env.target), ("board", &env.board)] {
                        if let Some(v) = v
                            && !is_valid_target(v)
                        {
                            return Err(ctx(format!("invalid {key} '{v}'")));
                        }
                    }
                    if let Some(t) = &env.toolchain_file
                        && (t.contains("..") || t.chars().any(|c| c == '\0' || c == '\n'))
                    {
                        return Err(ctx(format!("invalid toolchain_file '{t}'")));
                    }
                }
                EnvKind::West => match &env.board {
                    None => return Err(ctx("needs `board` (e.g. \"native_sim\")".into())),
                    Some(b) if !is_valid_target(b) => {
                        return Err(ctx(format!("invalid board '{b}'")));
                    }
                    Some(_) => {}
                },
            }
            for lib in &env.libraries {
                LibrarySpec::parse(lib).map_err(ctx)?;
            }
            for f in &env.monitor_filters {
                if !KNOWN_FILTERS.contains(&f.as_str()) {
                    return Err(ctx(format!(
                        "unknown monitor filter '{f}' (known: {})",
                        KNOWN_FILTERS.join(", ")
                    )));
                }
            }
            if let Some(b) = env.monitor_baud
                && !(300..=5_000_000).contains(&b)
            {
                return Err(ctx(format!("monitor_baud {b} out of range")));
            }
            for flag in &env.build_flags {
                if flag.chars().any(|c| c == '\0' || c == '\n') {
                    return Err(ctx("build_flags must not contain NUL or newlines".into()));
                }
            }
        }
        Ok(())
    }

    /// The env to use when none is named: `default_env`, else the first one.
    pub fn default_env(&self) -> Option<(&str, &Env)> {
        if let Some(d) = &self.project.default_env {
            return self.env.get_key_value(d).map(|(k, v)| (k.as_str(), v));
        }
        self.env.iter().next().map(|(k, v)| (k.as_str(), v))
    }
}

/// Set (or with `None` remove) string keys of the `[project]` table in
/// `lowlvl.toml` text, keeping comments, order and line endings.
pub fn set_project_keys(text: &str, pairs: &[(&str, Option<&str>)]) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let quote = |v: &str| {
        let mut q = String::from('"');
        for c in v.chars() {
            match c {
                '"' => q.push_str("\\\""),
                '\\' => q.push_str("\\\\"),
                c if c.is_control() => {}
                c => q.push(c),
            }
        }
        q.push('"');
        q
    };
    let header = lines.iter().position(|l| l.trim() == "[project]");
    let start = match header {
        Some(h) => h,
        None => {
            lines.insert(0, "[project]".into());
            if lines.len() > 1 {
                lines.insert(1, String::new());
            }
            0
        }
    };
    for (key, value) in pairs {
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, l)| l.trim_start().starts_with('['))
            .map_or(lines.len(), |(i, _)| i);
        let found = (start + 1..end).find(|&i| {
            let l = lines[i].trim_start();
            l.strip_prefix(key)
                .is_some_and(|rest| rest.trim_start().starts_with('='))
        });
        match (found, value) {
            (Some(i), Some(v)) => lines[i] = format!("{key} = {}", quote(v)),
            (Some(i), None) => {
                lines.remove(i);
            }
            (None, Some(v)) => {
                // after the table's last non-blank line
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                lines.insert(at, format!("{key} = {}", quote(v)));
            }
            (None, None) => {}
        }
    }
    let mut out = lines.join(nl);
    if text.ends_with('\n') || text.is_empty() {
        out.push_str(nl);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
[project]
name = "weather-node"
default_env = "xiao_esp32s3"

[env.uno_r4]
fqbn = "arduino:renesas_uno:minima"
build_flags = ["-DDEBUG=1"]
libraries = ["Adafruit BME280 Library@2.2.4"]
upload_port = "auto"
monitor_baud = 115200

[env.xiao_esp32s3]
fqbn = "esp32:esp32:XIAO_ESP32S3"
board_options = { PSRAM = "opi" }
monitor_filters = ["esp_exception_decoder", "time"]

[env.native]
kind = "host"
compiler = "auto"
std = "c++17"
sources = ["src/**/*.cpp"]
"#;

    #[test]
    fn sample_parses() {
        let m = Manifest::parse(SAMPLE).unwrap();
        assert_eq!(m.env.len(), 3);
        assert_eq!(m.default_env().unwrap().0, "xiao_esp32s3");
        assert_eq!(m.env["native"].kind, EnvKind::Host);
        let back = Manifest::parse(&m.to_toml().unwrap()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn validation_errors() {
        let cases = [
            ("[env.a]\n", "needs `fqbn`"),
            ("[env.a]\nfqbn = \"uno\"\n", "invalid fqbn"),
            (
                "[env.a]\nkind = \"host\"\nfqbn = \"a:b:c\"\n",
                "must not set",
            ),
            (
                "[env.a]\nfqbn = \"a:b:c\"\nmonitor_filters = [\"rainbow\"]\n",
                "unknown monitor filter",
            ),
            (
                "[project]\ndefault_env = \"x\"\n[env.a]\nfqbn = \"a:b:c\"\n",
                "does not match",
            ),
            (
                "[env.a]\nfqbn = \"a:b:c\"\nlibraries = [\"-rf@1\"]\n",
                "invalid library",
            ),
            ("[env.a]\nfqbn = \"a:b:c\"\nfqbm = 1\n", "unknown field"),
            ("[project]\nname = \"x\"\n", "no [env"),
        ];
        for (src, needle) in cases {
            let err = Manifest::parse(src).unwrap_err();
            assert!(err.contains(needle), "{src:?} -> {err}");
        }
    }

    #[test]
    fn modes_cmake_and_west_round_trip() {
        use crate::project_mode::{ProjectMode, RtosKind, Transport};
        let src = r#"
[project]
name = "blinky"
mode = "rtos"
rtos = "zephyr"
transport = "sim"
default_env = "sim"

[env.sim]
kind = "west"
board = "native_sim"

[env.c6]
kind = "west"
board = "xiao_esp32c6/esp32c6/hpcore"

[env.host]
kind = "cmake"
preset = "debug"
target = "app"
"#;
        let m = Manifest::parse(src).unwrap();
        assert_eq!(m.project.mode, Some(ProjectMode::Rtos));
        assert_eq!(m.project.rtos, Some(RtosKind::Zephyr));
        assert_eq!(m.project.transport, Some(Transport::Sim));
        assert_eq!(m.env["c6"].kind, EnvKind::West);
        assert_eq!(Manifest::parse(&m.to_toml().unwrap()).unwrap(), m);
        for (bad, needle) in [
            ("[env.a]\nkind = \"west\"\n", "needs `board`"),
            (
                "[env.a]\nkind = \"west\"\nboard = \"-x\"\n",
                "invalid board",
            ),
            (
                "[env.a]\nkind = \"cmake\"\npreset = \"fast\"\n",
                "unknown preset",
            ),
            (
                "[env.a]\nkind = \"cmake\"\ntoolchain_file = \"../x\"\n",
                "invalid toolchain_file",
            ),
            (
                "[project]\nmode = \"cobol\"\n[env.a]\nkind = \"cmake\"\n",
                "unknown variant",
            ),
        ] {
            let err = Manifest::parse(bad).unwrap_err();
            assert!(err.contains(needle), "{bad:?} -> {err}");
        }
        assert!(is_valid_target("arduino_uno_r4@wifi"));
        assert!(!is_valid_target("../etc"));
    }

    #[test]
    fn fqbn_rules() {
        assert!(is_valid_fqbn("arduino:avr:uno"));
        assert!(is_valid_fqbn("esp32:esp32:esp32s3:PSRAM=opi,FlashSize=16M"));
        assert!(!is_valid_fqbn("arduino:avr"));
        assert!(!is_valid_fqbn("arduino:avr:uno:PSRAM"));
        assert!(!is_valid_fqbn("arduino:avr:uno; rm -rf"));
    }

    #[test]
    fn library_specs() {
        assert_eq!(
            LibrarySpec::parse("Servo@1.2.1").unwrap(),
            LibrarySpec {
                name: "Servo".into(),
                version: Some("1.2.1".into())
            }
        );
        assert_eq!(
            LibrarySpec::parse("Adafruit GFX Library").unwrap().to_arg(),
            "Adafruit GFX Library"
        );
        assert!(LibrarySpec::parse("x@^1.0").is_err());
        assert!(LibrarySpec::parse("@1.0").is_err());
    }

    #[test]
    fn project_keys_are_edited_in_place() {
        let src = "# my project\r\n[project]\r\nname = \"demo\" # keep\r\n\r\n[env.native]\r\nkind = \"host\"\r\n";
        let out = set_project_keys(src, &[("mode", Some("rtos")), ("rtos", Some("zephyr"))]);
        assert_eq!(
            out,
            "# my project\r\n[project]\r\nname = \"demo\" # keep\r\nmode = \"rtos\"\r\nrtos = \"zephyr\"\r\n\r\n[env.native]\r\nkind = \"host\"\r\n"
        );
        let again = set_project_keys(&out, &[("mode", Some("cpp")), ("rtos", None)]);
        assert!(again.contains("mode = \"cpp\"") && !again.contains("rtos ="));
        assert!(again.contains("[env.native]"));
        let m = Manifest::parse(&again.replace('\r', "")).unwrap();
        assert_eq!(m.project.mode, Some(crate::project_mode::ProjectMode::Cpp));
        // no table yet; quotes are escaped
        let fresh = set_project_keys(
            "[env.a]\nkind = \"host\"\n",
            &[("ssh_target", Some("a\"b"))],
        );
        assert!(fresh.starts_with("[project]\nssh_target = \"a\\\"b\"\n"));
        // a key that only starts the same is not touched
        let s = set_project_keys("[project]\nmodes = 1\n", &[("mode", Some("cpp"))]);
        assert!(s.contains("modes = 1") && s.contains("mode = \"cpp\""));
    }
}
