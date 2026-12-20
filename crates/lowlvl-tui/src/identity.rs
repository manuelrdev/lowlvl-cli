// SPDX-License-Identifier: Apache-2.0
use lowlvl_engine::{arduino_cli::BoardMatch, proc::ToolCommand};
use std::{collections::BTreeMap, path::Path};
pub const XIAO: [(&str, &str); 7] = [
    ("XIAO-ESP32-S3", "esp32:esp32:XIAO_ESP32S3"),
    ("XIAO-ESP32-C6", "esp32:esp32:XIAO_ESP32C6"),
    ("XIAO-ESP32-C3", "esp32:esp32:XIAO_ESP32C3"),
    ("XIAO-SAMD21", "Seeeduino:samd:seeed_XIAO_m0"),
    ("XIAO-nRF52840-Sense", "Seeeduino:nrf52:xiaonRF52840Sense"),
    ("XIAO-nRF52840", "Seeeduino:nrf52:xiaonRF52840"),
    ("XIAO-RP2040", "rp2040:rp2040:seeed_xiao_rp2040"),
];
pub fn flat(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}
pub fn resolve(s: &str, xiao: bool) -> Option<BoardMatch> {
    let key = flat(s);
    for (name, f) in XIAO.into_iter().chain([
        ("Arduino UNO R4 WiFi", "arduino:renesas_uno:unor4wifi"),
        ("Arduino UNO R4 Minima", "arduino:renesas_uno:minima"),
    ]) {
        if key.contains(&flat(name))
            || key == flat(f)
            || (key.contains("xiao") && key.contains(&flat(&name[5..])) && name.starts_with("XIAO"))
        {
            return Some(BoardMatch {
                name: name.into(),
                fqbn: f.into(),
            });
        }
    }
    for chip in ["S3", "C6", "C3", "H2", "S2", "C2", "C5", "P4", ""] {
        if key.contains(&format!("esp32{}", chip.to_lowercase())) {
            if xiao && matches!(chip, "S3" | "C6" | "C3") {
                return resolve(&format!("XIAO-ESP32-{chip}"), false);
            }
            if chip.is_empty()
                && !matches!(key.as_str(), "esp32" | "esp32devmodule" | "esp32esp32esp32")
            {
                return None;
            }
            return Some(BoardMatch {
                name: if chip.is_empty() {
                    "ESP32".into()
                } else {
                    format!("ESP32-{chip}")
                },
                fqbn: format!("esp32:esp32:esp32{}", chip.to_lowercase()),
            });
        }
    }
    None
}
pub fn mismatch(s: &str) -> Option<String> {
    let (chip, _) = s.split_once("This chip is ")?.1.split_once(", not ")?;
    resolve(chip.trim(), false).map(|b| b.name)
}
type Map = BTreeMap<String, (String, String)>;
fn read(p: &Path) -> Map {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}
pub fn remember(p: &Path, id: &str, b: &BoardMatch) {
    if id.trim().is_empty() {
        return;
    }
    if id.len() > 256 {
        return;
    }
    let mut map = read(p);
    if map
        .get(id)
        .is_some_and(|(n, f)| n == &b.name && f == &b.fqbn)
    {
        return;
    }
    if map.len() >= 1024 && !map.contains_key(id) {
        map.pop_first();
    }
    map.insert(id.into(), (b.name.clone(), b.fqbn.clone()));
    if let Some(d) = p.parent()
        && std::fs::create_dir_all(d).is_ok()
        && let Ok(s) = toml::to_string(&map)
        && std::fs::write(p.with_extension("tmp"), s).is_ok()
    {
        let _ = std::fs::rename(p.with_extension("tmp"), p);
    }
}
pub fn known(p: &Path, id: &str) -> Option<BoardMatch> {
    let (name, fqbn) = read(p).remove(id)?;
    Some(BoardMatch { name, fqbn })
}
pub async fn probe(root: &Path, port: &str, xiao: bool) -> Option<BoardMatch> {
    // A second CLI or IDE may own the port, even if our monitor is closed.
    #[cfg(target_os = "macos")]
    {
        let tty = port.replace("/cu.", "/tty.");
        let busy = ToolCommand::new("/usr/sbin/lsof")
            .args(["-t", "--", port, &tty])
            .timeout(std::time::Duration::from_secs(2))
            .run_limited(1024)
            .await
            .ok()?;
        if !busy.stdout.is_empty() || !busy.stderr.is_empty() {
            return None;
        }
    }
    let dir = root.join("arduino-data/packages/esp32/tools/esptool_py");
    let tool = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|d| ["esptool", "esptool.exe", "esptool.py"].map(|n| d.path().join(n)))
        .find(|p| p.is_file())
        .unwrap_or_else(|| "esptool".into());
    let out = ToolCommand::new(tool)
        .args(["--port", port, "--no-stub", "chip_id"])
        .timeout(std::time::Duration::from_secs(4))
        .run_limited(8192)
        .await
        .ok()?;
    if !out.success() {
        return None;
    }
    probe_result(&out.stdout_lossy(), xiao)
}
fn probe_result(s: &str, xiao: bool) -> Option<BoardMatch> {
    s.lines()
        .filter(|s| s.contains("Chip") || s.contains("Detecting chip"))
        .find_map(|l| l.split_whitespace().find_map(|s| resolve(s, xiao)))
}
#[test]
fn exact() {
    assert_eq!(
        probe_result("Chip type: ESP32-S3 (QFN56)", true)
            .unwrap()
            .name,
        "XIAO-ESP32-S3"
    );
    assert_eq!(
        probe_result("Chip is ESP32-C6", false).unwrap().name,
        "ESP32-C6"
    );
    assert_eq!(
        resolve("Arduino UNO R4 WiFi", false).unwrap().fqbn,
        "arduino:renesas_uno:unor4wifi"
    );
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("known-boards.toml");
    for (n, f) in XIAO {
        let b = resolve(n, false).unwrap();
        assert_eq!(b.fqbn, f);
        remember(&p, "serial", &b);
        assert_eq!(known(&p, "serial"), Some(b));
    }
    assert_eq!(
        mismatch("This chip is ESP32-S3, not ESP32-C6").unwrap(),
        "ESP32-S3"
    );
    assert!(resolve("ESP32 Family Device", false).is_none());
}
