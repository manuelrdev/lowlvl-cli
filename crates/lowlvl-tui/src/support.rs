// SPDX-License-Identifier: Apache-2.0
//! Local-only exports. Never copy free-form diagnostic, project or device text.
use crate::{
    LaunchOptions,
    app::App,
    editor::Editor,
    views::serial::SerialView,
    workspace::{Content, WindowKey},
};
use ratatui::{Terminal, TerminalOptions, Viewport, backend::CrosstermBackend, layout::Rect};
use serde_json::{Value, json};
use std::{
    env::{
        self,
        consts::{ARCH, OS},
    },
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NOTICE: &str = "Nothing was sent. Review this file first, and only paste or attach it to a GitHub issue if you consent to share this anonymous technical info.";

fn write_new(name: &str, text: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(name)?.write_all(text.as_bytes())
}
fn diagnostic() -> String {
    format!(
        "# lowlvl-cli {VERSION}\n\n- OS: {OS}\n- Architecture: {ARCH}\n- Build: {}\n- Logical CPUs available: {}\n\nNo personal, project, network or USB identifiers collected.\n\n{NOTICE}\n",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        std::thread::available_parallelism().map_or(0, usize::from)
    )
}
pub fn bug_report() -> io::Result<String> {
    let dir = env::current_dir()?;
    for n in 1..1000 {
        let path = dir.join(format!("lowlvl-bug-report-{n}.md"));
        match write_new(
            path.to_str()
                .ok_or_else(|| io::Error::other("Invalid output directory"))?,
            &diagnostic(),
        ) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            result => {
                result?;
                return Ok(format!("{}\n\n{NOTICE}", path.display()));
            }
        }
    }
    Err(io::Error::other("Too many local reports"))
}

// Each worker is a new process. Render actual ANSI frames without touching
// the user's tty, config, sketches, ports or update services.
pub fn worker() -> io::Result<String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let (tx, _events) = App::channel();
            let (serial, _lines) = tokio::sync::mpsc::channel(4);
            let mut app = App::new(
                LaunchOptions {
                    path: None,
                    paths: None,
                    theme: Some("Lowlvl Dark".into()),
                    target: String::new(),
                    offline: true,
                },
                tx,
                serial,
                true,
            );
            let mut term = Terminal::with_options(
                CrosstermBackend::new(io::sink()),
                TerminalOptions {
                    viewport: Viewport::Fixed(Rect::new(0, 0, 120, 36)),
                },
            )?;
            term.draw(|f| app.render(f))?;
            writeln!(io::stdout(), "frame")?;
            io::stdout().flush()?;
            let (send, mut rx) = tokio::sync::watch::channel(crate::telemetry::Reading::default());
            let task = tokio::spawn(crate::telemetry::monitor(send));
            let home = next(&mut rx).await.mb;
            app.open_window(
                WindowKey::Untitled(1),
                Content::Editor(Box::new(Editor::from_text(
                    None,
                    "void setup() {}\nvoid loop() {}\n",
                ))),
            );
            term.draw(|f| app.render(f))?;
            app.open_window(
                WindowKey::Serial("bench".into()),
                Content::Serial(Box::new(SerialView::new(
                    "bench",
                    115200,
                    Default::default(),
                    Default::default(),
                    1000,
                ))),
            );
            term.draw(|f| app.render(f))?;
            let monitor = next(&mut rx).await.mb;
            let idle = next(&mut rx).await.cpu;
            task.abort();
            Ok(json!([home, monitor, idle]).to_string())
        })
}
async fn next(
    rx: &mut tokio::sync::watch::Receiver<crate::telemetry::Reading>,
) -> crate::telemetry::Reading {
    if matches!(
        tokio::time::timeout(Duration::from_secs(5), rx.changed()).await,
        Ok(Ok(()))
    ) {
        *rx.borrow_and_update()
    } else {
        Default::default()
    }
}
fn measure() -> io::Result<[Option<f64>; 4]> {
    let mut cmd = Command::new(env::current_exe()?);
    cmd.arg("--bench-worker")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    lowlvl_engine::proc::configure_background_command(&mut cmd);
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    let mut lines = io::BufReader::new(child.stdout.take().unwrap()).lines();
    let ready = lines.next();
    let elapsed = start.elapsed().as_secs_f64() * 1000.;
    let stats = lines.next();
    if !child.wait()?.success() || ready.transpose()?.as_deref() != Some("frame") {
        return Err(io::Error::other("First render failed"));
    }
    let [home, monitor, idle]: [Option<f64>; 3] =
        serde_json::from_str(&stats.transpose()?.unwrap_or_default())?;
    Ok([Some(elapsed), home, monitor, idle])
}
fn summarize(mut data: Vec<f64>) -> Value {
    if data.is_empty() {
        return Value::Null;
    }
    data.sort_by(f64::total_cmp);
    let n = data.len();
    let mid = (data[(n - 1) / 2] + data[n / 2]) / 2.;
    json!({"median":mid,"p95":data[(95*n).div_ceil(100)-1],"samples":data})
}
fn query(program: &str, args: &[&str]) -> String {
    let mut cmd = Command::new(program);
    lowlvl_engine::proc::configure_background_command(&mut cmd);
    cmd.args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn field<'a>(s: &'a str, key: &str) -> &'a str {
    s.lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map_or("", |(_, v)| v.trim())
}
// Only emit a recognized vendor/series and short model tokens. Arbitrary
// OS command output, serial numbers, drive labels and hostnames never pass through.
fn model(raw: &str) -> String {
    let words: Vec<_> = raw.split_whitespace().collect();
    let mut result = Vec::new();
    for w in words {
        let w = w
            .trim_matches(['[', ']', ','])
            .trim_end_matches("(R)")
            .trim_end_matches("(TM)");
        let named = matches!(
            w,
            "Apple"
                | "AMD"
                | "Intel"
                | "NVIDIA"
                | "Ryzen"
                | "Core"
                | "Pro"
                | "Max"
                | "Ultra"
                | "Radeon"
                | "GeForce"
                | "RTX"
                | "GTX"
                | "RX"
                | "Graphics"
                | "XT"
                | "Ti"
                | "Arc"
                | "Iris"
                | "UHD"
                | "Xeon"
                | "Navi"
                | "Silicon"
        );
        let number = w.len() <= 10
            && w.chars().filter(char::is_ascii_digit).count() <= 5
            && w.bytes().any(|b| b.is_ascii_digit())
            && w.chars()
                .all(|c| c.is_ascii_digit() || "iMXDHKUFGT-".contains(c));
        if named || (number && !result.is_empty()) {
            result.push(w)
        }
        if result.len() >= 6 {
            break;
        }
    }
    if result.is_empty() {
        "Unknown".into()
    } else {
        result.join(" ")
    }
}
fn numeric(v: &str) -> String {
    if v.split('.').count() <= 3
        && !v.is_empty()
        && v.len() <= 18
        && v.split('.')
            .all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
    {
        v.into()
    } else {
        "Unknown".into()
    }
}
#[cfg(target_os = "macos")]
fn hardware() -> [String; 6] {
    let sys = |k| query("/usr/sbin/sysctl", &["-n", k]);
    let hw = query("/usr/sbin/system_profiler", &["SPHardwareDataType"]);
    let mut chip = sys("machdep.cpu.brand_string");
    if chip.is_empty() {
        chip = field(&hw, "Chip").to_owned();
    }
    let mut memory = sys("hw.memsize");
    if memory.is_empty()
        && let Some(gb) = field(&hw, "Memory")
            .strip_suffix(" GB")
            .and_then(|n| n.parse::<u64>().ok())
    {
        memory = gb.saturating_mul(1 << 30).to_string();
    }
    let gpu = query("/usr/sbin/system_profiler", &["SPDisplaysDataType"]);
    let disk = query("/usr/sbin/diskutil", &["info", "/"]);
    let storage = if disk.contains("NVMe") || disk.contains("NVMExpress") {
        "NVMe SSD"
    } else if field(&disk, "Solid State") == "Yes" {
        "SSD"
    } else if field(&disk, "Solid State") == "No" {
        "HDD"
    } else {
        "Unknown"
    };
    [
        query("/usr/bin/sw_vers", &["-productVersion"]),
        chip,
        field(&gpu, "Chipset Model").into(),
        memory,
        storage.into(),
        query("/bin/date", &["-u", "+%F"]),
    ]
}
#[cfg(target_os = "linux")]
fn hardware() -> [String; 6] {
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default();
    let release = read("/etc/os-release");
    let os = release
        .lines()
        .find_map(|l| l.strip_prefix("VERSION_ID="))
        .unwrap_or("")
        .trim_matches('"');
    let cpu = read("/proc/cpuinfo");
    let devices = query("lspci", &[]);
    let gpu = devices
        .lines()
        .find(|l| l.contains("VGA compatible") || l.contains("3D controller"))
        .unwrap_or("");
    let ram = field(&read("/proc/meminfo"), "MemTotal")
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or_default()
        * 1024;
    let disk = query(
        "lsblk",
        &["-ndo", "PKNAME", &query("findmnt", &["-no", "SOURCE", "/"])],
    );
    let storage = if disk.is_empty() || !disk.chars().all(|c| c.is_ascii_alphanumeric()) {
        "Unknown"
    } else {
        match read(&format!("/sys/block/{disk}/queue/rotational")).trim() {
            "0" if disk.starts_with("nvme") => "NVMe SSD",
            "0" => "SSD",
            "1" => "HDD",
            _ => "Unknown",
        }
    };
    [
        os.into(),
        field(&cpu, "model name").into(),
        gpu.into(),
        ram.to_string(),
        storage.into(),
        query("date", &["-u", "+%F"]),
    ]
}
#[cfg(windows)]
fn hardware() -> [String; 6] {
    let command = r#"$os=Get-CimInstance Win32_OperatingSystem; $cpu=Get-CimInstance Win32_Processor | Select-Object -First 1; $gpu=Get-CimInstance Win32_VideoController | Select-Object -First 1; $ram=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory; $d=Get-CimInstance -Namespace root/Microsoft/Windows/Storage -ClassName MSFT_PhysicalDisk | Select-Object -First 1; $s=if($d.BusType -eq 17){'NVMe SSD'}elseif($d.MediaType -eq 4){'SSD'}elseif($d.MediaType -eq 3){'HDD'}else{'Unknown'}; @($os.Version,$cpu.Name,$gpu.Name,$ram,$s,[DateTime]::UtcNow.ToString('yyyy-MM-dd')) -join '|'"#;
    let ps = std::path::PathBuf::from(env::var_os("SystemRoot").unwrap_or_default())
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let text = if ps.is_absolute() {
        query(
            &ps.to_string_lossy(),
            &["-NoProfile", "-NonInteractive", "-Command", command],
        )
    } else {
        String::new()
    };
    let mut parts = text.split('|');
    std::array::from_fn(|_| parts.next().unwrap_or_default().to_owned())
}
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn hardware() -> [String; 6] {
    Default::default()
}

fn benchmark_dir(out: Option<&Path>, home: Option<PathBuf>, exe: &Path) -> io::Result<PathBuf> {
    let dir = if let Some(path) = out {
        path.to_owned()
    } else {
        let parent = exe
            .parent()
            .ok_or_else(|| io::Error::other("Missing binary directory"))?;
        let root = home
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| {
                if parent.ends_with("bin") {
                    parent.parent().unwrap_or(parent)
                } else {
                    parent
                }
                .to_owned()
            });
        root.join("benchmark")
    };
    let dir = std::path::absolute(dir)?;
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn save_local(path: &Path, text: &str) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(text.as_bytes())?;
    tmp.persist(path)?;
    Ok(())
}

pub fn benchmark(out: Option<&Path>) -> io::Result<String> {
    if cfg!(debug_assertions) {
        return Err(io::Error::other("Use cargo build --release first"));
    }
    let arch = match ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => ARCH,
    };
    let name = format!("bench-{OS}-{arch}");
    let executable = env::current_exe()?;
    let dir = benchmark_dir(
        out,
        env::var_os("LOWLVL_HOME").map(PathBuf::from),
        &executable,
    )?;
    let exe = fs::metadata(executable)?.len();
    let mut rows = Vec::new();
    for _ in 0..7 {
        rows.push(measure()?);
    }
    let [version, cpu, gpu, ram, storage, date] = hardware();
    if date.len() != 10
        || !date.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return Err(io::Error::other("UTC date unavailable"));
    }
    let storage = match storage.as_str() {
        "NVMe SSD" | "SSD" | "HDD" => storage.as_str(),
        _ => "Unknown",
    };
    let mut data = json!({"schema":1,"os_family":OS,"os_version":numeric(&version),"arch":arch,
      "cpu_model":model(&cpu),"cpu_logical_cores":std::thread::available_parallelism()?.get(),
      "gpu_model":model(&gpu),"ram_total_gb":ram.parse::<u64>().ok().filter(|n|*n>0).map(|n|n as f64/1073741824.),
      "storage_type":storage,"lowlvl_version":VERSION,"build_profile":"release","measured_date_utc":date,
      "binary_bytes":exe,"binary_mb":exe as f64/1e6,"cold_first_frame_ms":rows[0][0]});
    data["download_bytes"] = json!(
        env::var("LOWLVL_BENCH_ARCHIVE_BYTES")
            .ok()
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|v| *v > 0)
    );
    data["fresh_process_ms"] = summarize(rows.iter().filter_map(|r| r[0]).collect());
    let mut md = format!(
        "# lowlvl-cli {VERSION} · {OS} {arch} · {date} UTC\n\nFirst launch (ms): {}. Binary: {} bytes.\n\n| Metric | Median | p95 |\n|---|---:|---:|\n",
        data["cold_first_frame_ms"], exe
    );
    for (i, key) in [
        "first_frame_ms",
        "ram_home_mb",
        "ram_monitor_open_mb",
        "idle_cpu_pct",
    ]
    .iter()
    .enumerate()
    {
        let stats = summarize(
            rows.iter()
                .skip(usize::from(i == 0))
                .filter_map(|r| r[i])
                .collect(),
        );
        if stats.is_null() {
            md.push_str(&format!("| {key} | unavailable | unavailable |\n"));
        } else {
            md.push_str(&format!(
                "| {key} | {:.3} | {:.3} |\n",
                stats["median"].as_f64().unwrap(),
                stats["p95"].as_f64().unwrap()
            ));
        }
        data[key] = stats;
    }
    md.push_str(&format!(
        "\n{} · {} · {} logical cores · {} GiB · {}\n\n{NOTICE}\n",
        data["cpu_model"],
        data["gpu_model"],
        data["cpu_logical_cores"],
        data["ram_total_gb"],
        storage
    ));
    md.push_str(&format!(
        "\nFresh process median / p95 (ms): {} / {}. Archive bytes: {}.\n",
        data["fresh_process_ms"]["median"], data["fresh_process_ms"]["p95"], data["download_bytes"]
    ));
    let file = dir.join(format!("{name}.json"));
    let summary = dir.join(format!("{name}.md"));
    save_local(&file, &serde_json::to_string_pretty(&data)?)?;
    save_local(&summary, &md)?;
    Ok(format!(
        "========== Local benchmark ==========\nSaved JSON: {}\nSaved Markdown: {}\nNothing was uploaded. Review both files before sharing.\n=====================================",
        file.display(),
        summary.display()
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn benchmark_destinations_and_repeat_run() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("bin/lowlvl-cli");
        let dir = benchmark_dir(None, None, &exe).unwrap();
        assert_eq!(dir, root.path().join("benchmark"));
        let home = root.path().join("home");
        assert_eq!(
            benchmark_dir(None, Some(home.clone()), &exe).unwrap(),
            home.join("benchmark")
        );
        let custom = root.path().join("custom/output");
        assert_eq!(
            benchmark_dir(Some(&custom), Some(home), &exe).unwrap(),
            custom
        );
        let file = dir.join("results.json");
        save_local(&file, "old").unwrap();
        save_local(&file, "new").unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "new");
    }
    #[test]
    fn private_fields_never_exported() {
        for raw in [
            "alice",
            "/Users/alice/private.ino",
            "host-lab",
            "192.168.1.2",
            "fe80::11",
            "de:ad:be:ef:00:00",
            "SSID=home",
            "password=secret",
            "USB-12345678",
            "void setup()",
        ] {
            assert_eq!(model(raw), "Unknown");
            assert!(!diagnostic().contains(raw));
        }
        assert_eq!(model("Apple M2 Pro"), "Apple M2 Pro");
        assert_eq!(
            model("AMD Ryzen 7 9800X3D 8-Core Processor"),
            "AMD Ryzen 7 9800X3D"
        );
    }
    #[test]
    fn distribution() {
        let s = summarize(vec![7., 2., 3., 5.]);
        assert_eq!(s["median"], 4.);
        assert_eq!(s["p95"], 7.);
        assert!(summarize(vec![]).is_null());
    }
}

#[cfg(all(test, unix))]
#[test]
fn benchmark_import_schema() {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/test-benchmarks.py"
    );
    assert!(
        Command::new("python3")
            .arg(script)
            .status()
            .unwrap()
            .success()
    );
}
