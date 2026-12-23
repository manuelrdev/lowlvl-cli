// SPDX-License-Identifier: Apache-2.0
//! `lowlvl-cli` — ultra-lightweight terminal IDE for Arduino and C/C++.
//!
//! Copyright Emanuel Ramos. Licensed under the Apache License 2.0.
//! Provided "AS IS", WITHOUT WARRANTY OF ANY KIND. See LICENSE and NOTICE.
#![forbid(unsafe_code)]

mod clean;
mod learn;
mod setup_cpp;

use clap::Parser;
use lowlvl_core::config::Config;
use lowlvl_core::manifest::pio::{PioIni, translate};
use lowlvl_core::manifest::{MANIFEST_FILE, Manifest};
use lowlvl_core::paths::AppPaths;
use lowlvl_core::theme::ThemeRegistry;
use lowlvl_engine::doctor::{self, DoctorOptions, Status};
use lowlvl_engine::toolchain::{DetectOptions, TOOLS, detect};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `println!` that exits quietly when stdout is closed early (for example
/// `lowlvl-cli --version | head -n1`) instead of panicking with "Broken pipe".
macro_rules! println {
    ($($arg:tt)*) => {{
        let mut out = std::io::stdout().lock();
        if let Err(e) = writeln!(out, $($arg)*)
            && e.kind() == std::io::ErrorKind::BrokenPipe
        {
            std::process::exit(0);
        }
    }};
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TARGET: &str = env!("LOWLVL_TARGET");
const DISCLAIMER: &str = "Provided \"AS IS\", without warranty of any kind. The authors are not liable for \
bricked boards, hardware damage, electrical hazards or data loss. For lawful educational, hobbyist, \
research and engineering use.";

#[derive(Debug, Parser)]
#[command(
    name = "lowlvl-cli",
    about = "Ultra-lightweight terminal IDE for Arduino, C/C++ and RTOS",
    before_help = "Examples:
  lowlvl-cli ~/sketches/Blink    open a sketch, project folder or source file
  lowlvl-cli --doctor            check tools and drivers, with a fix for each problem
  lowlvl-cli --import-pio .      turn this folder's platformio.ini into lowlvl.toml
  lowlvl-cli clean --dry-run     see what Arduino folders could free; deletes nothing",
    after_help = "Subcommands:\n  lowlvl-cli setup-cpp   check and install compilers, CMake, Ninja, debuggers and clangd\n  lowlvl-cli clean       reclaim space from Arduino folders\n  lowlvl-cli learn       short lessons, from the first blink to an RTOS\n\nThe Learning Roadmap's exercises: the separate `lowlvl` program (start with `lowlvl init`)\nhttps://manuelrdev.github.io/lowlvl-cli/wiki/roadmap/start/",
    disable_version_flag = true
)]
struct Cli {
    /// Connect a plotter to a running IDE without opening its serial device
    #[arg(long, conflicts_with_all=["standalone_plotter","path"])]
    companion_plotter: Option<PathBuf>,
    /// Open a dedicated serial plotter in this terminal
    #[arg(long, requires = "port", conflicts_with = "path")]
    standalone_plotter: bool,
    #[arg(long, requires = "standalone_plotter")]
    port: Option<String>,
    #[arg(long,default_value_t=115200,value_parser=clap::value_parser!(u32).range(1..))]
    baud: u32,
    /// Sketch folder, project folder or source file to open
    path: Option<PathBuf>,

    /// Write a private Markdown diagnostic summary in this directory
    #[arg(long, exclusive = true)]
    bug_report: bool,
    /// Measure the release binary locally and write JSON and Markdown
    #[arg(long, conflicts_with_all = ["path","theme","offline","version","update","doctor","import_pio","list_themes"])]
    bench: bool,
    /// Override the local benchmark output directory
    #[arg(long, requires = "bench", value_name = "DIR")]
    out: Option<PathBuf>,
    #[arg(long, hide = true, exclusive = true)]
    bench_worker: bool,

    /// Launch with a specific theme (name or slug, e.g. `gruvbox-dark`)
    #[arg(long, value_name = "NAME")]
    theme: Option<String>,

    /// Check toolchains, drivers, permissions and config, then exit
    #[arg(long, conflicts_with_all = ["update", "version", "list_themes", "import_pio"])]
    doctor: bool,

    /// With --doctor: print the report as JSON
    #[arg(long, requires = "doctor")]
    json: bool,

    /// Update lowlvl-cli to the latest verified release
    #[arg(long, conflicts_with_all = ["version", "list_themes", "import_pio"])]
    update: bool,

    /// Start without any network update checks (lowlvl-cli or boards)
    #[arg(long)]
    offline: bool,

    /// Show version, target, license summary and detected toolchains
    #[arg(short = 'V', long)]
    version: bool,

    /// List available themes and exit
    #[arg(long)]
    list_themes: bool,

    /// Convert DIR/platformio.ini into DIR/lowlvl.toml
    #[arg(long, value_name = "DIR")]
    import_pio: Option<PathBuf>,

    /// With --import-pio: overwrite an existing lowlvl.toml
    #[arg(long, requires = "import_pio")]
    force: bool,

    /// Download one optional lowlvl-cli package (asks first; see --list-packages)
    #[arg(long, value_name = "ID", conflicts_with_all = ["update", "doctor", "path"])]
    install_package: Option<String>,

    /// List the optional lowlvl-cli packages and exit
    #[arg(long, conflicts_with_all = ["update", "doctor", "path"])]
    list_packages: bool,

    /// Create a desktop / applications-menu launcher for lowlvl-cli and exit
    #[arg(long, conflicts_with_all = ["update", "doctor", "path"])]
    install_desktop_icon: bool,

    /// Capture the mouse like the IDE and print every click (30 s, q quits)
    #[arg(long, exclusive = true)]
    debug_mouse: bool,
}

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if clean::wanted(&args) {
        return clean::run(args[1..].to_vec());
    }
    if learn::wanted(&args) {
        return learn::run(args[1..].to_vec(), VERSION, TARGET);
    }
    if setup_cpp::wanted(&args) {
        return setup_cpp::run(args[1..].to_vec());
    }
    let cli = Cli::parse();
    if cli.debug_mouse {
        return match lowlvl_tui::term::debug_mouse(30) {
            Ok(0) => {
                eprintln!(
                    "No mouse reports arrived: this terminal kept the clicks for text selection.\nTry another terminal (Windows Terminal, iTerm2, Ghostty, WezTerm, Kitty) or check its mouse-reporting setting."
                );
                ExitCode::FAILURE
            }
            Ok(n) => {
                println!("✔ {n} mouse reports received: clicks reach lowlvl-cli in this terminal.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("lowlvl-cli --debug-mouse: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if cli.bench || cli.bench_worker || cli.bug_report {
        use lowlvl_tui::support;
        let result = if cli.bug_report {
            support::bug_report()
        } else if cli.bench_worker {
            support::worker()
        } else {
            support::benchmark(cli.out.as_deref())
        };
        return match result {
            Ok(message) => {
                println!("{message}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Local export failed: {err}");
                ExitCode::FAILURE
            }
        };
    }
    let paths = AppPaths::detect();
    // first run of a Developer-folder install: bring over ~/.config settings
    if let (Some(p), Some(old)) = (&paths, AppPaths::standard_location()) {
        for f in p.migrate_from(&old) {
            eprintln!(
                "lowlvl-cli: copied {} from your previous settings",
                f.display()
            );
        }
    }
    lowlvl_engine::portable::init(paths.as_ref());
    install_panic_hook(paths.clone());
    // Remove the previous executable left behind by a completed self-update.
    if let Ok(exe) = std::env::current_exe() {
        lowlvl_engine::updater::cleanup_previous(&exe);
    }

    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("lowlvl-cli: failed to start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };

    if cli.doctor {
        return rt.block_on(run_doctor(paths, cli.json));
    }
    if cli.version {
        return rt.block_on(print_version());
    }
    if cli.update && cli.offline {
        eprintln!("Updates require network access");
        return ExitCode::FAILURE;
    }
    if cli.update {
        return rt.block_on(self_update());
    }
    if cli.list_themes {
        return list_themes(paths.as_ref());
    }
    if let Some(dir) = &cli.import_pio {
        return import_pio(dir, cli.force);
    }
    if cli.list_packages {
        for (id, name, version, about, _) in lowlvl_tui::packages::builtin_packages() {
            println!("{id:30} {name} v{version}\n{:30} {about}", "");
        }
        return ExitCode::SUCCESS;
    }
    if let Some(id) = &cli.install_package {
        if cli.offline {
            eprintln!("Package downloads require network access");
            return ExitCode::FAILURE;
        }
        let Some((_, name, version, about, bytes)) = lowlvl_tui::packages::builtin_packages()
            .into_iter()
            .find(|p| &p.0 == id)
        else {
            eprintln!("lowlvl-cli: unknown package '{id}' (see --list-packages)");
            return ExitCode::FAILURE;
        };
        println!("{name} v{version} · {bytes} bytes · checksum-pinned\n  {about}");
        print!("Install it? [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer).is_err()
            || !answer.trim().eq_ignore_ascii_case("y")
        {
            println!("Cancelled; nothing downloaded.");
            return ExitCode::SUCCESS;
        }
        let root = lowlvl_tui::packages::root_for(paths.as_ref());
        return match rt.block_on(lowlvl_tui::packages::install_by_id(&root, id)) {
            Ok(msg) => {
                println!("✔ {msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("lowlvl-cli: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if cli.install_desktop_icon {
        let exe = std::env::current_exe().and_then(|p| p.canonicalize());
        return match exe
            .map_err(|e| e.to_string())
            .and_then(|exe| lowlvl_tui::desktop::install(&exe))
        {
            Ok(created) => {
                println!("✔ {}", created.summary());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("lowlvl-cli: desktop icon not created: {e}");
                ExitCode::FAILURE
            }
        };
    }
    drop(rt);
    // Resolved now, before a self-update can rename the running file.
    let exe = std::env::current_exe().and_then(|p| p.canonicalize()).ok();
    launch(paths, &cli, exe)
}

/// Start the freshly installed executable with the same arguments.
fn restart(exe: Option<PathBuf>) -> ExitCode {
    let args = std::env::args_os().skip(1).collect();
    restart_with_args(exe, args)
}

#[cfg(any(target_os = "linux", windows, test))]
fn host(
    windows: bool,
    has: impl Fn(&str) -> bool,
) -> Option<(&'static str, &'static [&'static str])> {
    if has("SSH_CONNECTION") || has("SSH_TTY") {
        return None;
    }
    if windows {
        return has("WT_SESSION").then_some(("wt.exe", &["-d"][..]));
    }
    if !has("DISPLAY") && !has("WAYLAND_DISPLAY") {
        return None;
    }
    for (key, exe, args) in [
        ("GHOSTTY_RESOURCES_DIR", "ghostty", &["-e"][..]),
        ("KITTY_WINDOW_ID", "kitty", &[]),
        ("WEZTERM_EXECUTABLE", "wezterm", &["start", "--"]),
        ("ALACRITTY_SOCKET", "alacritty", &["-e"]),
        ("GNOME_TERMINAL_SCREEN", "gnome-terminal", &["--"]),
        ("KONSOLE_VERSION", "konsole", &["-e"]),
    ] {
        if has(key) {
            return Some((exe, args));
        }
    }
    Some(("x-terminal-emulator", &["-e"]))
}
#[test]
fn terminals() {
    assert!(host(false, |_| true).is_none());
    assert_eq!(host(true, |k| k == "WT_SESSION").unwrap().0, "wt.exe");
    assert_eq!(
        host(false, |k| matches!(k, "DISPLAY" | "KITTY_WINDOW_ID"))
            .unwrap()
            .0,
        "kitty"
    );
    assert!(host(false, |_| false).is_none());
}
fn restart_with_args(exe: Option<PathBuf>, args: Vec<std::ffi::OsString>) -> ExitCode {
    let Some(exe) = exe else {
        eprintln!("lowlvl-cli: updated; start lowlvl-cli again to use the new version");
        return ExitCode::SUCCESS;
    };
    #[cfg(any(target_os = "linux", windows))]
    if let Some((program, flags)) = host(cfg!(windows), |k| std::env::var_os(k).is_some())
        && let Ok(cwd) = std::env::current_dir()
    {
        let host = if program == "x-terminal-emulator" {
            std::env::var_os("TERMINAL").unwrap_or_else(|| program.into())
        } else {
            std::ffi::OsString::from(program)
        };
        let mut cmd = std::process::Command::new(host);
        cmd.args(flags).current_dir(&cwd);
        if cfg!(windows) {
            cmd.arg(&cwd);
        }
        if cmd.arg(&exe).args(&args).spawn().is_ok() {
            return ExitCode::SUCCESS;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let err = std::process::Command::new(&exe).args(&args).exec();
        eprintln!("lowlvl-cli: could not restart ({err}); start it again to use the new version");
        ExitCode::FAILURE
    }
    #[cfg(not(unix))]
    {
        let mut cmd = std::process::Command::new(&exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x10);
        }
        match cmd.args(&args).spawn() {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!(
                    "lowlvl-cli: could not restart ({e}); start it again to use the new version"
                );
                ExitCode::FAILURE
            }
        }
    }
}

/// Validate the launch arguments, then run the terminal UI.
fn launch(paths: Option<AppPaths>, cli: &Cli, exe: Option<PathBuf>) -> ExitCode {
    use std::io::IsTerminal as _;
    if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
        eprintln!("lowlvl-cli: the editor needs an interactive terminal (try --doctor or --help)");
        return ExitCode::from(2);
    }
    let paths_ref = paths.as_ref();
    let mut warnings = Vec::new();
    let config = paths_ref.map(|p| Config::load(&p.config_file()));
    if let Some(l) = &config {
        warnings.extend(l.warnings.iter().cloned());
    }
    let registry = ThemeRegistry::load(paths_ref.map(AppPaths::themes_dir).as_deref());
    warnings.extend(registry.warnings.iter().cloned());
    let wanted = cli
        .theme
        .clone()
        .or_else(|| config.as_ref().map(|c| c.config.theme.clone()))
        .unwrap_or_else(|| lowlvl_core::theme::NATIVE_THEME.into());
    if cli.theme.is_some() && registry.find(&wanted).is_none() {
        eprintln!(
            "lowlvl-cli: unknown theme '{wanted}'. Available: {}",
            registry.names().join(", ")
        );
        return ExitCode::from(2);
    }
    let (_, missing) = registry.resolve(&wanted);
    warnings.extend(missing);

    if let Some(p) = &cli.path {
        if !p.exists() {
            eprintln!("lowlvl-cli: '{}' does not exist", p.display());
            return ExitCode::from(2);
        }
        let dir = if p.is_dir() {
            p.clone()
        } else {
            p.parent().map(Path::to_path_buf).unwrap_or_default()
        };
        if let Err(e) = Manifest::load(&dir) {
            warnings.push(e);
        }
    }
    // Config/theme warnings are shown again in the TUI status bar.
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    match lowlvl_tui::run_with_plotter(
        lowlvl_tui::LaunchOptions {
            path: cli.path.clone(),
            theme: cli.theme.clone(),
            paths,
            target: TARGET.into(),
            offline: cli.offline,
        },
        cli.port.clone().map(|port| (port, cli.baud)),
        cli.companion_plotter.clone(),
    ) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => restart(exe),
        Err(e) => {
            eprintln!("lowlvl-cli: terminal error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--update`: check, ask, then download + verify + install.
async fn self_update() -> ExitCode {
    use lowlvl_engine::updater;
    println!("lowlvl-cli {VERSION} ({TARGET}) — checking for updates…");
    let rel = match updater::latest_release().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("lowlvl-cli: {e}");
            return ExitCode::from(2);
        }
    };
    if !updater::is_newer(VERSION, &rel.version) {
        println!("Up to date (latest release: {}).", rel.version);
        return ExitCode::SUCCESS;
    }
    println!("lowlvl-cli {} is available.", rel.version);
    for line in rel.notes.lines().take(12) {
        println!("  {line}");
    }
    print!("Download, verify (signature + SHA-256) and install it? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() || !answer.trim().eq_ignore_ascii_case("y")
    {
        println!("Cancelled; nothing changed.");
        return ExitCode::SUCCESS;
    }
    let exe = match std::env::current_exe().and_then(|p| p.canonicalize()) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("lowlvl-cli: cannot locate the running executable: {e}");
            return ExitCode::FAILURE;
        }
    };
    match lowlvl_tui::views::progress::update_cli(&rel, TARGET, &exe).await {
        Ok(version) => {
            println!("✔ Updated to v{version} — Restarting lowlvl-cli in 1 second…");
            let _ = std::io::stdout().flush();
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let args = std::env::args_os()
                .skip(1)
                .filter(|arg| arg != std::ffi::OsStr::new("--update"))
                .collect();
            restart_with_args(Some(exe), args)
        }
        Err(e) => {
            eprintln!("lowlvl-cli: update failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Show paths under the home folder as `~/…`: shorter, and a pasted report
/// doesn't carry the user name. Only `home` followed by a separator matches.
fn abbreviate_home(text: &str, home: Option<&std::ffi::OsStr>) -> String {
    let Some(home) = home.and_then(|h| h.to_str()) else {
        return text.to_owned();
    };
    let home = home.trim_end_matches(['/', '\\']);
    if home.is_empty() {
        return text.to_owned();
    }
    let sep = std::path::MAIN_SEPARATOR;
    text.replace(&format!("{home}{sep}"), &format!("~{sep}"))
}

async fn run_doctor(paths: Option<AppPaths>, json: bool) -> ExitCode {
    let report = doctor::run(&DoctorOptions {
        paths,
        version: VERSION.into(),
        target: TARGET.into(),
    })
    .await;
    let mut out = std::io::stdout().lock();
    let written = if json {
        match serde_json::to_string_pretty(&report) {
            Ok(s) => writeln!(out, "{s}"),
            Err(e) => writeln!(out, "{{\"error\": \"{e}\"}}"),
        }
    } else {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        write!(
            out,
            "{}",
            abbreviate_home(&report.render_text(), home.as_deref())
        )
    };
    if written.is_err() {
        return ExitCode::FAILURE;
    }
    if report.worst() == Status::Fail {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

async fn print_version() -> ExitCode {
    println!("lowlvl-cli {VERSION} ({TARGET})");
    println!("License: Apache-2.0. {DISCLAIMER}");
    println!("Source: https://github.com/manuelrdev/lowlvl-cli\n");
    println!("Detected toolchains:");
    let home = lowlvl_tui::packages::root_for(AppPaths::detect().as_ref());
    let tc = detect(&DetectOptions {
        probe_versions: true,
        extra_dirs: lowlvl_engine::cpp::portable_bins(&home),
        ..Default::default()
    })
    .await;
    for spec in TOOLS {
        match tc.get(spec.id) {
            Some(t) => println!(
                "  {:<13} {}",
                spec.id,
                t.version.as_deref().unwrap_or("found")
            ),
            None => println!("  {:<13} not found", spec.id),
        }
    }
    for e in &tc.embedded {
        println!(
            "  {:<13} {} ({})",
            format!("{}gcc", e.prefix),
            e.version,
            e.package
        );
    }
    ExitCode::SUCCESS
}

fn list_themes(paths: Option<&AppPaths>) -> ExitCode {
    let reg = ThemeRegistry::load(paths.map(AppPaths::themes_dir).as_deref());
    for t in reg.themes() {
        println!("{:<22} {}", t.name, lowlvl_core::paths::slugify(&t.name));
    }
    for w in &reg.warnings {
        eprintln!("warning: {w}");
    }
    ExitCode::SUCCESS
}

fn import_pio(dir: &Path, force: bool) -> ExitCode {
    let ini_path = dir.join("platformio.ini");
    let src = match std::fs::read_to_string(&ini_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("lowlvl-cli: cannot read {}: {e}", ini_path.display());
            return ExitCode::from(2);
        }
    };
    let name = std::fs::canonicalize(dir)
        .ok()
        .and_then(|d| d.file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "project".into());
    let imported = match PioIni::parse(&src).and_then(|ini| translate(&ini, &name)) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("lowlvl-cli: {}: {e}", ini_path.display());
            return ExitCode::from(2);
        }
    };
    let out = dir.join(MANIFEST_FILE);
    if out.exists() && !force {
        eprintln!(
            "lowlvl-cli: {} already exists (use --force to overwrite)",
            out.display()
        );
        return ExitCode::from(2);
    }
    let text = match imported.manifest.to_toml() {
        Ok(t) => format!("# Imported from platformio.ini by lowlvl-cli {VERSION}\n{t}"),
        Err(e) => {
            eprintln!("lowlvl-cli: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(&out, text) {
        eprintln!("lowlvl-cli: cannot write {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    println!(
        "wrote {} ({} environments)",
        out.display(),
        imported.manifest.env.len()
    );
    for w in &imported.warnings {
        eprintln!("note: {w}");
    }
    ExitCode::SUCCESS
}

/// Best-effort crash log. The TUI chains its own hook in front of this one to
/// restore raw mode, leave the alternate screen and show the cursor first.
fn install_panic_hook(paths: Option<AppPaths>) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(p) = &paths
            && std::fs::create_dir_all(&p.cache_dir).is_ok()
            && let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p.crash_log())
        {
            let _ = writeln!(f, "lowlvl-cli {VERSION} ({TARGET}) panicked");
        }
        default(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::abbreviate_home;
    use std::ffi::OsStr;

    #[test]
    fn home_becomes_tilde_only_as_a_path_prefix() {
        let sep = std::path::MAIN_SEPARATOR;
        let home = format!("{sep}home{sep}ana");
        let text =
            format!("[ OK ] Config file  {home}{sep}Developer{sep}x — loaded\n{home}ita{sep}y\n");
        let got = abbreviate_home(&text, Some(OsStr::new(&home)));
        assert!(got.contains(&format!("~{sep}Developer{sep}x")), "{got}");
        assert!(got.contains(&format!("{home}ita{sep}y")), "{got}");
        assert_eq!(abbreviate_home("x", None), "x");
        assert_eq!(abbreviate_home("/a", Some(OsStr::new("/"))), "/a");
    }
}

#[test]
fn help_starts_with_examples_that_parse() {
    use clap::CommandFactory;
    let help = Cli::command().render_help().to_string();
    assert!(help.starts_with("Examples:\n"), "{help}");
    let examples: Vec<Vec<&str>> = help
        .lines()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .map(|l| {
            let command = l.trim().split("  ").next().unwrap();
            command.split(' ').collect()
        })
        .collect();
    assert!((3..=5).contains(&examples.len()), "{examples:?}");
    for args in examples {
        assert_eq!(args[0], "lowlvl-cli");
        let os: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
        if clean::wanted(&os) {
            clean::CleanCli::try_parse_from(&os[1..]).unwrap();
        } else {
            Cli::try_parse_from(&os).unwrap();
        }
    }
}

#[test]
fn standalone_plotter_args() {
    let c = Cli::try_parse_from([
        "lowlvl-cli",
        "--standalone-plotter",
        "--port",
        "COM7",
        "--baud",
        "9600",
    ])
    .unwrap();
    assert_eq!(c.port.as_deref(), Some("COM7"));
    assert_eq!(c.baud, 9600);
    assert!(Cli::try_parse_from(["app", "--standalone-plotter"]).is_err());
}
