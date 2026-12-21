// SPDX-License-Identifier: Apache-2.0
//! Clean-room `platformio.ini` reader and translator to `lowlvl.toml`.
//!
//! Supports sections, multi-line values (indented continuation lines),
//! `;`/`#` comments, inline ` ;` comments, the common `[env]` section,
//! `extends`, and `${section.key}` / `${this.key}` interpolation.
//! `${sysenv.*}` is deliberately left unresolved (the importer is pure).

use super::{Env, EnvKind, LibrarySpec, Manifest, ProjectSection};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const MAX_DEPTH: usize = 10;
pub const MAX_INI_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PioIni {
    /// Sections in file order; each holds `(key, value)` in file order.
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl PioIni {
    pub fn parse(src: &str) -> Result<Self, String> {
        if src.len() > MAX_INI_BYTES {
            return Err("platformio.ini is larger than 512 KiB".into());
        }
        let src = src.strip_prefix('\u{feff}').unwrap_or(src);
        let mut ini = PioIni::default();
        let mut has_key = false;
        for (no, raw) in src.lines().enumerate() {
            let line_no = no + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with(';') || trimmed.starts_with('#') {
                continue;
            }
            let content = strip_inline_comment(raw);
            let content_trim = content.trim();
            if content_trim.is_empty() {
                continue;
            }
            // Continuation line: indented and following a key.
            if raw.starts_with([' ', '\t']) && has_key {
                if let Some((_, entries)) = ini.sections.last_mut()
                    && let Some((_, value)) = entries.last_mut()
                {
                    if !value.is_empty() {
                        value.push('\n');
                    }
                    value.push_str(content_trim);
                }
                continue;
            }
            if let Some(name) = content_trim
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
            {
                let name = name.trim();
                if name.is_empty() {
                    return Err(format!("line {line_no}: empty section name"));
                }
                ini.sections.push((name.to_string(), Vec::new()));
                has_key = false;
                continue;
            }
            let Some((k, v)) = content_trim.split_once('=') else {
                return Err(format!(
                    "line {line_no}: expected `key = value`, found `{content_trim}`"
                ));
            };
            let Some((_, entries)) = ini.sections.last_mut() else {
                return Err(format!(
                    "line {line_no}: `{}` is outside any [section]",
                    k.trim()
                ));
            };
            entries.push((k.trim().to_string(), v.trim().to_string()));
            has_key = true;
        }
        Ok(ini)
    }

    fn raw(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .filter(|(s, _)| s == section)
            .flat_map(|(_, e)| e.iter())
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .next_back()
    }

    /// Names of `[env:NAME]` sections in file order.
    pub fn env_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (s, _) in &self.sections {
            if let Some(n) = s.strip_prefix("env:") {
                let n = n.trim().to_string();
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    }

    pub fn default_envs(&self) -> Vec<String> {
        self.raw("platformio", "default_envs")
            .map(split_list)
            .unwrap_or_default()
    }

    /// Resolved value of `key` for `[env:NAME]`, following the env's own
    /// section, its `extends` chain, then the common `[env]` section.
    pub fn env_value(&self, env: &str, key: &str) -> Result<Option<String>, String> {
        self.env_value_depth(env, key, 0)
    }

    fn env_value_depth(
        &self,
        env: &str,
        key: &str,
        depth: usize,
    ) -> Result<Option<String>, String> {
        if depth > MAX_DEPTH {
            return Err(format!(
                "`{key}` in env:{env}: extends/interpolation too deep (cycle?)"
            ));
        }
        let section = format!("env:{env}");
        let raw = match self.raw(&section, key) {
            Some(v) => Some(v.to_string()),
            None => {
                let mut found = None;
                if key != "extends"
                    && let Some(ext) = self.raw(&section, "extends")
                {
                    for parent in split_list(ext) {
                        let parent_env = parent.strip_prefix("env:").unwrap_or(&parent).to_string();
                        if parent.starts_with("env:")
                            || self.has_section(&format!("env:{parent_env}"))
                        {
                            if let Some(v) = self.env_value_depth(&parent_env, key, depth + 1)? {
                                found = Some(v);
                                break;
                            }
                        } else if let Some(v) = self.raw(&parent, key) {
                            found = Some(v.to_string());
                            break;
                        }
                    }
                }
                found.or_else(|| self.raw("env", key).map(str::to_string))
            }
        };
        match raw {
            Some(v) => self.interpolate(&v, env, depth + 1).map(Some),
            None => Ok(None),
        }
    }

    fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|(s, _)| s == name)
    }

    fn interpolate(&self, value: &str, env: &str, depth: usize) -> Result<String, String> {
        if depth > MAX_DEPTH {
            return Err(format!("interpolation in env:{env} too deep (cycle?)"));
        }
        let mut out = String::with_capacity(value.len());
        let mut rest = value;
        while let Some(start) = rest.find("${") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let Some(end) = after.find('}') else {
                out.push_str(&rest[start..]);
                return Ok(out);
            };
            let reference = &after[..end];
            let replacement = match reference.rsplit_once('.') {
                Some(("this", key)) => self.env_value_depth(env, key, depth + 1)?,
                Some(("sysenv", _)) => None,
                Some((sec, key)) if sec.starts_with("env:") => {
                    self.env_value_depth(&sec[4..], key, depth + 1)?
                }
                Some((sec, key)) => match self.raw(sec, key) {
                    Some(v) => Some(self.interpolate(v, env, depth + 1)?),
                    None => None,
                },
                None => None,
            };
            match replacement {
                Some(r) => out.push_str(&r),
                None => {
                    // Keep unresolved references visible rather than silently dropping them.
                    out.push_str("${");
                    out.push_str(reference);
                    out.push('}');
                }
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    for i in 1..bytes.len() {
        if bytes[i] == b';' && (bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            return &line[..i];
        }
    }
    line
}

/// Split a PlatformIO list value (newline- and/or comma-separated).
pub fn split_list(v: &str) -> Vec<String> {
    v.split(['\n', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Split compiler flags like a POSIX shell would (whitespace, single and
/// double quotes, backslash escapes) without ever invoking a shell.
pub fn split_flags(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut chars = v.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), c) => cur.push(c),
            (Some(_), '"') => quote = None,
            (Some(_), '\\') => match chars.next() {
                Some(n @ ('"' | '\\' | '$' | '`')) => cur.push(n),
                Some(n) => {
                    cur.push('\\');
                    cur.push(n);
                }
                None => cur.push('\\'),
            },
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_token = true;
            }
            (None, '\\') => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
                in_token = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_token {
                    out.push(std::mem::take(&mut cur));
                    in_token = false;
                }
            }
            (None, c) => {
                cur.push(c);
                in_token = true;
            }
        }
    }
    if in_token {
        out.push(cur);
    }
    out
}

fn boardmap() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct File {
            boards: BTreeMap<String, String>,
        }
        toml::from_str::<File>(include_str!("boardmap.toml"))
            .map(|f| f.boards)
            .unwrap_or_default()
    })
}

/// arduino-cli FQBN for a PlatformIO board id, if known.
pub fn fqbn_for_board(board: &str) -> Option<&'static str> {
    boardmap().get(board.trim()).map(String::as_str)
}

/// Outcome of importing a `platformio.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub manifest: Manifest,
    /// Things that could not be translated exactly. Show them to the user.
    pub warnings: Vec<String>,
}

/// Translate a parsed `platformio.ini` into a `lowlvl.toml` manifest.
pub fn translate(ini: &PioIni, project_name: &str) -> Result<Import, String> {
    let mut warnings = Vec::new();
    let mut envs = BTreeMap::new();
    let names = ini.env_names();
    if names.is_empty() {
        return Err("platformio.ini defines no [env:...] sections".into());
    }
    for name in &names {
        let v = |k: &str| ini.env_value(name, k);
        let w = |msg: String| format!("env:{name}: {msg}");
        let mut env = Env::default();
        let safe_name: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        let platform = v("platform")?.unwrap_or_default();
        let framework = v("framework")?.unwrap_or_default();
        let board = v("board")?.unwrap_or_default();

        if platform.trim() == "native" {
            env.kind = EnvKind::Host;
            env.compiler = Some("auto".into());
        } else if split_list(&framework).iter().any(|f| f == "arduino") {
            match fqbn_for_board(&board) {
                Some(fqbn) => env.fqbn = Some(fqbn.to_string()),
                None => {
                    env.kind = EnvKind::Pio;
                    warnings.push(w(format!(
                        "board '{board}' has no known arduino-cli FQBN; this env will be built with PlatformIO (`pio`) until you set `fqbn`"
                    )));
                }
            }
        } else {
            env.kind = EnvKind::Pio;
            warnings.push(w(format!(
                "framework '{framework}' is not Arduino; this env will be built with PlatformIO (`pio`)"
            )));
        }

        if let Some(flags) = v("build_flags")? {
            env.build_flags = split_flags(&flags);
            if env.kind == EnvKind::Host
                && let Some(std) = env
                    .build_flags
                    .iter()
                    .find_map(|f| f.strip_prefix("-std="))
                    .map(str::to_string)
            {
                env.std = Some(std);
            }
        }
        if v("build_src_filter")?.is_some() || v("src_filter")?.is_some() {
            warnings.push(w(
                "build_src_filter is not translated; adjust `sources` manually".into(),
            ));
        }
        if let Some(deps) = v("lib_deps")? {
            for dep in split_list(&deps) {
                match translate_lib_dep(&dep) {
                    Ok((spec, note)) => {
                        if let Some(n) = note {
                            warnings.push(w(n));
                        }
                        env.libraries.push(spec.to_arg());
                    }
                    Err(e) => warnings.push(w(e)),
                }
            }
        }
        env.upload_port = v("upload_port")?;
        if let Some(s) = v("upload_speed")? {
            match s.trim().parse() {
                Ok(n) => env.upload_speed = Some(n),
                Err(_) => warnings.push(w(format!("upload_speed '{s}' is not a number; ignored"))),
            }
        }
        env.programmer = v("upload_protocol")?
            .filter(|p| !matches!(p.as_str(), "serial" | "esptool" | "picotool"));
        if let Some(s) = v("monitor_speed")? {
            match s.trim().parse::<u32>() {
                Ok(n) if (300..=5_000_000).contains(&n) => env.monitor_baud = Some(n),
                _ => warnings.push(w(format!("monitor_speed '{s}' is invalid; ignored"))),
            }
        }
        if let Some(filters) = v("monitor_filters")? {
            for f in split_list(&filters) {
                match f.as_str() {
                    "esp32_exception_decoder" | "esp8266_exception_decoder" => {
                        push_unique(&mut env.monitor_filters, "esp_exception_decoder")
                    }
                    "time" | "hexlify" | "colorize" | "nocontrol" | "log2file" => {
                        push_unique(&mut env.monitor_filters, &f)
                    }
                    "default" | "direct" => {}
                    other => warnings.push(w(format!(
                        "monitor filter '{other}' is not supported; ignored"
                    ))),
                }
            }
        }
        for (section, entries) in &ini.sections {
            if section == &format!("env:{name}") {
                for (k, _) in entries {
                    if k.starts_with("board_build.") || k.starts_with("board_upload.") {
                        warnings.push(w(format!(
                            "`{k}` has no direct equivalent; set board options via `board_options`"
                        )));
                    }
                }
            }
        }
        if safe_name != *name {
            warnings.push(w(format!("renamed to '{safe_name}'")));
        }
        envs.insert(safe_name, env);
    }

    let default_env = ini
        .default_envs()
        .into_iter()
        .find(|d| envs.contains_key(d));
    let manifest = Manifest {
        project: ProjectSection {
            name: project_name.to_string(),
            default_env,
            ..ProjectSection::default()
        },
        env: envs,
    };
    manifest.validate()?;
    Ok(Import { manifest, warnings })
}

fn push_unique(v: &mut Vec<String>, s: &str) {
    if !v.iter().any(|x| x == s) {
        v.push(s.to_string());
    }
}

/// `adafruit/Adafruit BME280 Library@^2.2.2` → `Adafruit BME280 Library@2.2.2`.
fn translate_lib_dep(dep: &str) -> Result<(LibrarySpec, Option<String>), String> {
    let dep = dep.trim();
    if dep.contains("://")
        || dep.starts_with("git@")
        || dep.starts_with("file:")
        || dep.starts_with("symlink:")
    {
        return Err(format!(
            "library '{dep}' is a URL/path; install it manually (arduino-cli lib install --git-url / --zip-path)"
        ));
    }
    let (name_part, version_part) = match dep.split_once('@') {
        Some((n, v)) => (n.trim(), Some(v.trim())),
        None => (dep, None),
    };
    // PlatformIO allows `owner/Name`; arduino-cli uses the bare library name.
    let name = name_part
        .rsplit_once('/')
        .map_or(name_part, |(_, n)| n)
        .trim();
    let mut note = None;
    let version = match version_part {
        None | Some("") => None,
        Some(v) => {
            let stripped = v.trim_start_matches(['^', '~', '=']).trim();
            if stripped.chars().all(|c| c.is_ascii_digit() || c == '.') && !stripped.is_empty() {
                if stripped != v {
                    note = Some(format!(
                        "library '{name}' version range '{v}' pinned to exactly {stripped}"
                    ));
                }
                Some(stripped.to_string())
            } else {
                note = Some(format!(
                    "library '{name}' version spec '{v}' not translatable; using latest"
                ));
                None
            }
        }
    };
    let spec = LibrarySpec::parse(&match &version {
        Some(v) => format!("{name}@{v}"),
        None => name.to_string(),
    })?;
    Ok((spec, note))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
; PlatformIO Project Configuration File
[platformio]
default_envs = xiao

[common]
flags = -DCORE_DEBUG_LEVEL=3

[env]
framework = arduino
monitor_speed = 115200
build_flags = ${common.flags} -Wall  ; shared

[env:base_esp]
platform = espressif32
monitor_filters = esp32_exception_decoder, time

[env:xiao]
extends = env:base_esp
board = seeed_xiao_esp32s3
build_flags =
    ${env.build_flags}
    -DXIAO "-DNAME=\"my node\""
lib_deps =
    adafruit/Adafruit BME280 Library@^2.2.2
    bblanchon/ArduinoJson @ 7.0.4
    https://github.com/me/thing.git

[env:uno]
platform = atmelavr
board = uno
upload_port = /dev/ttyACM0
board_build.f_cpu = 16000000L

[env:native]
platform = native
framework =
build_flags = -std=c++17 -I${this.include}
include = test
"#;

    #[test]
    fn parses_and_resolves() {
        let ini = PioIni::parse(SAMPLE).unwrap();
        assert_eq!(ini.env_names(), vec!["base_esp", "xiao", "uno", "native"]);
        assert_eq!(ini.default_envs(), vec!["xiao"]);
        // inherited from [env] through extends chain
        assert_eq!(
            ini.env_value("xiao", "monitor_speed").unwrap().as_deref(),
            Some("115200")
        );
        assert_eq!(
            ini.env_value("xiao", "platform").unwrap().as_deref(),
            Some("espressif32")
        );
        assert_eq!(
            ini.env_value("uno", "build_flags").unwrap().as_deref(),
            Some("-DCORE_DEBUG_LEVEL=3 -Wall")
        );
        assert_eq!(
            ini.env_value("native", "build_flags").unwrap().as_deref(),
            Some("-std=c++17 -Itest")
        );
    }

    #[test]
    fn translates_to_manifest() {
        let ini = PioIni::parse(SAMPLE).unwrap();
        let imp = translate(&ini, "demo").unwrap();
        let m = &imp.manifest;
        assert_eq!(m.project.default_env.as_deref(), Some("xiao"));
        let xiao = &m.env["xiao"];
        assert_eq!(xiao.fqbn.as_deref(), Some("esp32:esp32:XIAO_ESP32S3"));
        assert_eq!(xiao.monitor_baud, Some(115_200));
        assert_eq!(xiao.monitor_filters, vec!["esp_exception_decoder", "time"]);
        assert_eq!(
            xiao.build_flags,
            vec![
                "-DCORE_DEBUG_LEVEL=3",
                "-Wall",
                "-DXIAO",
                "-DNAME=\"my node\""
            ]
        );
        assert_eq!(
            xiao.libraries,
            vec!["Adafruit BME280 Library@2.2.2", "ArduinoJson@7.0.4"]
        );
        assert_eq!(m.env["uno"].fqbn.as_deref(), Some("arduino:avr:uno"));
        assert_eq!(m.env["uno"].upload_port.as_deref(), Some("/dev/ttyACM0"));
        assert_eq!(m.env["native"].kind, EnvKind::Host);
        assert_eq!(m.env["native"].std.as_deref(), Some("c++17"));
        // base_esp has no board -> delegated to pio with a warning
        assert_eq!(m.env["base_esp"].kind, EnvKind::Pio);
        let joined = imp.warnings.join("\n");
        assert!(joined.contains("URL"), "{joined}");
        assert!(joined.contains("pinned to exactly 2.2.2"));
        assert!(joined.contains("board_build.f_cpu"));
        // round-trips through lowlvl.toml
        assert_eq!(&Manifest::parse(&m.to_toml().unwrap()).unwrap(), m);
    }

    #[test]
    fn cycles_are_errors_not_hangs() {
        let ini = PioIni::parse("[env:a]\nextends = env:b\n[env:b]\nextends = env:a\n").unwrap();
        assert!(ini.env_value("a", "board").is_err());
        let ini = PioIni::parse("[env:a]\nx = ${this.y}\ny = ${this.x}\n").unwrap();
        assert!(ini.env_value("a", "x").is_err());
    }

    #[test]
    fn malformed_files() {
        assert!(PioIni::parse("key = outside").is_err());
        assert!(PioIni::parse("[env:a]\njust words\n").is_err());
        assert!(PioIni::parse("[]\n").is_err());
        assert!(translate(&PioIni::parse("[platformio]\n").unwrap(), "x").is_err());
        let ini = PioIni::parse("[env:a]\nflags = ${sysenv.HOME}/x ${broken\n").unwrap();
        assert_eq!(
            ini.env_value("a", "flags").unwrap().as_deref(),
            Some("${sysenv.HOME}/x ${broken")
        );
    }

    #[test]
    fn flag_splitting() {
        assert_eq!(
            split_flags(r#"-DA=1  '-DB=two words' "-DC=\"q\"""#),
            vec!["-DA=1", "-DB=two words", "-DC=\"q\""]
        );
        assert_eq!(split_flags(""), Vec::<String>::new());
        assert_eq!(split_flags("-D''"), vec!["-D"]);
    }

    #[test]
    fn boardmap_loads_and_is_valid() {
        assert!(boardmap().len() >= 25);
        for (board, fqbn) in boardmap() {
            assert!(super::super::is_valid_fqbn(fqbn), "{board} -> {fqbn}");
        }
    }

    proptest::proptest! {
        #[test]
        fn never_panics(src in "\\PC{0,300}") {
            if let Ok(ini) = PioIni::parse(&src) {
                let _ = translate(&ini, "p");
            }
        }
    }
}
