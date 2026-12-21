// SPDX-License-Identifier: Apache-2.0
//! Update checks for a connected board: its Arduino core / SDK and, where
//! `arduino-fwuploader` supports it, its Wi-Fi/BLE module firmware.
//!
//! Nothing here touches the board. Checks only read arduino-cli's package
//! index and arduino-fwuploader's firmware list; a board is never reset or put
//! into bootloader mode to read a version. The module firmware currently on a
//! board cannot be read without flashing a checker sketch, so the version
//! shown is the one lowlvl-cli last flashed (or "unknown"). Updating is a
//! separate, user-confirmed step.

use crate::arduino_cli::{ArduinoCli, BOARD_PRESETS, CliError, DetectedPort, InstalledPlatform};
use crate::proc::ToolCommand;
use crate::updater::{is_newer, now_secs};
use lowlvl_core::manifest::is_valid_fqbn;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A board recognised from its USB VID:PID alone, for when arduino-cli
/// cannot name it (its core is not installed yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownBoard {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub platform: &'static str,
    pub fqbn: Option<&'static str>,
}

const fn kb(
    vid: u16,
    pid: u16,
    name: &'static str,
    platform: &'static str,
    fqbn: Option<&'static str>,
) -> KnownBoard {
    KnownBoard {
        vid,
        pid,
        name,
        platform,
        fqbn,
    }
}

/// Boards with their own USB IDs. Boards behind a generic USB-serial bridge
/// (CH340, CP210x, FTDI: most ESP32/ESP8266 dev kits and Uno clones) cannot
/// be told apart this way; for those the open project's FQBN is used.
pub const KNOWN_BOARDS: &[KnownBoard] = &[
    // Arduino official
    kb(
        0x2341,
        0x0043,
        "Arduino UNO R3",
        "arduino:avr",
        Some("arduino:avr:uno"),
    ),
    kb(
        0x2341,
        0x0001,
        "Arduino UNO",
        "arduino:avr",
        Some("arduino:avr:uno"),
    ),
    kb(
        0x2341,
        0x0042,
        "Arduino Mega 2560",
        "arduino:avr",
        Some("arduino:avr:mega"),
    ),
    kb(
        0x2341,
        0x0010,
        "Arduino Mega 2560",
        "arduino:avr",
        Some("arduino:avr:mega"),
    ),
    kb(
        0x2341,
        0x8036,
        "Arduino Leonardo",
        "arduino:avr",
        Some("arduino:avr:leonardo"),
    ),
    kb(
        0x2341,
        0x0058,
        "Arduino Nano Every",
        "arduino:megaavr",
        Some("arduino:megaavr:nona4809"),
    ),
    kb(
        0x2341,
        0x0069,
        "Arduino UNO R4 Minima",
        "arduino:renesas_uno",
        Some("arduino:renesas_uno:minima"),
    ),
    kb(
        0x2341,
        0x1002,
        "Arduino UNO R4 WiFi",
        "arduino:renesas_uno",
        Some("arduino:renesas_uno:unor4wifi"),
    ),
    kb(
        0x2341,
        0x0070,
        "Arduino Nano ESP32",
        "arduino:esp32",
        Some("arduino:esp32:nano_nora"),
    ),
    kb(
        0x2341,
        0x005E,
        "Arduino Nano RP2040 Connect",
        "arduino:mbed_nano",
        Some("arduino:mbed_nano:nanorp2040connect"),
    ),
    kb(
        0x2341,
        0x805A,
        "Arduino Nano 33 BLE",
        "arduino:mbed_nano",
        Some("arduino:mbed_nano:nano33ble"),
    ),
    kb(
        0x2341,
        0x8057,
        "Arduino Nano 33 IoT",
        "arduino:samd",
        Some("arduino:samd:nano_33_iot"),
    ),
    kb(
        0x2341,
        0x8054,
        "Arduino MKR WiFi 1010",
        "arduino:samd",
        Some("arduino:samd:mkrwifi1010"),
    ),
    kb(
        0x2341,
        0x804E,
        "Arduino MKR1000",
        "arduino:samd",
        Some("arduino:samd:mkr1000"),
    ),
    kb(
        0x2341,
        0x804D,
        "Arduino Zero",
        "arduino:samd",
        Some("arduino:samd:arduino_zero_native"),
    ),
    kb(
        0x2341,
        0x0266,
        "Arduino Giga R1 WiFi",
        "arduino:mbed_giga",
        Some("arduino:mbed_giga:giga"),
    ),
    kb(
        0x2341,
        0x025B,
        "Arduino Portenta H7",
        "arduino:mbed_portenta",
        Some("arduino:mbed_portenta:envie_m7"),
    ),
    // Espressif native USB (also Seeed XIAO ESP32-C3/S3/C6)
    kb(
        0x303A,
        0x1001,
        "ESP32-S3/C3/C6/H2 board",
        "esp32:esp32",
        None,
    ),
    kb(0x303A, 0x0002, "ESP32-S2 board", "esp32:esp32", None),
    // Seeed Studio XIAO
    kb(
        0x2886,
        0x0046,
        "XIAO-ESP32-C3",
        "esp32:esp32",
        Some("esp32:esp32:XIAO_ESP32C3"),
    ),
    kb(
        0x2886,
        0x0048,
        "XIAO-ESP32-C6",
        "esp32:esp32",
        Some("esp32:esp32:XIAO_ESP32C6"),
    ),
    kb(
        0x2886,
        0x0056,
        "XIAO-ESP32-S3",
        "esp32:esp32",
        Some("esp32:esp32:XIAO_ESP32S3"),
    ),
    kb(
        0x2886,
        0x8056,
        "XIAO-ESP32-S3",
        "esp32:esp32",
        Some("esp32:esp32:XIAO_ESP32S3"),
    ),
    kb(
        0x2886,
        0x802F,
        "Seeed XIAO SAMD21",
        "Seeeduino:samd",
        Some("Seeeduino:samd:seeed_XIAO_m0"),
    ),
    kb(
        0x2886,
        0x8045,
        "Seeed XIAO nRF52840",
        "Seeeduino:mbed",
        Some("Seeeduino:mbed:xiaonRF52840"),
    ),
    kb(
        0x2886,
        0x8044,
        "Seeed XIAO nRF52840 Sense",
        "Seeeduino:mbed",
        Some("Seeeduino:mbed:xiaonRF52840Sense"),
    ),
    // Raspberry Pi RP2040 / RP2350 (Earle Philhower core; also XIAO RP2040)
    kb(
        0x2E8A,
        0x000A,
        "RP2040 board (Pico, XIAO RP2040…)",
        "rp2040:rp2040",
        None,
    ),
    kb(
        0x2E8A,
        0x000F,
        "RP2350 board (Pico 2…)",
        "rp2040:rp2040",
        None,
    ),
    // STM32duino
    kb(
        0x0483,
        0x5740,
        "STM32 board (USB CDC)",
        "STMicroelectronics:stm32",
        None,
    ),
    kb(
        0x0483,
        0x374B,
        "STM32 Nucleo (ST-LINK)",
        "STMicroelectronics:stm32",
        None,
    ),
    kb(
        0x0483,
        0x374E,
        "STM32 Nucleo (ST-LINK)",
        "STMicroelectronics:stm32",
        None,
    ),
    kb(
        0x0483,
        0x3752,
        "STM32 Nucleo (ST-LINK)",
        "STMicroelectronics:stm32",
        None,
    ),
    // PJRC
    kb(0x16C0, 0x0483, "Teensy", "teensy:avr", None),
];

pub fn identify_usb(vid: u16, pid: u16) -> Option<&'static KnownBoard> {
    KNOWN_BOARDS.iter().find(|b| b.vid == vid && b.pid == pid)
}

/// `vendor:arch` of an FQBN.
pub fn platform_of(fqbn: &str) -> Option<String> {
    let mut it = fqbn.split(':');
    let (v, a) = (it.next()?, it.next()?);
    (!v.is_empty() && !a.is_empty()).then(|| format!("{v}:{a}"))
}

/// Extra Boards Manager index a third-party platform needs.
pub fn index_url_for(platform: &str) -> Option<&'static str> {
    if platform.starts_with("Seeeduino:") {
        return Some("https://files.seeedstudio.com/arduino/package_seeeduino_boards_index.json");
    }
    BOARD_PRESETS
        .iter()
        .find(|p| p.platform == platform)
        .and_then(|p| p.index_url)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateKind {
    /// Arduino core / SDK (`arduino-cli core upgrade`, or `install` when missing).
    Core { platform: String, installed: bool },
    /// Wi-Fi/BLE module firmware (`arduino-fwuploader firmware flash`).
    Firmware { fqbn: String, module: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardUpdate {
    pub kind: UpdateKind,
    /// `None` = not installed (core) or not known (firmware).
    pub current: Option<String>,
    pub latest: String,
}

impl BoardUpdate {
    /// Identity stored in `updates.skipped_board_updates`.
    pub fn skip_key(&self) -> String {
        match &self.kind {
            UpdateKind::Core { platform, .. } => format!("core:{platform}@{}", self.latest),
            UpdateKind::Firmware { fqbn, .. } => format!("fw:{fqbn}@{}", self.latest),
        }
    }

    pub fn label(&self) -> &'static str {
        match self.kind {
            UpdateKind::Core { .. } => "Board Core SDK",
            UpdateKind::Firmware { .. } => "Board Firmware",
        }
    }

    pub fn subject(&self) -> String {
        match &self.kind {
            UpdateKind::Core { platform, .. } => platform.clone(),
            UpdateKind::Firmware { module, .. } => format!("{module} module"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardCheck {
    pub port: String,
    pub board: String,
    pub fqbn: Option<String>,
    /// Per-board key for the cooldown and recorded firmware versions.
    pub key: String,
    pub updates: Vec<BoardUpdate>,
}

/// Persistent refresh timestamps and module versions.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BoardState {
    /// Index URL (`""` = Arduino's own) → last `core update-index`, unix seconds.
    pub index_updated: BTreeMap<String, u64>,
    /// Board key → last check, unix seconds.
    pub checked: BTreeMap<String, u64>,
    /// Board key → module firmware version lowlvl-cli last flashed.
    pub firmware: BTreeMap<String, String>,
}

pub const BOARD_STATE_FILE: &str = "update-checks.toml";
fn supports_firmware(f: &str) -> bool {
    matches!(
        f,
        "arduino:renesas_uno:unor4wifi"
            | "arduino:samd:nano_33_iot"
            | "arduino:mbed_nano:nanorp2040connect"
            | "arduino:samd:mkrwifi1010"
            | "arduino:samd:mkr1000"
    )
}
#[test]
fn only_bridges() {
    assert!(!supports_firmware("esp32:esp32:XIAO_ESP32S3"));
    assert!(supports_firmware("arduino:renesas_uno:unor4wifi"));
}

impl BoardState {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .filter(|b| b.len() <= 1024 * 1024)
            .and_then(|b| {
                toml::from_str(std::str::from_utf8(&b).ok()?)
                    .ok()
                    .or_else(|| serde_json::from_slice(&b).ok())
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let Ok(contents) = toml::to_string(self) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("toml.tmp");
        if std::fs::write(&tmp, contents).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    fn fresh(map: &BTreeMap<String, u64>, key: &str, now: u64, hours: u32) -> bool {
        map.get(key)
            .is_some_and(|t| now >= *t && now - t < u64::from(hours) * 3600)
    }

    /// Record a successful firmware flash (reloads first: the file may have changed).
    pub fn record_firmware(path: &Path, key: &str, version: &str) {
        let mut s = Self::load(path);
        s.firmware.insert(key.to_string(), version.to_string());
        s.save(path);
    }
}

/// Stable per-board key: USB IDs plus serial number, else the port name.
pub fn board_key(vid: u16, pid: u16, serial: Option<&str>, port: &str) -> String {
    match serial.filter(|s| !s.is_empty()) {
        Some(sn) => format!("{vid:04x}:{pid:04x}:{sn}"),
        None => format!("{vid:04x}:{pid:04x}@{port}"),
    }
}

/// One firmware entry from `arduino-fwuploader firmware list --format json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareEntry {
    pub fqbn: String,
    pub module: String,
    pub version: String,
}

fn field<'a>(v: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|n| v.get(*n).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
}

pub fn parse_firmware_list(bytes: &[u8]) -> Vec<FirmwareEntry> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return Vec::new();
    };
    let arr = match &v {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("firmwares")
            .or_else(|| o.get("firmware"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    arr.iter()
        .filter_map(|e| {
            Some(FirmwareEntry {
                fqbn: field(e, &["board_fqbn", "fqbn", "BoardFQBN"])?.to_string(),
                module: field(e, &["module", "Module"])?.to_string(),
                version: field(e, &["firmware_version", "version", "FirmwareVersion"])?.to_string(),
            })
        })
        .collect()
}

/// Newest firmware for `fqbn`.
pub fn latest_firmware<'a>(entries: &'a [FirmwareEntry], fqbn: &str) -> Option<&'a FirmwareEntry> {
    entries
        .iter()
        .filter(|e| same_id(&e.fqbn, fqbn))
        .reduce(|a, b| {
            if is_newer(&a.version, &b.version) {
                b
            } else {
                a
            }
        })
}

/// What the app knows about the port being checked.
#[derive(Debug, Clone, Default)]
pub struct PortHint {
    pub port: String,
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
    /// The open project's FQBN, used for boards behind a generic USB bridge.
    pub project_fqbn: Option<String>,
}

pub struct CheckOptions<'a> {
    pub cli: &'a ArduinoCli,
    pub fwuploader: Option<&'a Path>,
    pub state_path: Option<&'a Path>,
    pub cooldown_hours: u32,
    pub skipped: &'a [String],
}

const FW_LIST_TIMEOUT: Duration = Duration::from_secs(90);

/// Check one port. `Ok(None)`: unknown board, checked recently, or nothing to update.
pub async fn check_board(
    hint: &PortHint,
    o: &CheckOptions<'_>,
) -> Result<Option<BoardCheck>, String> {
    let key = board_key(hint.vid, hint.pid, hint.serial.as_deref(), &hint.port);
    let now = now_secs();
    let state = o.state_path.map(BoardState::load).unwrap_or_default();
    if BoardState::fresh(&state.checked, &key, now, o.cooldown_hours) {
        return Ok(None);
    }

    // 1. Identify: arduino-cli first (exact FQBN), then the USB table, then the project.
    let detected = o.cli.board_list().await.map_err(|e| e.to_string())?;
    check_detected(hint, o, &detected).await
}

/// Re-evaluate installed versions on connection, reusing only fresh indexes.
/// A skipped network refresh alone does not establish that a board is current.
pub async fn check_detected(
    hint: &PortHint,
    o: &CheckOptions<'_>,
    detected: &[crate::arduino_cli::DetectedPort],
) -> Result<Option<BoardCheck>, String> {
    let key = board_key(hint.vid, hint.pid, hint.serial.as_deref(), &hint.port);
    let now = now_secs();
    let mut state = o.state_path.map(BoardState::load).unwrap_or_default();
    let from_cli = detected
        .iter()
        .find(|d| d.address == hint.port)
        .and_then(|d| d.boards.first())
        .filter(|b| is_valid_fqbn(&b.fqbn))
        .map(|b| (b.name.clone(), Some(b.fqbn.clone())));
    let known = identify_usb(hint.vid, hint.pid);
    let (board, fqbn, platform) = if (hint.vid, hint.pid) == (0x303a, 0x1001) {
        ("ESP32".into(), None, Some("esp32:esp32".into()))
    } else if let Some((name, fqbn)) = from_cli {
        let platform = fqbn.as_deref().and_then(platform_of);
        (name, fqbn, platform)
    } else if let Some(k) = known {
        (
            k.name.to_string(),
            k.fqbn.map(str::to_string),
            Some(k.platform.to_string()),
        )
    } else if let Some(f) = &hint.project_fqbn {
        (f.clone(), Some(f.clone()), platform_of(f))
    } else {
        return Ok(None);
    };
    let Some(platform) = platform else {
        return Ok(None);
    };
    let fqbn = fqbn.filter(|f| is_valid_fqbn(f));

    let mut updates = Vec::new();

    // 2. Core / SDK, with the index refreshed at most once per cooldown.
    let url = index_url_for(&platform);
    let url_key = url.unwrap_or_default().to_string();
    let urls: Vec<&str> = url.into_iter().collect();
    let attempt = format!("core/{platform}");
    let current = format!("current/{platform}");
    if o.cooldown_hours > 0
        && !fqbn.as_deref().is_some_and(supports_firmware)
        && state
            .checked
            .get(&current)
            .is_some_and(|t| now >= *t && now - *t < 120)
    {
        return Ok(None);
    }
    if o.cooldown_hours > 0
        && state
            .checked
            .get(&attempt)
            .is_some_and(|t| now >= *t && now - *t < 120)
        && !fqbn.as_deref().is_some_and(supports_firmware)
    {
        return Err("recent core check · retry manually".into());
    }
    state.checked.remove(&current);
    state.checked.insert(attempt.clone(), now);
    if let Some(p) = o.state_path {
        state.save(p);
    }
    if !BoardState::fresh(&state.index_updated, &url_key, now, o.cooldown_hours) {
        update_index(o.cli, &urls)
            .await
            .map_err(|e| e.to_string())?;
        state.index_updated.insert(url_key, now);
        if let Some(p) = o.state_path {
            state.save(p);
        }
    }
    let installed = o.cli.core_list().await.map_err(|e| e.to_string())?;
    let core = match installed.iter().find(|p| same_id(&p.id, &platform)) {
        Some(p) => core_update(p, true),
        None => {
            let found = o
                .cli
                .core_search(&platform, &urls)
                .await
                .map_err(|e| e.to_string())?;
            let p = found
                .iter()
                .find(|p| same_id(&p.id, &platform))
                .ok_or_else(|| format!("platform {platform} not found"))?;
            core_update(p, false)
        }
    };
    if core.is_none() {
        state.checked.insert(current, now);
    } else {
        state.checked.remove(&attempt);
    }
    updates.extend(core);

    // 3. Module firmware (only boards arduino-fwuploader lists).
    if let (Some(fw), Some(fqbn)) = (o.fwuploader, &fqbn)
        && supports_firmware(fqbn)
    {
        let out = ToolCommand::new(fw)
            .args(["firmware", "list", "--format", "json", "-b", fqbn.as_str()])
            .timeout(FW_LIST_TIMEOUT)
            .run_limited(512 * 1024)
            .await;
        if let Ok(out) = out
            && out.success()
            && out.stdout.len() < 512 * 1024
        {
            let entries = parse_firmware_list(&out.stdout);
            if let Some(latest) = latest_firmware(&entries, fqbn) {
                let current = state.firmware.get(&key).cloned();
                if current.as_deref() != Some(latest.version.as_str())
                    && current
                        .as_deref()
                        .is_none_or(|c| is_newer(c, &latest.version))
                {
                    updates.push(BoardUpdate {
                        kind: UpdateKind::Firmware {
                            fqbn: fqbn.clone(),
                            module: latest.module.clone(),
                        },
                        current,
                        latest: latest.version.clone(),
                    });
                }
            }
        } else if updates.is_empty()
            && matches!(
                fqbn.as_str(),
                "arduino:renesas_uno:unor4wifi"
                    | "arduino:samd:nano_33_iot"
                    | "arduino:mbed_nano:nanorp2040connect"
                    | "arduino:samd:mkrwifi1010"
                    | "arduino:samd:mkr1000"
            )
        {
            return Err("Board firmware check failed".into());
        }
    }

    state.checked.insert(key.clone(), now);
    if let Some(p) = o.state_path {
        state.save(p);
    }
    updates.retain(|u| !o.skipped.contains(&u.skip_key()));
    if updates.is_empty() {
        return Ok(None);
    }
    Ok(Some(BoardCheck {
        port: hint.port.clone(),
        board,
        fqbn,
        key,
        updates,
    }))
}

fn core_update(p: &InstalledPlatform, installed: bool) -> Option<BoardUpdate> {
    if p.latest.is_empty() {
        return None;
    }
    let newer = !installed || is_newer(&p.installed, &p.latest);
    newer.then(|| BoardUpdate {
        kind: UpdateKind::Core {
            platform: p.id.clone(),
            installed,
        },
        current: installed.then(|| p.installed.clone()),
        latest: p.latest.clone(),
    })
}

async fn update_index(cli: &ArduinoCli, urls: &[&str]) -> Result<(), CliError> {
    let mut args: Vec<String> = vec!["core".into(), "update-index".into()];
    if !urls.is_empty() {
        args.push("--additional-urls".into());
        args.push(urls.join(","));
    }
    let out = cli
        .command()
        .args(&args)
        .timeout(Duration::from_secs(180))
        .run()
        .await?;
    if out.success() {
        Ok(())
    } else {
        Err(CliError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ))
    }
}

fn valid_platform(p: &str) -> bool {
    !p.starts_with('-')
        && p.split_once(':')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.'))
}

fn valid_port(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('-') && !p.chars().any(char::is_control)
}

fn valid_token(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// Platform ids and FQBNs compare case-insensitively: arduino-cli versions
/// and index files disagree on case (`Arduino:renesas_uno`, `esp32:ESP32`).
pub fn same_id(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// `installed` is `target` or newer (`v` prefixes and whitespace ignored).
pub fn version_at_least(installed: &str, target: &str) -> bool {
    let clean = |v: &str| v.trim().trim_start_matches(['v', 'V']).to_owned();
    let (i, t) = (clean(installed), clean(target));
    !i.is_empty() && (i == t || is_newer(&t, &i))
}

/// Whether arduino-cli lists every updated core at its target version or newer.
/// `Err` says exactly which core is missing or behind.
pub fn verify_cores(cores: &[InstalledPlatform], updates: &[BoardUpdate]) -> Result<(), String> {
    for u in updates {
        let UpdateKind::Core { platform, .. } = &u.kind else {
            continue;
        };
        match cores.iter().find(|c| same_id(&c.id, platform)) {
            None => return Err(format!("{platform} is not installed after the update")),
            Some(c) if !version_at_least(&c.installed, &u.latest) => {
                return Err(format!(
                    "{platform} is {} after the update, expected {} or newer",
                    if c.installed.is_empty() {
                        "not installed"
                    } else {
                        c.installed.as_str()
                    },
                    u.latest
                ));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// The updated board is back: same port (case-insensitive, `COM5` == `com5`),
/// or, after it re-enumerated on another port, the same USB serial number.
pub fn board_is_back(ports: &[DetectedPort], port: &str, key: &str) -> bool {
    let serial = key
        .split_once('@')
        .map_or_else(|| key.splitn(3, ':').nth(2), |_| None)
        .filter(|s| !s.is_empty());
    ports.iter().any(|p| {
        same_id(&p.address, port)
            || p.serial_number
                .as_deref()
                .zip(serial)
                .is_some_and(|(a, b)| !a.is_empty() && same_id(a, b))
    })
}

/// The command that applies one update (argument arrays only, validated).
pub fn update_command(
    u: &BoardUpdate,
    port: &str,
    cli: &ArduinoCli,
    fwuploader: Option<&Path>,
) -> Result<ToolCommand, String> {
    match &u.kind {
        UpdateKind::Core {
            platform,
            installed,
        } => {
            if !valid_platform(platform) {
                return Err(format!("invalid platform id '{platform}'"));
            }
            let mut args: Vec<String> = vec![
                "core".into(),
                if *installed { "upgrade" } else { "install" }.into(),
            ];
            if let Some(url) = index_url_for(platform) {
                args.push("--additional-urls".into());
                args.push(url.into());
            }
            args.push("--".into());
            args.push(platform.clone());
            Ok(cli.command().args(&args).timeout(Duration::from_secs(1800)))
        }
        UpdateKind::Firmware { fqbn, module } => {
            let fw: PathBuf = fwuploader
                .ok_or("arduino-fwuploader is not installed")?
                .to_path_buf();
            if !supports_firmware(fqbn)
                || !is_valid_fqbn(fqbn)
                || !valid_port(port)
                || !valid_token(module)
                || !valid_token(&u.latest)
            {
                return Err("invalid firmware update arguments".into());
            }
            Ok(ToolCommand::new(fw)
                .args([
                    "firmware".to_string(),
                    "flash".into(),
                    "-b".into(),
                    fqbn.clone(),
                    "-a".into(),
                    port.to_string(),
                    "-m".into(),
                    format!("{module}@{}", u.latest),
                ])
                .timeout(Duration::from_secs(600)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core(id: &str, installed: &str) -> InstalledPlatform {
        InstalledPlatform {
            id: id.into(),
            installed: installed.into(),
            latest: installed.into(),
            name: id.into(),
        }
    }

    fn upgrade(platform: &str, latest: &str) -> BoardUpdate {
        BoardUpdate {
            kind: UpdateKind::Core {
                platform: platform.into(),
                installed: true,
            },
            current: Some("1.5.0".into()),
            latest: latest.into(),
        }
    }

    #[test]
    fn uno_r4_wifi_core_verifies_in_both_json_shapes() {
        let wrapped = br#"{"platforms":[{"id":"Arduino:Renesas_UNO","installed_version":"1.6.0","latest_version":"1.6.0","releases":{"1.6.0":{"name":"Arduino UNO R4 Boards"}}}]}"#;
        let bare = br#"[{"id":"arduino:renesas_uno","installed":"1.6.0","latest":"1.6.0"}]"#;
        let update = [upgrade("arduino:renesas_uno", "1.6.0")];
        for bytes in [&wrapped[..], &bare[..]] {
            let cores = crate::arduino_cli::parse_core_list(bytes).unwrap();
            assert_eq!(verify_cores(&cores, &update), Ok(()));
        }
        // Newer than the target (the index moved on) still verifies.
        assert!(verify_cores(&[core("arduino:renesas_uno", "1.6.1")], &update).is_ok());
        let behind = verify_cores(&[core("arduino:renesas_uno", "1.5.0")], &update).unwrap_err();
        assert!(
            behind.contains("1.5.0") && behind.contains("1.6.0"),
            "{behind}"
        );
        assert!(
            verify_cores(&[core("esp32:esp32", "4.0.0")], &update)
                .unwrap_err()
                .contains("not installed")
        );
        assert!(version_at_least("v4.0.0", "4.0.0"));
        assert!(!version_at_least("", "1.0.0"));
        assert!(same_id("ESP32:esp32", "esp32:esp32"));
    }

    #[test]
    fn re_enumerated_board_is_found_by_serial() {
        let port = |address: &str, sn: Option<&str>| DetectedPort {
            address: address.into(),
            label: address.into(),
            protocol: "serial".into(),
            vid: None,
            pid: None,
            serial_number: sn.map(Into::into),
            boards: vec![],
        };
        let key = board_key(0x2341, 0x1002, Some("1CDBD4B8007C"), "COM5");
        assert!(board_is_back(&[port("com5", None)], "COM5", &key));
        assert!(board_is_back(
            &[port("COM9", Some("1cdbd4b8007c"))],
            "COM5",
            &key
        ));
        assert!(!board_is_back(&[port("COM9", Some("other"))], "COM5", &key));
        assert!(!board_is_back(&[], "COM5", &key));
        let no_serial = board_key(0x2341, 0x1002, None, "COM5");
        assert!(!board_is_back(
            &[port("COM9", Some("x"))],
            "COM5",
            &no_serial
        ));
    }

    #[test]
    fn usb_table_and_platforms() {
        let r4 = identify_usb(0x2341, 0x1002).unwrap();
        assert_eq!(r4.name, "Arduino UNO R4 WiFi");
        for (pid, model) in [(0x0046, "C3"), (0x0056, "S3"), (0x0048, "C6")] {
            assert!(identify_usb(0x2886, pid).unwrap().name.ends_with(model));
        }
        assert_eq!(r4.platform, "arduino:renesas_uno");
        assert!(
            identify_usb(0x1a86, 0x7523).is_none(),
            "CH340 bridges are ambiguous"
        );
        for b in KNOWN_BOARDS {
            assert_eq!(
                platform_of(b.fqbn.unwrap_or(b.platform)).as_deref(),
                Some(b.platform)
            );
            if let Some(f) = b.fqbn {
                assert!(is_valid_fqbn(f), "{f}");
            }
        }
        let mut ids: Vec<(u16, u16)> = KNOWN_BOARDS.iter().map(|b| (b.vid, b.pid)).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), KNOWN_BOARDS.len(), "duplicate VID:PID");
        assert_eq!(
            platform_of("esp32:esp32:XIAO_ESP32S3").as_deref(),
            Some("esp32:esp32")
        );
        assert_eq!(platform_of("nope"), None);
        assert!(
            index_url_for("esp32:esp32")
                .unwrap()
                .starts_with("https://")
        );
        assert!(index_url_for("Seeeduino:mbed").is_some());
        assert_eq!(index_url_for("arduino:avr"), None);
    }

    #[test]
    fn firmware_list_parsing() {
        let json = br#"[
          {"board_name":"Arduino MKR WiFi 1010","board_fqbn":"arduino:samd:mkrwifi1010","module":"NINA","firmware_version":"1.4.8","Latest":false},
          {"board_name":"Arduino MKR WiFi 1010","board_fqbn":"arduino:samd:mkrwifi1010","module":"NINA","firmware_version":"1.5.0","Latest":true},
          {"board_name":"Arduino UNO R4 WiFi","board_fqbn":"arduino:renesas_uno:unor4wifi","module":"ESP32-S3","firmware_version":"0.5.2"}
        ]"#;
        let e = parse_firmware_list(json);
        assert_eq!(e.len(), 3);
        let l = latest_firmware(&e, "arduino:samd:mkrwifi1010").unwrap();
        assert_eq!((l.module.as_str(), l.version.as_str()), ("NINA", "1.5.0"));
        assert!(latest_firmware(&e, "arduino:avr:uno").is_none());
        assert!(parse_firmware_list(b"not json").is_empty());
        assert_eq!(
            parse_firmware_list(
                br#"{"firmwares":[{"fqbn":"a:b:c","module":"M","version":"1.0.0"}]}"#
            )
            .len(),
            1
        );
    }

    #[test]
    fn core_update_detection() {
        let p = |i: &str, l: &str| InstalledPlatform {
            id: "esp32:esp32".into(),
            installed: i.into(),
            latest: l.into(),
            name: "esp32".into(),
        };
        assert!(core_update(&p("3.0.7", "3.1.0"), true).is_some());
        assert!(core_update(&p("3.1.0", "3.1.0"), true).is_none());
        assert!(
            core_update(&p("3.2.0", "3.1.0"), true).is_none(),
            "never offer a downgrade"
        );
        let missing = core_update(&p("", "3.1.0"), false).unwrap();
        assert_eq!(missing.current, None);
        assert_eq!(missing.skip_key(), "core:esp32:esp32@3.1.0");
        assert_eq!(missing.label(), "Board Core SDK");
    }

    #[test]
    fn state_round_trip_and_keys() {
        let dir = std::env::temp_dir().join(format!("lowlvl-boards-{}", std::process::id()));
        let path = dir.join(BOARD_STATE_FILE);
        let key = board_key(0x2341, 0x1002, Some("ABC"), "/dev/ttyACM0");
        assert_eq!(key, "2341:1002:ABC");
        assert_eq!(board_key(0x2341, 0x1002, None, "COM3"), "2341:1002@COM3");
        BoardState::record_firmware(&path, &key, "0.5.2");
        assert_eq!(
            BoardState::load(&path)
                .firmware
                .get(&key)
                .map(String::as_str),
            Some("0.5.2")
        );
        let mut m = BTreeMap::new();
        m.insert("k".to_string(), 1000);
        assert!(BoardState::fresh(&m, "k", 1000 + 12 * 3600 - 1, 12));
        assert!(!BoardState::fresh(&m, "k", 1000 + 12 * 3600, 12));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn update_commands_are_argument_arrays() {
        let cli = ArduinoCli::new("arduino-cli");
        let core = BoardUpdate {
            kind: UpdateKind::Core {
                platform: "esp32:esp32".into(),
                installed: true,
            },
            current: Some("3.0.7".into()),
            latest: "3.1.0".into(),
        };
        let args = update_command(&core, "COM3", &cli, None)
            .unwrap()
            .arg_strings();
        assert_eq!(args[..2], ["core", "upgrade"]);
        assert!(args.iter().any(|a| a.contains("package_esp32_index.json")));
        assert_eq!(args.last().map(String::as_str), Some("esp32:esp32"));

        let fw = BoardUpdate {
            kind: UpdateKind::Firmware {
                fqbn: "arduino:renesas_uno:unor4wifi".into(),
                module: "ESP32-S3".into(),
            },
            current: None,
            latest: "0.5.2".into(),
        };
        assert!(
            update_command(&fw, "COM3", &cli, None).is_err(),
            "needs arduino-fwuploader"
        );
        let args = update_command(
            &fw,
            "/dev/cu.usbmodem1",
            &cli,
            Some(Path::new("/x/arduino-fwuploader")),
        )
        .unwrap()
        .arg_strings();
        assert_eq!(args.last().map(String::as_str), Some("ESP32-S3@0.5.2"));
        assert!(update_command(&fw, "-oops", &cli, Some(Path::new("/x/f"))).is_err());

        let evil = BoardUpdate {
            kind: UpdateKind::Core {
                platform: "--config-file=/tmp/x:y".into(),
                installed: true,
            },
            current: None,
            latest: "1.0.0".into(),
        };
        assert!(update_command(&evil, "COM3", &cli, None).is_err());
    }

    /// The whole check against a stand-in arduino-cli / arduino-fwuploader
    /// that print canned JSON (Unix shells only).
    #[cfg(unix)]
    #[tokio::test]
    async fn check_board_with_stand_in_tools() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("lowlvl-fakecli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("calls.log");
        let script = |name: &str, body: &str| {
            let p = dir.join(name);
            std::fs::write(
                &p,
                format!("#!/bin/sh\necho \"$@\" >> '{}'\n{body}\n", log.display()),
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let cli = script(
            "arduino-cli",
            r#"case "$1 $2" in
  "board list") echo '{"detected_ports":[{"port":{"address":"/dev/ttyACM0","label":"ttyACM0","protocol":"serial","properties":{"vid":"0x2341","pid":"0x1002"}},"matching_boards":[{"name":"Arduino UNO R4 WiFi","fqbn":"arduino:renesas_uno:unor4wifi"}]}]}' ;;
  "core update-index") echo ok ;;
  "core list") echo '{"platforms":[{"id":"arduino:renesas_uno","installed_version":"1.2.0","latest_version":"1.3.2","name":"Arduino UNO R4 Boards"}]}' ;;
  *) exit 1 ;;
esac"#,
        );
        let fw = script(
            "arduino-fwuploader",
            r#"echo '[{"board_fqbn":"arduino:renesas_uno:unor4wifi","module":"ESP32-S3","firmware_version":"0.4.1"},{"board_fqbn":"arduino:renesas_uno:unor4wifi","module":"ESP32-S3","firmware_version":"0.5.2"}]'"#,
        );
        let state = dir.join(BOARD_STATE_FILE);
        let cli = ArduinoCli::new(&cli);
        let hint = PortHint {
            port: "/dev/ttyACM0".into(),
            vid: 0x2341,
            pid: 0x1002,
            serial: Some("SN1".into()),
            project_fqbn: None,
        };
        let opts = CheckOptions {
            cli: &cli,
            fwuploader: Some(&fw),
            state_path: Some(&state),
            cooldown_hours: 12,
            skipped: &[],
        };
        let c = check_board(&hint, &opts).await.unwrap().expect("updates");
        assert_eq!(c.board, "Arduino UNO R4 WiFi");
        assert_eq!(c.fqbn.as_deref(), Some("arduino:renesas_uno:unor4wifi"));
        assert_eq!(c.updates.len(), 2);
        assert_eq!(c.updates[0].current.as_deref(), Some("1.2.0"));
        assert_eq!(c.updates[0].latest, "1.3.2");
        assert_eq!(c.updates[1].latest, "0.5.2");
        assert_eq!(
            c.updates[1].current, None,
            "never flashed by lowlvl-cli: unknown"
        );
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("core update-index"));
        assert!(
            !calls.contains("get-version"),
            "checks must never flash the board"
        );
        assert!(
            !calls.contains("flash"),
            "checks must never flash the board"
        );

        // within the cooldown: no second round of tool calls
        let before = std::fs::read_to_string(&log).unwrap().lines().count();
        assert!(check_board(&hint, &opts).await.unwrap().is_none());
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().lines().count(),
            before
        );

        // skipped versions and a recorded firmware flash hide the prompt
        let mut st = BoardState::load(&state);
        st.checked.clear();
        st.save(&state);
        BoardState::record_firmware(&state, &c.key, "0.5.2");
        let skipped = vec!["core:arduino:renesas_uno@1.3.2".to_string()];
        let opts = CheckOptions {
            skipped: &skipped,
            ..opts
        };
        assert!(check_board(&hint, &opts).await.unwrap().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
