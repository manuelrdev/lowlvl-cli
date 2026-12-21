// SPDX-License-Identifier: Apache-2.0
//! Typed wrapper around the external `arduino-cli` executable (GPL-3.0).
//!
//! arduino-cli runs as a separate process, using JSON except for the board catalog;
//! no arduino-cli code is linked, vendored or redistributed. JSON parsing is
//! lenient so both the 0.3x and 1.x output shapes work.

use crate::proc::{Output, ProcError, ProcEvent, ToolCommand};
use lowlvl_core::diag::{ArduinoCompileResult, parse_arduino_compile_json};
use lowlvl_core::manifest::{Env, LibrarySpec, is_valid_fqbn};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CliError {
    #[error(transparent)]
    Proc(#[from] ProcError),
    #[error("arduino-cli failed: {0}")]
    Failed(String),
    #[error("could not understand arduino-cli output: {0}")]
    Parse(String),
    #[error("invalid argument: {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoardMatch {
    pub name: String,
    pub fqbn: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetectedPort {
    pub address: String,
    pub label: String,
    pub protocol: String,
    pub vid: Option<String>,
    pub pid: Option<String>,
    pub serial_number: Option<String>,
    pub boards: Vec<BoardMatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledPlatform {
    pub id: String,
    pub installed: String,
    pub latest: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LibraryInfo {
    pub name: String,
    pub version: String,
    pub sentence: String,
}

fn s(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn opt(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
}

fn json(bytes: &[u8]) -> Result<Value, CliError> {
    serde_json::from_slice(bytes).map_err(|e| CliError::Parse(e.to_string()))
}

/// `arduino-cli board list --format json` (1.x: `{"detected_ports":[...]}`, 0.x: `[...]`).
pub fn parse_board_list(bytes: &[u8]) -> Result<Vec<DetectedPort>, CliError> {
    let v = json(bytes)?;
    let items = match &v {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o
            .get("detected_ports")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default(),
        _ => return Err(CliError::Parse("expected array or object".into())),
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let port = item.get("port").or(Some(item))?;
            let address = opt(port.get("address"))?;
            let props = port.get("properties");
            let boards = item
                .get("matching_boards")
                .or_else(|| item.get("boards"))
                .and_then(Value::as_array)
                .map(|bs| {
                    bs.iter()
                        .filter_map(|b| {
                            Some(BoardMatch {
                                name: s(b.get("name")),
                                fqbn: opt(b.get("fqbn"))?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(DetectedPort {
                label: opt(port.get("label")).unwrap_or_else(|| address.clone()),
                address,
                protocol: opt(port.get("protocol")).unwrap_or_else(|| "serial".into()),
                vid: props.and_then(|p| opt(p.get("vid"))),
                pid: props.and_then(|p| opt(p.get("pid"))),
                serial_number: props.and_then(|p| opt(p.get("serialNumber"))),
                boards,
            })
        })
        .collect())
}

/// The last column is the fully qualified board name. Board names can
/// contain whitespace. Ignore headings, notices and malformed rows.
fn board_row(line: &str) -> Option<BoardMatch> {
    let (name, fqbn) = line.trim().rsplit_once(char::is_whitespace)?;
    let name = name.trim_end();
    if name.is_empty() || !is_valid_fqbn(fqbn) {
        return None;
    }
    Some(BoardMatch {
        name: name.into(),
        fqbn: fqbn.into(),
    })
}

/// Compatibility parser for callers with JSON. Skip platform and release
/// metadata during deserialization, even when every row repeats it.
pub fn parse_board_listall(bytes: &[u8]) -> Result<Vec<BoardMatch>, CliError> {
    #[derive(serde::Deserialize)]
    struct Catalog {
        #[serde(default)]
        boards: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        name: Option<String>,
        fqbn: Option<String>,
    }
    let catalog: Catalog =
        serde_json::from_slice(bytes).map_err(|e| CliError::Parse(e.to_string()))?;
    Ok(catalog
        .boards
        .into_iter()
        .filter_map(|r| {
            Some(BoardMatch {
                name: r.name.unwrap_or_default(),
                fqbn: r.fqbn.filter(|v| !v.is_empty())?,
            })
        })
        .collect())
}

/// `arduino-cli core list --format json`.
pub fn parse_core_list(bytes: &[u8]) -> Result<Vec<InstalledPlatform>, CliError> {
    // Discard board definitions, tools and release metadata while reading.
    // A platform may include many historical releases even in a filtered query.
    #[derive(serde::Deserialize)]
    struct Release {
        name: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Platform {
        id: Option<String>,
        name: Option<String>,
        #[serde(alias = "installed")]
        installed_version: Option<String>,
        #[serde(alias = "latest")]
        latest_version: Option<String>,
        #[serde(default)]
        releases: std::collections::BTreeMap<String, Release>,
    }
    #[derive(serde::Deserialize)]
    struct List {
        #[serde(default)]
        platforms: Vec<Platform>,
    }
    let platforms: Vec<Platform> =
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'[') {
            serde_json::from_slice(bytes)
        } else {
            serde_json::from_slice::<List>(bytes).map(|l| l.platforms)
        }
        .map_err(|e| CliError::Parse(e.to_string()))?;
    Ok(platforms
        .into_iter()
        .filter_map(|p| {
            let id = p.id?;
            let installed = p.installed_version.unwrap_or_default();
            let latest = p.latest_version.unwrap_or_default();
            let version = if installed.is_empty() {
                &latest
            } else {
                &installed
            };
            let name = p
                .name
                .or_else(|| p.releases.get(version)?.name.clone())
                .unwrap_or_else(|| id.clone());
            Some(InstalledPlatform {
                id,
                installed,
                latest,
                name,
            })
        })
        .collect())
}

/// `arduino-cli lib list --format json`.
pub fn parse_lib_list(bytes: &[u8]) -> Result<Vec<LibraryInfo>, CliError> {
    let v = json(bytes)?;
    let arr = match &v {
        Value::Array(a) => a.as_slice(),
        Value::Object(o) => o
            .get("installed_libraries")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default(),
        _ => &[],
    };
    Ok(arr
        .iter()
        .filter_map(|e| {
            let lib = e.get("library").unwrap_or(e);
            Some(LibraryInfo {
                name: opt(lib.get("name"))?,
                version: s(lib.get("version")),
                sentence: s(lib.get("sentence")),
            })
        })
        .collect())
}

/// Consume one CLI result at a time. Unknown fields (including release
/// histories) are skipped by serde without allocating a JSON tree.
fn search_rows<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    struct Rows<T>(std::marker::PhantomData<T>);
    impl<'de, T: serde::Deserialize<'de>> serde::de::Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Arduino search results")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < 100 {
                let Some(item) = seq.next_element()? else {
                    return Ok(rows);
                };
                rows.push(item);
            }
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows(std::marker::PhantomData))
}

pub fn parse_lib_search(bytes: &[u8]) -> Result<Vec<LibraryInfo>, CliError> {
    #[derive(serde::Deserialize)]
    struct Results {
        #[serde(default, deserialize_with = "search_rows")]
        libraries: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        name: String,
        latest: Option<Latest>,
        #[serde(default)]
        releases: std::collections::BTreeMap<String, serde::de::IgnoredAny>,
    }
    #[derive(Default, serde::Deserialize)]
    struct Latest {
        version: Option<String>,
        sentence: Option<String>,
        author: Option<String>,
        repository: Option<String>,
        #[serde(default)]
        architectures: Vec<String>,
    }
    let rows: Results =
        serde_json::from_slice(bytes).map_err(|e| CliError::Parse(e.to_string()))?;
    Ok(rows
        .libraries
        .into_iter()
        .map(|row| {
            let latest = row.latest.unwrap_or_default();
            LibraryInfo {
                name: row.name,
                version: latest.version.unwrap_or_default(),
                sentence: {
                    let mut text = latest.sentence.unwrap_or_default();
                    if let Some(author) = latest.author {
                        text.push_str(&format!("\nAuthor  {author}"));
                    }
                    if let Some(repo) = latest.repository {
                        text.push_str(&format!("\n{repo}"));
                    }
                    if !latest.architectures.is_empty() {
                        text.push_str(&format!(
                            "\nArchitectures  {}",
                            latest.architectures.join(", ")
                        ));
                    }
                    if !row.releases.is_empty() {
                        text.push_str(&format!(
                            "\nVersions  {}",
                            row.releases
                                .keys()
                                .take(12)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    text
                },
            }
        })
        .collect())
}

#[cfg(test)]
#[test]
fn search_is_bounded() {
    let row = r#"{"name":"sensor","releases":{"old":{"unused":"payload"}}}"#;
    let data = format!(r#"{{"libraries":[{}]}}"#, vec![row; 7001].join(","));
    assert_eq!(parse_lib_search(data.as_bytes()).unwrap().len(), 100);
    assert!(sanitize_query("  ").is_err());
}

/// `arduino-cli version --format json` → `1.1.1`.
pub fn parse_version(bytes: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    opt(v.get("VersionString")).or_else(|| opt(v.get("version_string")))
}

/// Build options for `compile`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompileRequest {
    pub sketch_dir: PathBuf,
    pub fqbn: String,
    pub build_flags: Vec<String>,
    pub build_path: Option<PathBuf>,
    pub export_binaries: bool,
    pub only_compilation_database: bool,
    pub optimize_for_debug: bool,
}

impl CompileRequest {
    /// From a manifest env: FQBN with board options appended, plus build flags.
    pub fn from_env(sketch_dir: &Path, env: &Env) -> Result<Self, CliError> {
        let base = env
            .fqbn
            .clone()
            .ok_or_else(|| CliError::Invalid("environment has no fqbn".into()))?;
        let fqbn = if env.board_options.is_empty() {
            base
        } else {
            let opts: Vec<String> = env
                .board_options
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            let sep = if base.matches(':').count() >= 3 {
                ","
            } else {
                ":"
            };
            format!("{base}{sep}{}", opts.join(","))
        };
        Ok(Self {
            sketch_dir: sketch_dir.to_path_buf(),
            fqbn,
            build_flags: env.build_flags.clone(),
            ..Default::default()
        })
    }

    pub fn args(&self) -> Result<Vec<String>, CliError> {
        if !is_valid_fqbn(&self.fqbn) {
            return Err(CliError::Invalid(format!("invalid FQBN '{}'", self.fqbn)));
        }
        let mut a: Vec<String> = vec![
            "compile".into(),
            "--fqbn".into(),
            self.fqbn.clone(),
            "--format".into(),
            "json".into(),
        ];
        if !self.build_flags.is_empty() {
            let joined = join_flags(&self.build_flags);
            for prop in ["compiler.c.extra_flags", "compiler.cpp.extra_flags"] {
                a.push("--build-property".into());
                a.push(format!("{prop}={joined}"));
            }
        }
        if let Some(p) = &self.build_path {
            a.push("--build-path".into());
            a.push(p.to_string_lossy().into_owned());
        }
        if self.export_binaries {
            a.push("--export-binaries".into());
        }
        if self.only_compilation_database {
            a.push("--only-compilation-database".into());
        }
        if self.optimize_for_debug {
            a.push("--optimize-for-debug".into());
        }
        a.push("--".into());
        a.push(self.sketch_dir.to_string_lossy().into_owned());
        Ok(a)
    }
}

/// Join flags for an arduino-cli build property, quoting ones with spaces.
fn join_flags(flags: &[String]) -> String {
    flags
        .iter()
        .map(|f| {
            if f.contains([' ', '\t']) {
                format!("\"{}\"", f.replace('"', "\\\""))
            } else {
                f.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UploadRequest {
    pub sketch_dir: PathBuf,
    pub fqbn: String,
    pub port: String,
    pub programmer: Option<String>,
    pub input_dir: Option<PathBuf>,
}

impl UploadRequest {
    pub fn args(&self) -> Result<Vec<String>, CliError> {
        if !is_valid_fqbn(&self.fqbn) {
            return Err(CliError::Invalid(format!("invalid FQBN '{}'", self.fqbn)));
        }
        if self.port.is_empty()
            || self.port.starts_with('-')
            || self.port.chars().any(char::is_control)
        {
            return Err(CliError::Invalid(format!("invalid port '{}'", self.port)));
        }
        let mut a: Vec<String> = vec![
            "upload".into(),
            "--fqbn".into(),
            self.fqbn.clone(),
            "--port".into(),
            self.port.clone(),
        ];
        if let Some(p) = &self.programmer {
            if p.starts_with('-') || p.is_empty() {
                return Err(CliError::Invalid(format!("invalid programmer '{p}'")));
            }
            a.push("--programmer".into());
            a.push(p.clone());
        }
        if let Some(d) = &self.input_dir {
            a.push("--input-dir".into());
            a.push(d.to_string_lossy().into_owned());
        }
        a.push("--format".into());
        a.push("json".into());
        a.push("--".into());
        a.push(self.sketch_dir.to_string_lossy().into_owned());
        Ok(a)
    }
}

/// Handle to the detected `arduino-cli`.
#[derive(Debug, Clone)]
pub struct ArduinoCli {
    exe: PathBuf,
}

const QUICK: Duration = Duration::from_secs(20);
const NETWORK: Duration = Duration::from_secs(600);
const BUILD: Duration = Duration::from_secs(1800);

impl ArduinoCli {
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        Self { exe: exe.into() }
    }

    pub fn exe(&self) -> &Path {
        &self.exe
    }

    fn cmd(&self) -> ToolCommand {
        self.configured_cmd(false)
    }
    fn configured_cmd(&self, refresh: bool) -> ToolCommand {
        // Keep arduino-cli from prompting or checking for its own updates.
        let mut c = ToolCommand::new(&self.exe).env("ARDUINO_UPDATER_ENABLE_NOTIFICATION", "false");
        for (k, v) in crate::portable::arduino_env(&|k| std::env::var_os(k).is_some(), refresh) {
            c = c.env(k, v);
        }
        c
    }

    async fn json_cmd(&self, args: &[&str], timeout: Duration) -> Result<Output, CliError> {
        let out = self
            .configured_cmd(args.starts_with(&["core", "update-index"]))
            .args(args)
            .timeout(timeout)
            .run()
            .await?;
        if !out.success() {
            let msg = error_message(&out);
            return Err(CliError::Failed(msg));
        }
        Ok(out)
    }

    pub async fn version(&self) -> Result<String, CliError> {
        let out = self
            .json_cmd(&["version", "--format", "json"], QUICK)
            .await?;
        parse_version(&out.stdout).ok_or_else(|| CliError::Parse("missing VersionString".into()))
    }

    pub async fn board_list(&self) -> Result<Vec<DetectedPort>, CliError> {
        let out = self
            .json_cmd(&["board", "list", "--format", "json"], QUICK)
            .await?;
        parse_board_list(&out.stdout)
    }

    pub async fn board_listall(&self) -> Result<Vec<BoardMatch>, CliError> {
        // JSON repeats the entire platform release per board. Consume the
        // two-column text from ToolCommand's bounded BufReader pumps instead.
        let command = self
            .cmd()
            .args(["board", "listall", "--no-color"])
            .timeout(QUICK);
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut boards = Vec::new();
        let mut error = String::new();
        let mut remaining = 2 * 1024 * 1024usize;
        let mut too_large = false;
        let consume = async {
            while let Some(event) = rx.recv().await {
                match event {
                    ProcEvent::Stdout(line) => {
                        if let Some(board) = board_row(&line) {
                            let cost = board.name.len()
                                + board.fqbn.len()
                                + std::mem::size_of::<BoardMatch>();
                            if cost > remaining || boards.len() >= 16_384 {
                                too_large = true;
                                continue;
                            }
                            remaining -= cost;
                            boards.push(board);
                        }
                    }
                    ProcEvent::Stderr(line) if error.is_empty() => {
                        error = line.chars().take(512).collect()
                    }
                    _ => {}
                }
            }
        };
        let (status, ()) = tokio::join!(command.stream(tx), consume);
        if status? != Some(0) {
            return Err(CliError::Failed(if error.is_empty() {
                "board listall failed".into()
            } else {
                error
            }));
        }
        if too_large {
            return Err(CliError::Parse(
                "board catalog exceeds the 2 MiB / 16384 board limit".into(),
            ));
        }
        if boards.is_empty() && !error.is_empty() {
            return Err(CliError::Failed(error));
        }
        Ok(boards)
    }

    pub async fn core_list(&self) -> Result<Vec<InstalledPlatform>, CliError> {
        let out = self
            .json_cmd(&["core", "list", "--format", "json"], QUICK)
            .await?;
        parse_core_list(&out.stdout)
    }

    pub async fn lib_list(&self) -> Result<Vec<LibraryInfo>, CliError> {
        let out = self
            .json_cmd(&["lib", "list", "--format", "json"], QUICK)
            .await?;
        parse_lib_list(&out.stdout)
    }

    async fn filtered_search(&self, cmd: crate::proc::ToolCommand) -> Result<Output, CliError> {
        // Cap both pipes while still draining them. Never parse a partial document.
        const MAX_SEARCH: usize = 4 * 1024 * 1024;
        let out = cmd.timeout(NETWORK).run_limited(MAX_SEARCH).await?;
        if out.stdout.len() == MAX_SEARCH {
            return Err(CliError::Failed(
                "Too many results. Use a more specific search.".into(),
            ));
        }
        if !out.success() {
            return Err(CliError::Failed(error_message(&out)));
        }
        Ok(out)
    }
    pub async fn lib_search(&self, query: &str) -> Result<Vec<LibraryInfo>, CliError> {
        let q = sanitize_query(query)?;
        let out = self
            .filtered_search(
                self.cmd()
                    .args(["lib", "search", "--format", "json", "--", &q]),
            )
            .await?;
        parse_lib_search(&out.stdout)
    }

    pub async fn update_index(&self) -> Result<(), CliError> {
        self.json_cmd(&["core", "update-index"], NETWORK).await?;
        self.json_cmd(&["lib", "update-index"], NETWORK)
            .await
            .map(|_| ())
    }

    /// Install a platform such as `esp32:esp32` or `esp32:esp32@3.0.7`.
    pub async fn core_install(&self, platform: &str) -> Result<(), CliError> {
        let ok = !platform.starts_with('-')
            && platform
                .split_once(':')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            && platform
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.' | '@'));
        if !ok {
            return Err(CliError::Invalid(format!(
                "invalid platform id '{platform}'"
            )));
        }
        self.json_cmd(&["core", "install", "--", platform], NETWORK)
            .await
            .map(|_| ())
    }

    pub async fn lib_install(&self, lib: &LibrarySpec) -> Result<(), CliError> {
        self.json_cmd(&["lib", "install", "--", &lib.to_arg()], NETWORK)
            .await
            .map(|_| ())
    }

    /// Compile. Non-zero exit is *not* an error: diagnostics are in the result.
    pub async fn compile(&self, req: &CompileRequest) -> Result<ArduinoCompileResult, CliError> {
        self.compile_with_libraries(req, Path::new("")).await
    }
    pub async fn compile_with_libraries(
        &self,
        req: &CompileRequest,
        libraries: &Path,
    ) -> Result<ArduinoCompileResult, CliError> {
        let mut args = req.args()?;
        if libraries.is_dir() {
            args.splice(
                1..1,
                [
                    "--libraries".into(),
                    libraries.to_string_lossy().into_owned(),
                ],
            );
        }
        let out = self.cmd().args(args).timeout(BUILD).run().await?;
        let mut res = parse_arduino_compile_json(&out.stdout);
        if !out.success() {
            res.success = false;
            if res.error.is_none() && !out.stderr.is_empty() {
                res.error = Some(out.stderr_lossy().trim().to_string());
            }
        }
        Ok(res)
    }

    pub async fn upload(&self, req: &UploadRequest) -> Result<Output, CliError> {
        Ok(self.cmd().args(req.args()?).timeout(BUILD).run().await?)
    }
}

/// One-click Boards Manager presets (platform id + extra index URL).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardPreset {
    pub label: &'static str,
    pub platform: &'static str,
    pub index_url: Option<&'static str>,
    pub example_fqbn: &'static str,
}

pub const BOARD_PRESETS: &[BoardPreset] = &[
    BoardPreset {
        label: "Arduino AVR (Uno, Nano, Mega)",
        platform: "arduino:avr",
        index_url: None,
        example_fqbn: "arduino:avr:uno",
    },
    BoardPreset {
        label: "Arduino Uno R4 Minima / WiFi",
        platform: "arduino:renesas_uno",
        index_url: None,
        example_fqbn: "arduino:renesas_uno:minima",
    },
    BoardPreset {
        label: "Espressif ESP32 (incl. Seeed XIAO ESP32-C3/S3/C6)",
        platform: "esp32:esp32",
        index_url: Some("https://espressif.github.io/arduino-esp32/package_esp32_index.json"),
        example_fqbn: "esp32:esp32:XIAO_ESP32S3",
    },
    BoardPreset {
        label: "Espressif ESP8266",
        platform: "esp8266:esp8266",
        index_url: Some("https://arduino.esp8266.com/stable/package_esp8266com_index.json"),
        example_fqbn: "esp8266:esp8266:nodemcuv2",
    },
    BoardPreset {
        label: "Seeed Studio XIAO nRF52840 / Sense",
        platform: "Seeeduino:nrf52",
        index_url: Some(crate::portable::INDEXES[0]),
        example_fqbn: "Seeeduino:nrf52:xiaonRF52840",
    },
    BoardPreset {
        label: "Seeed Studio XIAO SAMD21",
        platform: "Seeeduino:samd",
        index_url: Some(
            "https://files.seeedstudio.com/arduino/package_seeeduino_boards_index.json",
        ),
        example_fqbn: "Seeeduino:samd:seeed_XIAO_m0",
    },
    BoardPreset {
        label: "Raspberry Pi Pico / RP2040 (Philhower)",
        platform: "rp2040:rp2040",
        index_url: Some(
            "https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json",
        ),
        example_fqbn: "rp2040:rp2040:rpipico",
    },
    BoardPreset {
        label: "STM32 (STM32duino)",
        platform: "STMicroelectronics:stm32",
        index_url: Some(
            "https://github.com/stm32duino/BoardManagerFiles/raw/main/package_stmicroelectronics_index.json",
        ),
        example_fqbn: "STMicroelectronics:stm32:GenF1",
    },
    BoardPreset {
        label: "Teensy (PJRC)",
        platform: "teensy:avr",
        index_url: Some("https://www.pjrc.com/teensy/package_teensy_index.json"),
        example_fqbn: "teensy:avr:teensy41",
    },
];

impl ArduinoCli {
    /// Search platforms (needs an up-to-date index).
    pub async fn core_search(
        &self,
        query: &str,
        urls: &[&str],
    ) -> Result<Vec<InstalledPlatform>, CliError> {
        let q = sanitize_query(query)?;
        let mut args: Vec<String> = vec![
            "core".into(),
            "search".into(),
            "--format".into(),
            "json".into(),
        ];
        push_urls(&mut args, urls);
        args.push("--".into());
        args.push(q);
        let out = self.filtered_search(self.cmd().args(&args)).await?;
        parse_core_list(&out.stdout)
    }

    /// Install a preset: update the index (with its extra URL) then install.
    pub async fn install_preset(&self, preset: &BoardPreset) -> Result<(), CliError> {
        self.install_platform(preset.platform, preset.index_url)
            .await
    }

    /// Update the index (with an optional extra URL) then install a platform.
    pub async fn install_platform(
        &self,
        platform: &str,
        index_url: Option<&str>,
    ) -> Result<(), CliError> {
        for cmd in self.platform_commands(platform, index_url)? {
            let out = cmd.run().await?;
            if !out.success() {
                return Err(CliError::Failed(error_message(&out)));
            }
        }
        Ok(())
    }
    pub fn library_command(&self, spec: &LibrarySpec) -> ToolCommand {
        self.cmd()
            .args(["lib", "install", "--", &spec.to_arg()])
            .timeout(NETWORK)
    }
    pub fn platform_commands(
        &self,
        platform: &str,
        index_url: Option<&str>,
    ) -> Result<Vec<ToolCommand>, CliError> {
        let ok = !platform.starts_with('-')
            && platform
                .split_once(':')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
            && platform
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.' | '@'));
        if !ok {
            return Err(CliError::Invalid(format!(
                "invalid platform id '{platform}'"
            )));
        }
        let urls: Vec<&str> = index_url.into_iter().collect();
        let mut upd: Vec<String> = vec!["core".into(), "update-index".into()];
        push_urls(&mut upd, &urls);
        let mut inst: Vec<String> = vec!["core".into(), "install".into()];
        push_urls(&mut inst, &urls);
        inst.push("--".into());
        inst.push(platform.into());
        Ok(vec![
            self.cmd().args(&upd).timeout(NETWORK),
            self.cmd().args(&inst).timeout(NETWORK),
        ])
    }
    /// `arduino-cli cache clean`: deletes downloaded installer archives
    /// (`staging/`). Run after every core or library install so archives
    /// never pile up; arduino-cli keeps them forever otherwise.
    pub fn cache_clean_command(&self) -> ToolCommand {
        self.cmd().args(["cache", "clean"]).timeout(QUICK)
    }
    /// Reinstall a platform whose chip SDKs or compilers were pruned:
    /// uninstall, then install the same version again.
    pub fn restore_commands(&self, platform: &str) -> Result<Vec<ToolCommand>, CliError> {
        let id = platform.split('@').next().unwrap_or(platform);
        let mut v = vec![
            self.cmd()
                .args(["core", "uninstall", "--", id])
                .timeout(QUICK),
        ];
        let url = crate::boards::index_url_for(id);
        v.extend(self.platform_commands(platform, url)?);
        v.push(self.cache_clean_command());
        Ok(v)
    }
    /// `arduino-cli board details` as readable text.
    pub async fn board_details(&self, fqbn: &str, programmers: bool) -> Result<String, CliError> {
        if !is_valid_fqbn(fqbn) {
            return Err(CliError::Invalid(format!("invalid FQBN '{fqbn}'")));
        }
        let mut args = vec!["board", "details", "-b", fqbn];
        if programmers {
            args.push("--list-programmers");
        }
        let out = self.json_cmd(&args, QUICK).await?;
        Ok(out.stdout_lossy())
    }

    /// Command for `arduino-cli burn-bootloader` (run streamed by the caller).
    pub fn burn_bootloader_cmd(
        &self,
        fqbn: &str,
        port: &str,
        programmer: &str,
    ) -> Result<ToolCommand, CliError> {
        check_args(fqbn, port)?;
        if programmer.is_empty() || programmer.starts_with('-') {
            return Err(CliError::Invalid(format!(
                "invalid programmer '{programmer}'"
            )));
        }
        Ok(self
            .cmd()
            .args([
                "burn-bootloader",
                "-b",
                fqbn,
                "-p",
                port,
                "-P",
                programmer,
                "-v",
            ])
            .timeout(BUILD))
    }

    /// Arguments for an interactive `arduino-cli debug` session.
    pub fn debug_args(
        &self,
        fqbn: &str,
        port: &str,
        sketch: &Path,
        build: &Path,
    ) -> Result<Vec<String>, CliError> {
        check_args(fqbn, port)?;
        Ok(vec![
            "debug".into(),
            "-b".into(),
            fqbn.into(),
            "-p".into(),
            port.into(),
            "--input-dir".into(),
            build.to_string_lossy().into_owned(),
            "--".into(),
            sketch.to_string_lossy().into_owned(),
        ])
    }

    /// Generate `compile_commands.json` in `build_path` without compiling.
    pub async fn compilation_database(
        &self,
        sketch: &Path,
        fqbn: &str,
        build_path: &Path,
    ) -> Result<PathBuf, CliError> {
        let req = CompileRequest {
            sketch_dir: sketch.to_path_buf(),
            fqbn: fqbn.to_string(),
            build_path: Some(build_path.to_path_buf()),
            only_compilation_database: true,
            ..Default::default()
        };
        let out = self.cmd().args(req.args()?).timeout(BUILD).run().await?;
        let db = build_path.join("compile_commands.json");
        if db.is_file() {
            Ok(db)
        } else {
            Err(CliError::Failed(error_message(&out)))
        }
    }

    /// Streaming compile (text mode, `-v` optional) for the Output window.
    pub fn command(&self) -> ToolCommand {
        self.cmd()
    }
}

fn push_urls(args: &mut Vec<String>, urls: &[&str]) {
    if !urls.is_empty() {
        args.push("--additional-urls".into());
        args.push(urls.join(","));
    }
}

fn check_args(fqbn: &str, port: &str) -> Result<(), CliError> {
    if !is_valid_fqbn(fqbn) {
        return Err(CliError::Invalid(format!("invalid FQBN '{fqbn}'")));
    }
    if port.is_empty() || port.starts_with('-') || port.chars().any(char::is_control) {
        return Err(CliError::Invalid(format!("invalid port '{port}'")));
    }
    Ok(())
}

fn sanitize_query(q: &str) -> Result<String, CliError> {
    let q = q.trim();
    if q.is_empty() || q.len() > 128 || q.chars().any(char::is_control) {
        return Err(CliError::Invalid(
            "search text must be 1-128 printable characters".into(),
        ));
    }
    Ok(q.to_string())
}

/// Best human-readable error from a failed arduino-cli run.
fn error_message(out: &Output) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(&out.stdout)
        && let Some(e) = opt(v.get("error"))
    {
        return e;
    }
    let err = out.stderr_lossy();
    let err = err.trim();
    if !err.is_empty() {
        return err.chars().take(2000).collect();
    }
    format!("exit code {:?}", out.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_list_v1_and_v0() {
        let v1 = br#"{"detected_ports":[{"matching_boards":[{"name":"Arduino Uno","fqbn":"arduino:avr:uno"}],"port":{"address":"/dev/ttyACM0","label":"/dev/ttyACM0","protocol":"serial","protocol_label":"Serial Port (USB)","properties":{"pid":"0x0043","vid":"0x2341","serialNumber":"8573"},"hardware_id":"8573"}},{"port":{"address":"/dev/ttyS0","protocol":"serial"}}]}"#;
        let ports = parse_board_list(v1).unwrap();
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[0].boards[0].fqbn, "arduino:avr:uno");
        assert_eq!(ports[0].vid.as_deref(), Some("0x2341"));
        assert_eq!(ports[1].label, "/dev/ttyS0");
        assert!(ports[1].boards.is_empty());

        let v0 = br#"[{"port":{"address":"COM3","label":"COM3","protocol":"serial"},"matching_boards":[{"name":"ESP32 Dev","fqbn":"esp32:esp32:esp32"}]}]"#;
        let ports = parse_board_list(v0).unwrap();
        assert_eq!(ports[0].address, "COM3");
        assert_eq!(parse_board_list(b"{}").unwrap().len(), 0);
        assert!(parse_board_list(b"not json").is_err());
    }

    #[test]
    fn core_and_lib_lists() {
        let cores = parse_core_list(br#"{"platforms":[{"id":"arduino:avr","installed_version":"1.8.6","latest_version":"1.8.6","releases":{"1.8.6":{"name":"Arduino AVR Boards"}}}]}"#).unwrap();
        assert_eq!(cores[0].name, "Arduino AVR Boards");
        let old = parse_core_list(
            br#"[{"id":"esp32:esp32","installed":"2.0.0","latest":"2.0.1","name":"esp32"}]"#,
        )
        .unwrap();
        assert_eq!(old[0].latest, "2.0.1");
        let libs = parse_lib_list(br#"{"installed_libraries":[{"library":{"name":"Servo","version":"1.2.1","sentence":"Control servos"}}]}"#).unwrap();
        assert_eq!(libs[0].name, "Servo");
        let found = parse_lib_search(br#"{"libraries":[{"name":"ArduinoJson","latest":{"version":"7.0.4","sentence":"JSON"}}]}"#).unwrap();
        assert_eq!(found[0].version, "7.0.4");
        assert_eq!(
            parse_version(br#"{"Application":"arduino-cli","VersionString":"1.1.1"}"#).as_deref(),
            Some("1.1.1")
        );
        let all = parse_board_listall(
            br#"{"boards":[{"name":"Arduino Uno","fqbn":"arduino:avr:uno"},{"name":"x"}]}"#,
        )
        .unwrap();
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn board_table_skips_headers_and_preserves_names() {
        for line in [
            "",
            "Board Name  FQBN",
            "warning: tool missing",
            "name  core:missing",
        ] {
            assert_eq!(board_row(line), None);
        }
        let b = board_row("  ESP32‑S3  Dev Module  \tesp32:esp32:esp32s3\r").unwrap();
        assert_eq!(b.name, "ESP32‑S3  Dev Module");
        assert_eq!(b.fqbn, "esp32:esp32:esp32s3");
        let catalog=br#"{"boards":[{"name":"Uno","fqbn":"arduino:avr:uno","platform":{"release":{"history":[1,2,3]}}}]}"#;
        assert_eq!(
            parse_board_listall(catalog).unwrap(),
            vec![board_row("Uno arduino:avr:uno").unwrap()]
        );
    }

    #[test]
    fn compile_args() {
        let mut env = Env {
            fqbn: Some("esp32:esp32:XIAO_ESP32S3".into()),
            ..Default::default()
        };
        env.board_options.insert("PSRAM".into(), "opi".into());
        env.build_flags = vec!["-DDEBUG=1".into(), "-DNAME=my node".into()];
        let req = CompileRequest::from_env(Path::new("/s/blink"), &env).unwrap();
        assert_eq!(req.fqbn, "esp32:esp32:XIAO_ESP32S3:PSRAM=opi");
        let args = req.args().unwrap();
        assert_eq!(
            &args[..5],
            [
                "compile",
                "--fqbn",
                "esp32:esp32:XIAO_ESP32S3:PSRAM=opi",
                "--format",
                "json"
            ]
        );
        assert!(
            args.contains(&"compiler.cpp.extra_flags=-DDEBUG=1 \"-DNAME=my node\"".to_string())
        );
        assert_eq!(args[args.len() - 2], "--");

        let bad = CompileRequest {
            fqbn: "uno; rm -rf /".into(),
            ..Default::default()
        };
        assert!(bad.args().is_err());
    }

    #[test]
    fn upload_args_validate_port() {
        let ok = UploadRequest {
            sketch_dir: "/s".into(),
            fqbn: "arduino:avr:uno".into(),
            port: "/dev/ttyACM0".into(),
            ..Default::default()
        };
        assert!(ok.args().unwrap().contains(&"/dev/ttyACM0".to_string()));
        let bad = UploadRequest {
            port: "--help".into(),
            ..ok.clone()
        };
        assert!(bad.args().is_err());
        let bad = UploadRequest {
            programmer: Some("-x".into()),
            ..ok
        };
        assert!(bad.args().is_err());
    }
}
