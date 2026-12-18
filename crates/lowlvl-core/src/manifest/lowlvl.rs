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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectSection {
    pub name: String,
    pub default_env: Option<String>,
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
}
