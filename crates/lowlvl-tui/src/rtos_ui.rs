// SPDX-License-Identifier: Apache-2.0
//! RTOS Manager (`[5: Libs & Pkgs]` → `[3: RTOS]`, Opt/Alt+Shift+R): the C/C++
//! toolchain checklist, the RTOS board catalog, OS setup (FreeRTOS and
//! Zephyr installs; QNX and VxWorks setup wizards, never redistributed),
//! the kernel configurator, the task inspector, the trace timeline and
//! host–target profiles.

use crate::app::App;
use crate::cppjobs::AfterSteps;
use crate::install::InstallThen;
use crate::keybindings::{has_alt, has_control};
use crate::overlays::{ConfirmKind, Overlay};
use crate::style::Palette;
use crate::widgets::LineInput;
use lowlvl_core::project_mode::{RtosKind, Transport};
use lowlvl_core::rtos::catalog::{Filter, Kind};
use lowlvl_core::rtos::freertos::{self, FieldKind, FreeRtosConfig};
use lowlvl_core::rtos::kconfig::{self, OptKind, PrjConf};
use lowlvl_core::rtos::sdk::Sdk;
use lowlvl_core::rtos::trace::{SpanKind, StackLevel, TaskTable, Timeline};
use lowlvl_core::rtos::{Catalog, Eligibility};
use lowlvl_core::theme::Slot;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode as K, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use std::path::{Path, PathBuf};

/// Partial serial line kept between chunks.
const LINE_MAX: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Panel {
    Toolchain,
    #[default]
    Catalog,
    Setup,
    Kernel,
    Tasks,
    Trace,
    Targets,
}

impl Panel {
    pub const ALL: [Panel; 7] = [
        Panel::Toolchain,
        Panel::Catalog,
        Panel::Setup,
        Panel::Kernel,
        Panel::Tasks,
        Panel::Trace,
        Panel::Targets,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Panel::Toolchain => "C/C++ Toolchain",
            Panel::Catalog => "Board Catalog",
            Panel::Setup => "OS Setup",
            Panel::Kernel => "Kernel Config",
            Panel::Tasks => "Task Inspector",
            Panel::Trace => "Trace Timeline",
            Panel::Targets => "Targets",
        }
    }
    /// Name for narrow terminals.
    pub(crate) fn short(self) -> &'static str {
        match self {
            Panel::Toolchain => "C/C++",
            Panel::Catalog => "Catalog",
            Panel::Setup => "Setup",
            Panel::Kernel => "Kernel",
            Panel::Tasks => "Tasks",
            Panel::Trace => "Trace",
            Panel::Targets => "Targets",
        }
    }
    fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RtosMsg {
    StepsDone(AfterSteps),
    Freertos(Result<PathBuf, String>),
    Portable(Result<String, String>),
    Progress(String),
    /// Background search result; `None` when it did not answer in time.
    Detected(Option<Box<Detected>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Section(u8),
    Panel(Panel),
    Row(usize),
    Key(char),
    Enter,
}

/// What the background search found on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detected {
    pub sdks: Vec<(RtosKind, Option<Sdk>)>,
    /// Target tools found on `PATH`, out of [`TARGET_TOOLS`].
    pub tools: Vec<&'static str>,
}

const TARGET_TOOLS: [&str; 8] = [
    "probe-rs",
    "openocd",
    "pyocd",
    "qemu-system-x86_64",
    "qemu-system-aarch64",
    "qemu-system-arm",
    "qemu-system-riscv64",
    "ssh",
];

const DETECT_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Run `work` on its own thread; `None` when it takes longer than `limit`.
pub(crate) fn within<T: Send + 'static>(
    limit: std::time::Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(work()));
    rx.recv_timeout(limit).ok()
}

fn detect_all(lowlvl_home: &Path) -> Detected {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default();
    let env = |k: &str| std::env::var(k).ok();
    let probe = lowlvl_core::rtos::sdk::Probe {
        home: &home,
        lowlvl_home,
        env: &env,
    };
    let path = std::env::var_os("PATH");
    Detected {
        sdks: RtosKind::ALL
            .iter()
            .map(|os| (*os, probe.detect(*os)))
            .collect(),
        tools: TARGET_TOOLS
            .into_iter()
            .filter(|n| lowlvl_engine::toolchain::which_in(n, path.as_deref(), &[]).is_some())
            .collect(),
    }
}

/// The configuration file the Kernel Config panel edits.
pub enum KernelDoc {
    FreeRtos {
        path: PathBuf,
        cfg: FreeRtosConfig,
        cmake: Option<(PathBuf, String)>,
    },
    Zephyr {
        path: PathBuf,
        conf: PrjConf,
        overlay: PathBuf,
    },
}

#[derive(Default)]
pub struct RtosState {
    pub panel: Panel,
    pub sel: usize,
    pub scroll: usize,
    pub query: String,
    pub search: bool,
    pub os_filter: Option<RtosKind>,
    pub my_only: bool,
    /// `None` until the first background search answers.
    pub found: Option<Detected>,
    pub(crate) detecting: bool,
    detect_again: bool,
    pub tasks: TaskTable,
    pub timeline: Timeline,
    /// Visible trace window (µs); `None` shows everything.
    pub view: Option<(f64, f64)>,
    pub hover: Option<(u16, u16)>,
    pub doc: Option<KernelDoc>,
    pub edit: Option<(usize, LineInput)>,
    pub message: String,
    pub hits: Vec<(Rect, Hit)>,
    pub trace_area: Rect,
    line_buf: String,
}

impl RtosState {
    /// Feed one complete line of program or serial output.
    pub fn feed_line(&mut self, line: &str) -> bool {
        let line = line.trim_end_matches(['\r', '\n']);
        let a = self.tasks.feed(line);
        let b = self.timeline.feed(line);
        a || b
    }

    /// Feed raw serial bytes; returns whether anything changed.
    pub fn feed_bytes(&mut self, bytes: &[u8]) -> bool {
        let mut changed = false;
        let text = String::from_utf8_lossy(bytes);
        for ch in text.chars() {
            if ch == '\n' {
                let line = std::mem::take(&mut self.line_buf);
                changed |= self.feed_line(&line);
            } else if self.line_buf.len() < LINE_MAX {
                self.line_buf.push(ch);
            }
        }
        changed
    }
}

fn sdk_line(os: RtosKind, sdk: Option<&Sdk>) -> String {
    match sdk {
        Some(s) => format!(
            "✔ {}{} · {}",
            os.label(),
            s.version
                .as_deref()
                .map(|v| format!(" {v}"))
                .unwrap_or_default(),
            s.root.display()
        ),
        None if os.redistributable() => format!(
            "✕ {} not installed · Enter installs it ([Y]/[N] first)",
            os.label()
        ),
        None => format!(
            "✕ {} SDK not found · Enter opens the setup wizard",
            os.label()
        ),
    }
}

/// Text of the QNX / VxWorks setup wizard.
pub fn wizard_text(os: RtosKind) -> String {
    let host = if cfg!(target_os = "linux") {
        "This Linux host is supported."
    } else if cfg!(windows) {
        "Windows: install it inside WSL2 (Ubuntu) and run lowlvl-cli there; the SDK's host tools are Linux x86-64."
    } else {
        "macOS: the SDK's host tools are Linux x86-64 — use a Linux PC, a Linux VM or a container, and run lowlvl-cli there."
    };
    match os {
        RtosKind::Qnx => format!(
            "QNX SDP 8.0 is free for non-commercial use but cannot be redistributed: lowlvl-cli never downloads it.\n\n\
             1. Create a myQNX account and request a free non-commercial licence: {}\n\
             2. Install QNX Software Center, then install \"QNX Software Development Platform 8.0\" into ~/qnx800.\n\
             3. Restart lowlvl-cli (or press [R] here): it finds ~/qnx800, $QNX_TARGET and qnxsdp-env.sh by itself.\n\n\
             Host: {host}\n\n\
             Projects use CMake with qcc (cmake/qnx.cmake). Run them on QEMU (mkqnximage --type=qemu), \
             or on a Raspberry Pi 4 over SSH (scp + ssh), and debug with pdebug + GDB (ntox86_64-gdb / ntoaarch64-gdb). \
             QNX needs a CPU with an MMU.",
            lowlvl_engine::rtos::QNX_URL
        ),
        RtosKind::Vxworks => format!(
            "The VxWorks SDK is free for non-commercial use but cannot be redistributed: lowlvl-cli never downloads it.\n\n\
             1. Download the VxWorks SDK for your board (QEMU x86-64, QEMU sabrelite or Raspberry Pi 4B): {}\n\
             2. Unpack it to ~/wrsdk-vxworks7-<bsp> (or set WIND_SDK_HOME).\n\
             3. Press [R] here: lowlvl-cli finds sdkenv.sh, the wr-cc compiler and the BSP.\n\n\
             Host: {host}\n\n\
             Projects build RTPs (user-mode .vxe) or DKMs (kernel modules) with CMake + wr-cc (cmake/vxworks.cmake). \
             Boot the SDK's kernel in QEMU, then load them from the kernel shell (rtpSp / ld) or debug with GDB. \
             VxWorks needs a CPU with an MMU.",
            lowlvl_engine::rtos::VXWORKS_URL
        ),
        _ => String::new(),
    }
}

impl App {
    pub(crate) fn open_rtos_manager(&mut self, panel: Panel) {
        self.overlays
            .retain(|o| !matches!(o, Overlay::Packages | Overlay::Rtos));
        let st = &mut self.desk.rtos;
        st.panel = panel;
        st.sel = 0;
        st.scroll = 0;
        st.edit = None;
        self.rtos_detect();
        self.rtos_load_doc();
        self.overlays.push(Overlay::Rtos);
        self.dirty = true;
    }

    pub(crate) fn open_cpp_toolchain(&mut self) {
        self.open_rtos_manager(Panel::Toolchain);
    }

    pub(crate) fn sdk_ready(&self, os: RtosKind) -> bool {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .unwrap_or_default();
        let lh = self.package_root();
        let env = |k: &str| std::env::var(k).ok();
        lowlvl_core::rtos::sdk::Probe {
            home: &home,
            lowlvl_home: &lh,
            env: &env,
        }
        .detect(os)
        .is_some()
    }

    /// Look for SDKs and target tools on a background thread. A folder on
    /// `PATH` that does not answer (a dead network drive) must never hold up
    /// the event loop, so the result, or a timeout, comes back as a message.
    fn rtos_detect(&mut self) {
        let st = &mut self.desk.rtos;
        if st.detecting {
            st.detect_again = true;
            return;
        }
        st.detecting = true;
        let lh = self.package_root();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let found = within(DETECT_LIMIT, move || detect_all(&lh));
            let _ = tx.send(crate::msg::AppEvent::Rtos(RtosMsg::Detected(
                found.map(Box::new),
            )));
        });
    }

    /// Find FreeRTOSConfig.h or prj.conf in the open project.
    fn rtos_load_doc(&mut self) {
        let root = self.project.as_ref().map(|p| p.root.clone());
        self.desk.rtos.doc = root.and_then(|r| load_doc(&r));
    }

    /// Feed a line of a running program's output to the inspector.
    pub(crate) fn rtos_feed_line(&mut self, line: &str) {
        if self.desk.rtos.feed_line(line) && matches!(self.overlays.last(), Some(Overlay::Rtos)) {
            self.dirty = true;
        }
    }

    pub(crate) fn rtos_feed_bytes(&mut self, bytes: &[u8]) {
        if self.desk.rtos.feed_bytes(bytes) && matches!(self.overlays.last(), Some(Overlay::Rtos)) {
            self.dirty = true;
        }
    }

    pub(crate) fn rtos_message(&mut self, msg: RtosMsg) {
        match msg {
            RtosMsg::StepsDone(AfterSteps::Toolchains) => crate::detect_toolchains(self),
            RtosMsg::StepsDone(AfterSteps::Rtos) => self.rtos_detect(),
            RtosMsg::Freertos(Ok(p)) => {
                self.rtos_detect();
                self.desk.rtos.message = format!(
                    "✔ FreeRTOS {} installed in {}",
                    lowlvl_engine::rtos::FREERTOS_VERSION,
                    p.display()
                );
            }
            RtosMsg::Freertos(Err(e)) | RtosMsg::Portable(Err(e)) => {
                self.desk.rtos.message = format!("✖ {e}");
            }
            RtosMsg::Portable(Ok(id)) => {
                crate::detect_toolchains(self);
                self.desk.rtos.message = format!(
                    "✔ {id} installed in {}",
                    lowlvl_engine::cpp::toolchains_dir(&self.package_root()).display()
                );
            }
            RtosMsg::Progress(text) => self.desk.rtos.message = text,
            RtosMsg::Detected(found) => {
                let st = &mut self.desk.rtos;
                st.detecting = false;
                match found {
                    Some(d) => st.found = Some(*d),
                    None => {
                        st.message = format!(
                            "⚠ Detection gave up after {} s: a folder on PATH is not answering. [R] tries again.",
                            DETECT_LIMIT.as_secs()
                        );
                    }
                }
                if std::mem::take(&mut st.detect_again) {
                    self.rtos_detect();
                }
            }
        }
        self.dirty = true;
    }

    // ---- rows -------------------------------------------------------------

    fn catalog_rows(&self) -> Vec<&'static lowlvl_core::rtos::Board> {
        let st = &self.desk.rtos;
        let fqbns: Vec<String> = if st.my_only {
            self.my_boards()
                .boards
                .into_iter()
                .map(|b| b.fqbn)
                .collect()
        } else {
            Vec::new()
        };
        Catalog::bundled().query(&Filter {
            text: &st.query,
            rtos: st.os_filter,
            fqbns: st.my_only.then_some(fqbns.as_slice()),
        })
    }

    fn toolchain_rows(&self) -> Vec<(String, String, bool)> {
        let Some(tc) = &self.toolchains else {
            return vec![("Detecting toolchains…".into(), String::new(), false)];
        };
        let mut rows: Vec<(String, String, bool)> = lowlvl_engine::cpp::status(tc)
            .into_iter()
            .map(|s| {
                let found = s.path.is_some();
                (
                    format!(
                        "{} {:<13} {}",
                        if found { "✔" } else { "✕" },
                        s.tool.id,
                        s.tool.purpose
                    ),
                    match (&s.path, &s.version) {
                        (Some(p), Some(v)) => format!("{v} · {}", p.display()),
                        (Some(p), None) => p.display().to_string(),
                        _ => "not found".into(),
                    },
                    found,
                )
            })
            .collect();
        let os = lowlvl_engine::doctor::Os::detect();
        let missing = lowlvl_engine::cpp::missing(tc, os);
        if missing.is_empty() {
            rows.push((
                "✔ Everything for C/C++ projects is installed.".into(),
                String::new(),
                true,
            ));
        } else {
            for plan in lowlvl_engine::cpp::install_plans(os, &missing) {
                rows.push((
                    format!("⤓ Install {}", plan.tool),
                    plan.display_command(),
                    false,
                ));
            }
            if !portable_for_host().is_empty() {
                rows.push((
                    "⤓ Portable CMake + Ninja (no admin)".into(),
                    format!(
                        "verified downloads into {}",
                        lowlvl_engine::cpp::toolchains_dir(&self.package_root()).display()
                    ),
                    false,
                ));
            }
        }
        rows
    }

    fn transport_rows(&self) -> Vec<(String, String)> {
        let found = self.desk.rtos.found.as_ref();
        let have = |n: &str| found.is_some_and(|d| d.tools.contains(&n));
        let m = self.project.as_ref().and_then(|p| p.manifest.as_ref());
        let current = m.and_then(|m| m.project.transport);
        let ssh = m.and_then(|m| m.project.ssh_target.clone());
        let probes: Vec<&str> = ["probe-rs", "openocd", "pyocd"]
            .into_iter()
            .filter(|p| have(p))
            .collect();
        let qemu: Vec<&str> = [
            "qemu-system-x86_64",
            "qemu-system-aarch64",
            "qemu-system-arm",
            "qemu-system-riscv64",
        ]
        .into_iter()
        .filter(|p| have(p))
        .collect();
        Transport::ALL
            .iter()
            .map(|t| {
                let mark = if current == Some(*t) { "●" } else { "○" };
                let detail = match t {
                    Transport::Usb => format!("{} serial port(s) · arduino-cli / west flash / esptool", self.ports.len()),
                    Transport::Probe | Transport::Sim if found.is_none() => {
                        "looking for tools…".into()
                    }
                    Transport::Probe if probes.is_empty() => "no probe tool found · install probe-rs, OpenOCD or pyOCD".into(),
                    Transport::Probe => format!("found {}", probes.join(", ")),
                    Transport::Ssh => format!(
                        "{} · [E] edits user@host{}",
                        ssh.as_deref().unwrap_or("no target set"),
                        if found.is_none() || have("ssh") { "" } else { " · ssh not found" }
                    ),
                    Transport::Sim if qemu.is_empty() => "native simulator (FreeRTOS POSIX/Win32, Zephyr native_sim) · QEMU not found".into(),
                    Transport::Sim => format!("native simulator · {}", qemu.join(", ")),
                };
                (format!("{mark} {}", t.label()), detail)
            })
            .collect()
    }

    fn kernel_rows(&self) -> Vec<(String, String, String)> {
        match &self.desk.rtos.doc {
            Some(KernelDoc::FreeRtos { cfg, cmake, .. }) => {
                let mut rows: Vec<(String, String, String)> = freertos::FIELDS
                    .iter()
                    .map(|f| (f.label.to_string(), cfg.value(f), f.help.to_string()))
                    .collect();
                if let Some((_, text)) = cmake
                    && let Some(h) = freertos::cmake_heap(text)
                {
                    let help = freertos::HEAP_SCHEMES
                        .iter()
                        .find(|(n, _)| *n == h)
                        .map_or("", |(_, d)| d);
                    rows.push((
                        "Heap scheme (CMake FREERTOS_HEAP)".into(),
                        format!("heap_{h}"),
                        help.to_string(),
                    ));
                }
                rows
            }
            Some(KernelDoc::Zephyr { conf, overlay, .. }) => {
                let mut rows: Vec<(String, String, String)> = kconfig::OPTIONS
                    .iter()
                    .map(|o| (o.label.to_string(), conf.value(o), o.help.to_string()))
                    .collect();
                for (name, _) in kconfig::OVERLAY_SNIPPETS {
                    rows.push((
                        format!("+ Overlay snippet: {name}"),
                        "Enter appends".into(),
                        format!("Appends to {}", overlay.display()),
                    ));
                }
                rows
            }
            None => Vec::new(),
        }
    }

    fn row_count(&self) -> usize {
        match self.desk.rtos.panel {
            Panel::Toolchain => self.toolchain_rows().len(),
            Panel::Catalog => self.catalog_rows().len(),
            Panel::Setup => RtosKind::ALL.len(),
            Panel::Kernel => self.kernel_rows().len(),
            Panel::Tasks => self.desk.rtos.tasks.rows().len(),
            Panel::Trace => self.desk.rtos.timeline.lanes.len(),
            Panel::Targets => Transport::ALL.len(),
        }
    }

    // ---- keys -------------------------------------------------------------

    pub(crate) fn rtos_typing(&self) -> bool {
        self.desk.rtos.search || self.desk.rtos.edit.is_some()
    }

    pub(crate) fn rtos_key(&mut self, k: &KeyEvent) -> Option<Overlay> {
        let keep = Some(Overlay::Rtos);
        if let Some((row, mut input)) = self.desk.rtos.edit.take() {
            match input.handle(k) {
                crate::widgets::InputResult::Submit => {
                    self.rtos_commit(row, input.text.trim().to_string())
                }
                crate::widgets::InputResult::Cancel => {}
                _ => self.desk.rtos.edit = Some((row, input)),
            }
            return keep;
        }
        // Ctrl+F is not F. (AltGr arrives as Ctrl+Alt and does type.)
        if matches!(k.code, K::Char(_)) && has_control(k) && !has_alt(k) {
            return keep;
        }
        let st = &mut self.desk.rtos;
        if st.search {
            match k.code {
                K::Esc => {
                    st.search = false;
                    st.query.clear();
                }
                K::Enter => st.search = false,
                K::Backspace => {
                    st.query.pop();
                }
                K::Char(c) if st.query.len() < 64 && !c.is_control() => st.query.push(c),
                _ => {}
            }
            st.sel = 0;
            st.scroll = 0;
            return keep;
        }
        let n = self.row_count();
        let st = &mut self.desk.rtos;
        let panel = st.panel;
        let step_panel = |st: &mut RtosState, d: isize| {
            let i = (st.panel.index() as isize + d).rem_euclid(Panel::ALL.len() as isize) as usize;
            st.panel = Panel::ALL[i];
            st.sel = 0;
            st.scroll = 0;
        };
        match k.code {
            K::Esc => return None,
            K::Tab => step_panel(st, 1),
            K::BackTab => step_panel(st, -1),
            // Plain arrows always change panel, on every panel. Panning the
            // trace has its own keys, so nothing can trap the arrows.
            K::Left
                if panel == Panel::Trace
                    && k.modifiers
                        .contains(ratatui::crossterm::event::KeyModifiers::SHIFT) =>
            {
                self.trace_pan(-0.25)
            }
            K::Right
                if panel == Panel::Trace
                    && k.modifiers
                        .contains(ratatui::crossterm::event::KeyModifiers::SHIFT) =>
            {
                self.trace_pan(0.25)
            }
            K::Char('h' | 'H') if panel == Panel::Trace => self.trace_pan(-0.25),
            K::Char('l' | 'L') if panel == Panel::Trace => self.trace_pan(0.25),
            K::Left => step_panel(st, -1),
            K::Right => step_panel(st, 1),
            K::Up => st.sel = st.sel.saturating_sub(1),
            K::Down => st.sel = (st.sel + 1).min(n.saturating_sub(1)),
            K::PageUp => st.sel = st.sel.saturating_sub(10),
            K::PageDown => st.sel = (st.sel + 10).min(n.saturating_sub(1)),
            K::Home => st.sel = 0,
            K::End => st.sel = n.saturating_sub(1),
            K::Char('1') => {
                self.overlays.retain(|o| !matches!(o, Overlay::Rtos));
                self.show_libraries();
                return None;
            }
            K::Char('2') => {
                self.overlays.retain(|o| !matches!(o, Overlay::Rtos));
                self.show_packages();
                return None;
            }
            K::Char('/') if panel == Panel::Catalog => st.search = true,
            K::Char('f' | 'F') if panel == Panel::Catalog => {
                st.os_filter = match st.os_filter {
                    None => Some(RtosKind::ALL[0]),
                    Some(os) => RtosKind::ALL
                        .iter()
                        .position(|o| *o == os)
                        .and_then(|i| RtosKind::ALL.get(i + 1).copied()),
                };
                st.sel = 0;
            }
            K::Char('m' | 'M') if panel == Panel::Catalog => {
                st.my_only = !st.my_only;
                st.sel = 0;
            }
            K::Char('r' | 'R') => {
                self.rtos_detect();
                self.rtos_load_doc();
                if panel == Panel::Toolchain {
                    crate::detect_toolchains(self);
                }
                self.desk.rtos.message = "Detection refreshed.".into();
            }
            K::Char('o' | 'O') if panel == Panel::Setup => {
                let os = RtosKind::ALL[st.sel.min(3)];
                let url = match os {
                    RtosKind::Qnx => lowlvl_engine::rtos::QNX_URL,
                    RtosKind::Vxworks => lowlvl_engine::rtos::VXWORKS_URL,
                    RtosKind::Zephyr => "https://docs.zephyrproject.org/latest/",
                    RtosKind::Freertos => "https://www.freertos.org/",
                };
                self.open_url(url, &format!("opened {url}"));
            }
            K::Char('c' | 'C') if panel == Panel::Tasks || panel == Panel::Trace => {
                st.tasks.clear();
                st.timeline = Timeline::default();
                st.view = None;
            }
            K::Char('+' | '=') if panel == Panel::Trace => self.trace_zoom(0.5, None),
            K::Char('-') if panel == Panel::Trace => self.trace_zoom(2.0, None),
            K::Char('0') if panel == Panel::Trace => self.desk.rtos.view = None,
            K::Char('e' | 'E') if panel == Panel::Targets => {
                let cur = self
                    .project
                    .as_ref()
                    .and_then(|p| p.manifest.as_ref())
                    .and_then(|m| m.project.ssh_target.clone())
                    .unwrap_or_default();
                self.desk.rtos.edit = Some((usize::MAX, LineInput::new(&cur)));
            }
            K::Char('n' | 'N') if panel == Panel::Catalog => self.new_project_wizard(),
            K::Enter => self.rtos_enter(),
            _ => {}
        }
        keep
    }

    fn rtos_enter(&mut self) {
        let sel = self.desk.rtos.sel;
        match self.desk.rtos.panel {
            Panel::Toolchain => self.toolchain_enter(sel),
            Panel::Catalog => {
                let Some(b) = self.catalog_rows().get(sel).copied() else {
                    return;
                };
                match self.desk.rtos.os_filter {
                    Some(os) => {
                        self.wizard_pick(crate::overlays::PickerKind::NewBoard(os), b.id.clone())
                    }
                    None => {
                        let mut text = format!(
                            "{} · {} · {}\nCPU: {}\nMMU: {}\nFlash {} · RAM {} · probe: {}\n\n",
                            b.vendor,
                            b.kind.label(),
                            b.arch,
                            b.cpu,
                            if b.mmu { "yes" } else { "no" },
                            b.flash,
                            b.ram,
                            b.probe
                        );
                        for os in RtosKind::ALL {
                            let line = match (b.support(os), b.eligibility(os)) {
                                (_, Eligibility::No(_)) => format!("✕ {}: no MMU", os.label()),
                                (Some(s), _) => format!(
                                    "✔ {} ({}) · target {} · {}",
                                    os.label(),
                                    s.status.label(),
                                    s.target,
                                    s.note
                                ),
                                (None, _) => format!("– {}: not in the catalog", os.label()),
                            };
                            text.push_str(&line);
                            text.push('\n');
                        }
                        if !b.mmu {
                            text.push('\n');
                            text.push_str(lowlvl_core::rtos::catalog::MMU_NOTE);
                        }
                        text.push_str("\n\nPress F to filter by an RTOS, then Enter on a board to create a project for it.");
                        self.overlays.push(Overlay::Info {
                            title: b.name.clone(),
                            text,
                            scroll: 0,
                        });
                    }
                }
            }
            Panel::Setup => {
                let os = RtosKind::ALL[sel.min(3)];
                self.setup_enter(os);
            }
            Panel::Kernel => self.kernel_enter(sel),
            Panel::Targets => self.set_transport(Transport::ALL[sel.min(3)]),
            Panel::Tasks | Panel::Trace => {}
        }
    }

    fn toolchain_enter(&mut self, sel: usize) {
        let Some(tc) = self.toolchains.clone() else {
            return;
        };
        let n_tools = lowlvl_engine::cpp::DEVTOOLS.len();
        if sel < n_tools {
            return;
        }
        let os = lowlvl_engine::doctor::Os::detect();
        let missing = lowlvl_engine::cpp::missing(&tc, os);
        let plans = lowlvl_engine::cpp::install_plans(os, &missing);
        let i = sel - n_tools;
        if let Some(plan) = plans.get(i) {
            let privilege = if plan.steps.iter().any(|s| s.program == "sudo") {
                "\nThis uses `sudo -n` only: it never asks for or reads a password. If sudo needs one, the command fails without installing; run it in a terminal instead."
            } else {
                ""
            };
            self.overlays.push(Overlay::Confirm {
                title: format!("[Y]/[N] Install {}?", plan.tool),
                body: format!("Run this exact command?\n{}\nOutput streams into the install window.{privilege}", plan.display_command()),
                kind: ConfirmKind::DoctorInstall(Box::new(plan.clone())),
            });
        } else if i == plans.len() && !missing.is_empty() {
            let tools = portable_for_host();
            if tools.is_empty() {
                return;
            }
            let body = tools
                .iter()
                .map(|t| {
                    (
                        format!("{} {}", t.id, t.version),
                        format!(
                            "{} · {:.1} MB · SHA-256 {}… · {}",
                            t.provides,
                            t.size as f64 / 1e6,
                            &t.sha256[..12],
                            t.url()
                        ),
                    )
                })
                .chain([(
                    "Into".to_string(),
                    format!(
                        "{} (no admin rights; the archives are deleted after unpacking)",
                        lowlvl_engine::cpp::toolchains_dir(&self.package_root()).display()
                    ),
                )])
                .collect();
            self.overlays.push(Overlay::Install {
                title: "Download portable C/C++ build tools?".into(),
                body,
                then: InstallThen::CppPortable(tools.iter().map(|t| t.id.to_string()).collect()),
            });
        }
    }

    fn setup_enter(&mut self, os: RtosKind) {
        let Some(found) = &self.desk.rtos.found else {
            self.desk.rtos.message = "Still looking for installed SDKs, one moment…".into();
            return;
        };
        let installed = found.sdks.iter().any(|(o, s)| *o == os && s.is_some());
        match os {
            RtosKind::Freertos if !installed => {
                self.overlays.push(Overlay::Install {
                    title: format!(
                        "Install FreeRTOS {}?",
                        lowlvl_engine::rtos::FREERTOS_VERSION
                    ),
                    body: vec![
                        (
                            "Kernel".into(),
                            format!(
                                "FreeRTOS-Kernel {} (MIT licence)",
                                lowlvl_engine::rtos::FREERTOS_VERSION
                            ),
                        ),
                        ("From".into(), lowlvl_engine::rtos::FREERTOS_ZIP.to_string()),
                        (
                            "Size".into(),
                            format!(
                                "{:.1} MB, SHA-256 verified",
                                lowlvl_engine::rtos::FREERTOS_SIZE as f64 / 1e6
                            ),
                        ),
                        (
                            "Into".into(),
                            lowlvl_core::rtos::sdk::freertos_dir(&self.package_root())
                                .display()
                                .to_string(),
                        ),
                        (
                            "Templates".into(),
                            "MCU CMake, Arduino_FreeRTOS sketch, POSIX/Win32 simulator".into(),
                        ),
                    ],
                    then: InstallThen::Freertos,
                });
            }
            RtosKind::Zephyr if !installed => {
                let cat = Catalog::bundled();
                let mut boards: Vec<&lowlvl_core::rtos::Board> = self
                    .my_boards()
                    .boards
                    .iter()
                    .filter_map(|b| cat.by_fqbn(&b.fqbn))
                    .filter(|b| b.support(RtosKind::Zephyr).is_some())
                    .collect();
                if let Some(sim) = cat.get(if cfg!(target_os = "linux") {
                    "native_sim"
                } else {
                    "qemu_cortex_m3"
                }) {
                    boards.push(sim);
                }
                boards.dedup_by(|a, b| a.id == b.id);
                let python = lowlvl_engine::toolchain::which_in(
                    if cfg!(windows) { "python" } else { "python3" },
                    std::env::var_os("PATH").as_deref(),
                    &[],
                );
                let Some(python) = python else {
                    self.desk.rtos.message = "Zephyr needs Python 3.10+ — install it (Environment Doctor shows how), then press Enter again.".into();
                    return;
                };
                let steps = lowlvl_engine::rtos::zephyr_install_steps(
                    &self.package_root(),
                    &python,
                    &boards,
                );
                let names: Vec<String> = boards.iter().map(|b| b.name.clone()).collect();
                let mut body = vec![
                    (
                        "Zephyr".to_string(),
                        format!(
                            "{} with SDK {} (Apache-2.0)",
                            lowlvl_engine::rtos::ZEPHYR_VERSION,
                            lowlvl_engine::rtos::ZEPHYR_SDK_VERSION
                        ),
                    ),
                    ("Boards".into(), names.join(", ")),
                    (
                        "Into".into(),
                        lowlvl_core::rtos::sdk::zephyr_workspace(&self.package_root())
                            .display()
                            .to_string(),
                    ),
                    (
                        "Size".into(),
                        "about 1–3 GB: only the HALs and toolchains for these boards".into(),
                    ),
                ];
                for (i, s) in steps.iter().enumerate() {
                    body.push((format!("{}.", i + 1), s.display()));
                }
                self.overlays.push(Overlay::Install {
                    title: "Install Zephyr?".into(),
                    body,
                    then: InstallThen::Zephyr(boards.iter().map(|b| b.id.clone()).collect()),
                });
            }
            RtosKind::Qnx | RtosKind::Vxworks if !installed => {
                self.overlays.push(Overlay::Info {
                    title: format!("{} setup · [O] opens the download page", os.label()),
                    text: wizard_text(os),
                    scroll: 0,
                });
            }
            _ => {
                let sdk = self
                    .desk
                    .rtos
                    .found
                    .iter()
                    .flat_map(|d| &d.sdks)
                    .find(|(o, _)| *o == os)
                    .and_then(|(_, s)| s.clone());
                if let Some(s) = sdk {
                    let mut text = format!(
                        "{}\nRoot: {}\n{}{}",
                        os.label(),
                        s.root.display(),
                        s.version
                            .map(|v| format!("Version: {v}\n"))
                            .unwrap_or_default(),
                        s.compiler
                            .map(|c| format!("Compiler: {}\n", c.display()))
                            .unwrap_or_default()
                    );
                    for n in s.notes {
                        text.push_str(&format!("• {n}\n"));
                    }
                    text.push_str(&format!("\nLicence: {}", os.license()));
                    self.overlays.push(Overlay::Info {
                        title: format!("{} is set up", os.short()),
                        text,
                        scroll: 0,
                    });
                }
            }
        }
    }

    /// `[Y]` on an RTOS or toolchain install prompt.
    pub(crate) fn rtos_install(&mut self, then: InstallThen) {
        let home = self.package_root();
        let tx = self.tx.clone();
        match then {
            InstallThen::Freertos => {
                self.desk.rtos.message = format!(
                    "Downloading FreeRTOS {}…",
                    lowlvl_engine::rtos::FREERTOS_VERSION
                );
                tokio::spawn(async move {
                    let ptx = tx.clone();
                    let r = lowlvl_engine::rtos::install_freertos(&home, move |done, total| {
                        if total > 0 && done % (512 * 1024) < 65_536 {
                            let _ = ptx.send(crate::msg::AppEvent::Rtos(RtosMsg::Progress(
                                format!("Downloading FreeRTOS… {}%", done * 100 / total),
                            )));
                        }
                    })
                    .await;
                    let _ = tx.send(crate::msg::AppEvent::Rtos(RtosMsg::Freertos(r)));
                });
            }
            InstallThen::Zephyr(ids) => {
                let cat = Catalog::bundled();
                let boards: Vec<&lowlvl_core::rtos::Board> =
                    ids.iter().filter_map(|i| cat.get(i)).collect();
                let python = lowlvl_engine::toolchain::which_in(
                    if cfg!(windows) { "python" } else { "python3" },
                    std::env::var_os("PATH").as_deref(),
                    &[],
                );
                if let Some(python) = python {
                    let steps = lowlvl_engine::rtos::zephyr_install_steps(&home, &python, &boards);
                    self.run_steps("Install Zephyr", steps, Some(AfterSteps::Rtos));
                }
            }
            InstallThen::CppPortable(ids) => {
                let tools: Vec<_> = portable_for_host()
                    .into_iter()
                    .filter(|t| ids.iter().any(|i| i == t.id))
                    .collect();
                self.desk.rtos.message = "Downloading portable build tools…".into();
                tokio::spawn(async move {
                    for t in tools {
                        let ptx = tx.clone();
                        let id = t.id;
                        let r =
                            lowlvl_engine::cpp::install_portable(&t, &home, move |done, total| {
                                if total > 0 && done % (1024 * 1024) < 65_536 {
                                    let _ =
                                        ptx.send(crate::msg::AppEvent::Rtos(RtosMsg::Progress(
                                            format!("Downloading {id}… {}%", done * 100 / total),
                                        )));
                                }
                            })
                            .await
                            .map(|_| format!("{} {}", t.id, t.version));
                        let failed = r.is_err();
                        let _ = tx.send(crate::msg::AppEvent::Rtos(RtosMsg::Portable(r)));
                        if failed {
                            break;
                        }
                    }
                });
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn kernel_enter(&mut self, sel: usize) {
        let Some(doc) = &mut self.desk.rtos.doc else {
            return;
        };
        match doc {
            KernelDoc::FreeRtos { cfg, cmake, path } => {
                if let Some(f) = freertos::FIELDS.get(sel) {
                    match f.kind {
                        FieldKind::Bool => {
                            let v = if cfg.value(f) == "1" { "0" } else { "1" };
                            let r = cfg.set(f.key, v).and_then(|()| {
                                std::fs::write(&*path, cfg.render()).map_err(|e| e.to_string())
                            });
                            self.desk.rtos.message = match r {
                                Ok(()) => format!("{} = {v} saved", f.key),
                                Err(e) => format!("✖ {e}"),
                            };
                        }
                        FieldKind::Choice(list) => {
                            let cur = cfg.value(f);
                            let i = list
                                .iter()
                                .position(|c| *c == cur)
                                .map_or(0, |i| (i + 1) % list.len());
                            let r = cfg.set(f.key, list[i]).and_then(|()| {
                                std::fs::write(&*path, cfg.render()).map_err(|e| e.to_string())
                            });
                            self.desk.rtos.message = match r {
                                Ok(()) => format!("{} = {} saved", f.key, list[i]),
                                Err(e) => format!("✖ {e}"),
                            };
                        }
                        FieldKind::Int { .. } => {
                            let v = cfg.value(f);
                            self.desk.rtos.edit = Some((sel, LineInput::new(&v)));
                        }
                    }
                } else if let Some((p, text)) = cmake
                    && let Some(h) = freertos::cmake_heap(text)
                {
                    let schemes: Vec<u8> = freertos::HEAP_SCHEMES.iter().map(|(n, _)| *n).collect();
                    let next = schemes
                        .iter()
                        .position(|n| *n == h)
                        .map_or(schemes[0], |i| schemes[(i + 1) % schemes.len()]);
                    match freertos::set_cmake_heap(text, next).and_then(|t| {
                        std::fs::write(&*p, &t)
                            .map(|()| t)
                            .map_err(|e| e.to_string())
                    }) {
                        Ok(t) => {
                            *text = t;
                            self.desk.rtos.message =
                                format!("FREERTOS_HEAP {next} saved (rebuild to apply)");
                        }
                        Err(e) => self.desk.rtos.message = format!("✖ {e}"),
                    }
                }
            }
            KernelDoc::Zephyr {
                conf,
                path,
                overlay,
            } => {
                if let Some(o) = kconfig::OPTIONS.get(sel) {
                    match o.kind {
                        OptKind::Bool => {
                            let v = if conf.value(o) == "y" { "n" } else { "y" };
                            let r = conf.set(o.key, v).and_then(|()| {
                                std::fs::write(&*path, conf.render()).map_err(|e| e.to_string())
                            });
                            self.desk.rtos.message = match r {
                                Ok(()) => format!("{}={v} saved", o.key),
                                Err(e) => format!("✖ {e}"),
                            };
                        }
                        OptKind::Int { .. } => {
                            let v = conf.value(o);
                            self.desk.rtos.edit = Some((sel, LineInput::new(&v)));
                        }
                    }
                } else if let Some((name, snippet)) =
                    kconfig::OVERLAY_SNIPPETS.get(sel - kconfig::OPTIONS.len())
                {
                    let old = std::fs::read_to_string(&*overlay).unwrap_or_default();
                    let new = kconfig::append_snippet(&old, snippet);
                    self.desk.rtos.message = match std::fs::write(&*overlay, new) {
                        Ok(()) => format!("{name} snippet added to {}", overlay.display()),
                        Err(e) => format!("✖ {}: {e}", overlay.display()),
                    };
                }
            }
        }
        self.dirty = true;
    }

    /// Enter in an edit field (kernel number or SSH target).
    fn rtos_commit(&mut self, row: usize, value: String) {
        if row == usize::MAX {
            let ok = value.is_empty()
                || (value.len() <= 255
                    && !value.starts_with('-')
                    && value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "@.-_:[]".contains(c)));
            if !ok {
                self.desk.rtos.message = "✖ use user@host or user@host:port".into();
                return;
            }
            let r = self.write_project_keys(&[(
                "ssh_target",
                (!value.is_empty()).then_some(value.as_str()),
            )]);
            self.desk.rtos.message = match r {
                Ok(()) => "SSH target saved in lowlvl.toml".into(),
                Err(e) => format!("✖ {e}"),
            };
            return;
        }
        let Some(doc) = &mut self.desk.rtos.doc else {
            return;
        };
        let r = match doc {
            KernelDoc::FreeRtos { cfg, path, .. } => match freertos::FIELDS.get(row) {
                Some(f) => cfg
                    .set(f.key, &value)
                    .and_then(|()| std::fs::write(&*path, cfg.render()).map_err(|e| e.to_string())),
                None => Ok(()),
            },
            KernelDoc::Zephyr { conf, path, .. } => match kconfig::OPTIONS.get(row) {
                Some(o) => conf.set(o.key, &value).and_then(|()| {
                    std::fs::write(&*path, conf.render()).map_err(|e| e.to_string())
                }),
                None => Ok(()),
            },
        };
        self.desk.rtos.message = match r {
            Ok(()) => format!("{value} saved (rebuild to apply)"),
            Err(e) => format!("✖ {e}"),
        };
    }

    fn write_project_keys(&mut self, pairs: &[(&str, Option<&str>)]) -> Result<(), String> {
        let root = self
            .project
            .as_ref()
            .map(|p| p.root.clone())
            .ok_or("open an RTOS project first")?;
        let path = root.join(lowlvl_core::manifest::MANIFEST_FILE);
        let text = std::fs::read_to_string(&path).map_err(|_| {
            "this project has no lowlvl.toml (create it with New Project)".to_string()
        })?;
        let out = lowlvl_core::manifest::set_project_keys(&text, pairs);
        let m = lowlvl_core::manifest::Manifest::parse(&out)?;
        std::fs::write(&path, out).map_err(|e| e.to_string())?;
        if let Some(p) = &mut self.project {
            p.manifest = Some(m);
        }
        self.desk.mode_cache.clear();
        Ok(())
    }

    fn set_transport(&mut self, t: Transport) {
        let r = self.write_project_keys(&[("transport", Some(t.id()))]);
        self.desk.rtos.message = match r {
            Ok(()) => format!("Transport: {} (saved in lowlvl.toml)", t.label()),
            Err(e) => format!("✖ {e}"),
        };
    }

    fn trace_zoom(&mut self, factor: f64, at: Option<f64>) {
        let st = &mut self.desk.rtos;
        let Some((lo, hi)) = st.timeline.bounds() else {
            return;
        };
        let (a, b) = st.view.unwrap_or((lo, hi));
        let w = (b - a).max(1.0);
        let c = at.unwrap_or((a + b) / 2.0).clamp(a, b);
        let nw = (w * factor).clamp(10.0, (hi - lo).max(10.0));
        let left = c - (c - a) / w * nw;
        let mut v = (left.max(lo), (left + nw).min(hi.max(lo + 10.0)));
        if v.1 - v.0 < nw {
            v = ((v.1 - nw).max(lo), v.1);
        }
        st.view = if v.1 - v.0 >= hi - lo { None } else { Some(v) };
    }

    pub(crate) fn trace_pan(&mut self, frac: f64) {
        let st = &mut self.desk.rtos;
        let Some((lo, hi)) = st.timeline.bounds() else {
            return;
        };
        let Some((a, b)) = st.view else { return };
        let w = b - a;
        if w >= hi - lo {
            // old events were dropped since the zoom: all that is left fits
            st.view = None;
            return;
        }
        let left = (a + w * frac).min(hi - w).max(lo);
        st.view = Some((left, left + w));
    }

    // ---- mouse ------------------------------------------------------------

    pub(crate) fn rtos_click(&mut self, x: u16, y: u16) {
        let hit = self
            .desk
            .rtos
            .hits
            .iter()
            .find(|(r, _)| r.contains((x, y).into()))
            .map(|(_, h)| *h);
        match hit {
            Some(Hit::Section(n @ (1 | 2))) => {
                // an open search or text field would swallow the digit
                self.desk.rtos.search = false;
                self.desk.rtos.edit = None;
                self.key_click(K::Char(if n == 1 { '1' } else { '2' }));
            }
            Some(Hit::Section(_)) => {}
            Some(Hit::Panel(p)) => {
                let st = &mut self.desk.rtos;
                st.panel = p;
                st.sel = 0;
                st.scroll = 0;
                st.edit = None;
                st.search = false;
            }
            Some(Hit::Row(i)) => {
                if self.desk.rtos.sel == i {
                    self.rtos_enter();
                } else {
                    self.desk.rtos.sel = i;
                }
            }
            Some(Hit::Key(c)) => self.key_click(K::Char(c)),
            Some(Hit::Enter) => self.key_click(K::Enter),
            None => {}
        }
        self.dirty = true;
    }

    pub(crate) fn rtos_wheel(&mut self, x: u16, y: u16, down: bool) {
        let st = &self.desk.rtos;
        if st.panel == Panel::Trace && st.trace_area.contains((x, y).into()) {
            let a = st.trace_area;
            let at = st.timeline.bounds().map(|(lo, hi)| {
                let (v0, v1) = st.view.unwrap_or((lo, hi));
                v0 + (v1 - v0) * f64::from(x.saturating_sub(a.x)) / f64::from(a.width.max(1))
            });
            self.trace_zoom(if down { 1.25 } else { 0.8 }, at);
        } else {
            self.key_click(if down { K::Down } else { K::Up });
        }
        self.dirty = true;
    }

    pub(crate) fn rtos_hover(&mut self, x: u16, y: u16) -> bool {
        let st = &mut self.desk.rtos;
        let new =
            (st.panel == Panel::Trace && st.trace_area.contains((x, y).into())).then_some((x, y));
        let changed = new != st.hover;
        st.hover = new;
        changed
    }

    // ---- drawing ----------------------------------------------------------

    pub fn render_rtos(&mut self, f: &mut Frame, a: Rect) {
        if a.height < 12 || a.width < 40 {
            return;
        }
        let p = self.pal.clone();
        crate::hover::modal(f, a);
        f.render_widget(Block::default().style(p.base()), a);
        let rect = |x, y, w, h| Rect::new(x, y, w, h).intersection(a);
        let mut hits = Vec::new();
        let (sec, x) = crate::catalog::switcher(f, rect(0, 1, a.width, 1), 3, &p);
        hits.extend(sec.into_iter().map(|(r, n)| (r, Hit::Section(n))));
        let st = &self.desk.rtos;
        if st.panel == Panel::Catalog {
            let filter = format!(
                "  [/] Search {}{}  [F] RTOS: {}  [M] My Boards: {}",
                st.query,
                if st.search { "▏" } else { "" },
                st.os_filter.map_or("all", RtosKind::short),
                if st.my_only { "on" } else { "off" }
            );
            f.render_widget(
                Paragraph::new(filter).style(p.fg(Slot::UiAccent)),
                rect(x, 1, a.width.saturating_sub(x), 1),
            );
            hits.push((rect(x + 2, 1, 12, 1), Hit::Key('/')));
        }
        // panel tabs
        let mut spans = Vec::new();
        let mut px = 1u16;
        // Every panel stays reachable on a narrow terminal: short names first,
        // then a strip that scrolls with the active panel.
        let strip = |short: bool| {
            Panel::ALL.map(|p| format!("[{}]", if short { p.short() } else { p.label() }))
        };
        let fits = |l: &[String]| l.iter().map(|s| s.chars().count() + 1).sum::<usize>();
        let room = a.width as usize;
        let labels = Some(strip(false))
            .filter(|l| fits(l) <= room)
            .unwrap_or_else(|| strip(true));
        let mut first = 0;
        while first < st.panel.index() && fits(&labels[first..=st.panel.index()]) > room {
            first += 1;
        }
        for (panel, label) in Panel::ALL.into_iter().zip(labels).skip(first) {
            let w = label.chars().count() as u16;
            let r = rect(px, 2, w, 1);
            crate::hover::button(r);
            hits.push((r, Hit::Panel(panel)));
            let style = if panel == st.panel {
                p.bg(Slot::UiSelectionBg)
                    .patch(p.fg(Slot::UiAccent))
                    .add_modifier(Modifier::BOLD)
            } else {
                p.fg(Slot::UiTabInactiveFg)
            };
            spans.push(Span::raw(" "));
            spans.push(Span::styled(label, style));
            px += w + 1;
        }
        f.render_widget(Paragraph::new(Line::from(spans)), rect(0, 2, a.width, 1));
        let bottom = a.height - 3;
        let body = rect(0, 3, a.width, bottom.saturating_sub(3));
        let footer = match st.panel {
            Panel::Toolchain => {
                " [Enter] Install (asks [Y]/[N])   [R] Re-detect   Tab/←→ Panels   1 · 2 · 3 Sections   [Esc] Back"
            }
            Panel::Catalog => {
                " [Enter] Details / New project   [F] RTOS filter   [M] My Boards   [/] Search   [N] New Project   [Esc] Back"
            }
            Panel::Setup => {
                " [Enter] Install / Setup wizard   [O] Open website   [R] Re-detect   Tab/←→ Panels   [Esc] Back"
            }
            Panel::Kernel => {
                " [Enter] Toggle / Edit (saved at once)   [R] Reload file   Tab/←→ Panels   [Esc] Back"
            }
            Panel::Tasks => {
                " Live from ▶ Run output and the Serial Monitor   [C] Clear   Tab/←→ Panels   [Esc] Back"
            }
            Panel::Trace => {
                " [+/-] or wheel Zoom   [H/L] or Shift+←/→ Pan   [0] Fit   [C] Clear   Tab/←→ Panels   [Esc] Back"
            }
            Panel::Targets => {
                " [Enter] Use this transport   [E] Edit SSH target   [R] Re-detect   Tab/←→ Panels   [Esc] Back"
            }
        };
        f.render_widget(
            Paragraph::new(footer).style(p.fg(Slot::UiAccent)),
            rect(0, bottom, a.width, 1),
        );
        f.render_widget(
            Paragraph::new(crate::editor::view::clip(&st.message, a.width as usize))
                .style(p.fg(Slot::UiAccent2)),
            rect(0, bottom + 1, a.width, 1),
        );
        match st.panel {
            Panel::Toolchain => {
                let rows: Vec<(String, String, Style)> = self
                    .toolchain_rows()
                    .into_iter()
                    .map(|(l, d, ok)| {
                        (
                            l,
                            d,
                            if ok {
                                p.fg(Slot::UiOk)
                            } else {
                                p.fg(Slot::DiagWarning)
                            },
                        )
                    })
                    .collect();
                self.draw_list(
                    f,
                    body,
                    &p,
                    " C/C++ Toolchain · compilers, CMake, Ninja, debuggers, clangd ",
                    rows,
                    &mut hits,
                );
            }
            Panel::Catalog => {
                let boards = self.catalog_rows();
                let split = body.width * 52 / 100;
                let rows: Vec<(String, String, Style)> = boards
                    .iter()
                    .map(|b| {
                        let badges: String = RtosKind::ALL
                            .iter()
                            .map(|os| match (b.support(*os), b.eligibility(*os)) {
                                (_, Eligibility::No(_)) => "·",
                                (Some(_), _) => match os {
                                    RtosKind::Freertos => "F",
                                    RtosKind::Zephyr => "Z",
                                    RtosKind::Qnx => "Q",
                                    RtosKind::Vxworks => "V",
                                },
                                (None, _) => "·",
                            })
                            .collect();
                        (
                            format!("{badges} {}", b.name),
                            format!("{} · {}", b.kind.label(), b.arch),
                            p.base(),
                        )
                    })
                    .collect();
                let title = format!(
                    " Boards ({}) · F Z Q V = FreeRTOS Zephyr QNX VxWorks ",
                    rows.len()
                );
                self.draw_list(
                    f,
                    Rect {
                        width: split,
                        ..body
                    },
                    &p,
                    &title,
                    rows,
                    &mut hits,
                );
                let det = Rect::new(body.x + split, body.y, body.width - split, body.height);
                let blk = Block::bordered()
                    .title(" Details ")
                    .border_style(p.border(false));
                let inner = blk.inner(det);
                f.render_widget(blk, det);
                let mut lines: Vec<Line> = Vec::new();
                if let Some(b) = boards.get(self.desk.rtos.sel) {
                    lines.push(Line::styled(
                        b.name.clone(),
                        p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD),
                    ));
                    lines.push(Line::raw(format!(
                        "{} · {} · {}",
                        b.vendor,
                        b.kind.label(),
                        b.arch
                    )));
                    lines.push(Line::raw(format!("CPU {}", b.cpu)));
                    lines.push(Line::raw(format!(
                        "MMU {} · flash {} · RAM {}",
                        if b.mmu { "yes" } else { "no" },
                        b.flash,
                        b.ram
                    )));
                    lines.push(Line::raw(""));
                    for os in RtosKind::ALL {
                        let (text, st) = match (b.support(os), b.eligibility(os)) {
                            (_, Eligibility::No(_)) => (
                                format!("✕ {} — needs an MMU", os.short()),
                                p.fg(Slot::UiMuted),
                            ),
                            (Some(s), _) => (
                                format!("✔ {} · {} · {}", os.short(), s.status.label(), s.target),
                                p.fg(Slot::UiOk),
                            ),
                            (None, _) => (format!("– {}", os.short()), p.fg(Slot::UiMuted)),
                        };
                        lines.push(Line::styled(text, st));
                        if let Some(s) = b.support(os).filter(|s| !s.note.is_empty()) {
                            lines
                                .push(Line::styled(format!("    {}", s.note), p.fg(Slot::UiMuted)));
                        }
                    }
                    if !b.mmu || b.kind == Kind::Mcu {
                        lines.push(Line::raw(""));
                        for l in crate::catalog::wrap(
                            lowlvl_core::rtos::catalog::MMU_NOTE,
                            inner.width.saturating_sub(1) as usize,
                        ) {
                            lines.push(Line::styled(l, p.fg(Slot::UiMuted)));
                        }
                    }
                }
                f.render_widget(Paragraph::new(lines), inner);
            }
            Panel::Setup => {
                let rows = RtosKind::ALL
                    .iter()
                    .map(|os| {
                        let Some(found) = &self.desk.rtos.found else {
                            return (
                                format!("… {} · looking for it", os.label()),
                                os.license().to_string(),
                                p.base(),
                            );
                        };
                        let sdk = found
                            .sdks
                            .iter()
                            .find(|(o, _)| o == os)
                            .and_then(|(_, s)| s.as_ref());
                        let style = if sdk.is_some() {
                            p.fg(Slot::UiOk)
                        } else {
                            p.base()
                        };
                        (sdk_line(*os, sdk), os.license().to_string(), style)
                    })
                    .collect();
                self.draw_list(f, body, &p, " RTOS setup · FreeRTOS and Zephyr install here · QNX and VxWorks: free licence, never redistributed ", rows, &mut hits);
            }
            Panel::Kernel => {
                let title = match &self.desk.rtos.doc {
                    Some(KernelDoc::FreeRtos { path, .. })
                    | Some(KernelDoc::Zephyr { path, .. }) => format!(" {} ", path.display()),
                    None => " Kernel Config ".into(),
                };
                let mut rows: Vec<(String, String, Style)> = self
                    .kernel_rows()
                    .into_iter()
                    .map(|(l, v, _)| (l, v, p.base()))
                    .collect();
                if rows.is_empty() {
                    rows.push((
                        "No FreeRTOSConfig.h or prj.conf in the open project.".into(),
                        "New Project → RTOS creates one".into(),
                        p.fg(Slot::UiMuted),
                    ));
                }
                if let Some((row, input)) = &self.desk.rtos.edit
                    && let Some(r) = rows.get_mut(*row)
                {
                    r.1 = format!("{}▏  [Enter] save  [Esc] cancel", input.text);
                    r.2 = p.fg(Slot::UiAccent);
                }
                self.draw_list(f, body, &p, &title, rows, &mut hits);
                if let Some((_, _, help)) = self.kernel_rows().get(self.desk.rtos.sel) {
                    f.render_widget(
                        Paragraph::new(crate::editor::view::clip(help, a.width as usize))
                            .style(p.fg(Slot::UiMuted)),
                        rect(1, bottom.saturating_sub(1), a.width.saturating_sub(2), 1),
                    );
                }
            }
            Panel::Tasks => {
                let tasks = self.desk.rtos.tasks.clone();
                let sel = self.desk.rtos.sel;
                render_tasks(f, body, &p, &tasks, sel, &mut hits);
            }
            Panel::Trace => {
                let tl = self.desk.rtos.timeline.clone();
                let view = self.desk.rtos.view;
                let hover = self.desk.rtos.hover;
                self.desk.rtos.trace_area =
                    render_trace(f, body, &p, &tl, view, hover, self.desk.rtos.sel);
            }
            Panel::Targets => {
                let mut rows: Vec<(String, String, Style)> = self
                    .transport_rows()
                    .into_iter()
                    .map(|(l, d)| (l, d, p.base()))
                    .collect();
                if let Some((usize::MAX, input)) = &self.desk.rtos.edit
                    && let Some(r) = rows.get_mut(2)
                {
                    r.1 = format!("ssh target › {}▏  [Enter] save  [Esc] cancel", input.text);
                    r.2 = p.fg(Slot::UiAccent);
                }
                let list = Rect {
                    height: body.height.min(8),
                    ..body
                };
                self.draw_list(f, list, &p, " Host–Target profiles ", rows, &mut hits);
                let rest = Rect::new(
                    body.x,
                    body.y + list.height,
                    body.width,
                    body.height.saturating_sub(list.height),
                );
                let mut lines = vec![Line::styled(
                    "Commands for this project's target:",
                    p.fg(Slot::UiAccent),
                )];
                let m = self.project.as_ref().and_then(|pr| pr.manifest.as_ref());
                let os = m.and_then(|m| m.project.rtos);
                let board = m.and_then(|m| m.env.values().find_map(|e| e.board.clone()));
                let ssh = m.and_then(|m| m.project.ssh_target.clone());
                match (os, board.as_deref().and_then(|b| Catalog::bundled().get(b).or_else(|| Catalog::bundled().boards.iter().find(|x| x.rtos.iter().any(|s| s.target == b))))) {
                    (Some(os), Some(b)) => {
                        let exe = self.project.as_ref().map_or("app".to_string(), |p| p.name.clone());
                        for c in lowlvl_engine::rtos::target_commands(os, b, &exe, ssh.as_deref()) {
                            lines.push(Line::raw(format!("  {c}")));
                        }
                    }
                    _ => lines.push(Line::styled("  Open an RTOS project (New Project → RTOS) to see its flash, run and debug commands.", p.fg(Slot::UiMuted))),
                }
                f.render_widget(Paragraph::new(lines), rest);
            }
        }
        self.desk.rtos.hits = hits;
    }

    fn draw_list(
        &self,
        f: &mut Frame,
        area: Rect,
        p: &Palette,
        title: &str,
        rows: Vec<(String, String, Style)>,
        hits: &mut Vec<(Rect, Hit)>,
    ) {
        let blk = Block::bordered()
            .title(title.to_string())
            .border_style(p.border(true));
        let inner = blk.inner(area);
        f.render_widget(blk, area);
        if inner.height == 0 {
            return;
        }
        let h = inner.height as usize;
        let sel = self.desk.rtos.sel.min(rows.len().saturating_sub(1));
        let top = crate::widgets::scroll_to(sel, h);
        let lw = (inner.width as usize * 45 / 100)
            .max(24)
            .min(inner.width.saturating_sub(2) as usize);
        for (i, (l, d, st)) in rows.into_iter().enumerate().skip(top).take(h) {
            let y = inner.y + (i - top) as u16;
            let r = Rect::new(inner.x, y, inner.width, 1);
            crate::hover::item(r);
            hits.push((r, Hit::Row(i)));
            let base = p.row(i == sel, st);
            let text = format!(
                "{}{:<lw$} {}",
                crate::widgets::mark(i == sel),
                crate::editor::view::clip(&l, lw),
                crate::editor::view::clip(&d, (inner.width as usize).saturating_sub(lw + 3))
            );
            f.render_widget(Paragraph::new(text).style(base), r);
        }
    }
}

fn portable_for_host() -> Vec<lowlvl_engine::cpp::PortableTool> {
    lowlvl_engine::cpp::portable_tools(std::env::consts::OS, std::env::consts::ARCH)
}

fn load_doc(root: &Path) -> Option<KernelDoc> {
    for rel in [
        "FreeRTOSConfig.h",
        "include/FreeRTOSConfig.h",
        "src/FreeRTOSConfig.h",
        "config/FreeRTOSConfig.h",
    ] {
        let path = root.join(rel);
        if let Ok(text) = std::fs::read_to_string(&path) {
            let cm = root.join("CMakeLists.txt");
            let cmake = std::fs::read_to_string(&cm).ok().map(|t| (cm, t));
            return Some(KernelDoc::FreeRtos {
                path,
                cfg: FreeRtosConfig::parse(&text),
                cmake,
            });
        }
    }
    let path = root.join("prj.conf");
    let text = std::fs::read_to_string(&path).ok()?;
    Some(KernelDoc::Zephyr {
        path,
        conf: PrjConf::parse(&text),
        overlay: root.join("app.overlay"),
    })
}

/// Task Inspector table.
pub fn render_tasks(
    f: &mut Frame,
    area: Rect,
    p: &Palette,
    tasks: &TaskTable,
    sel: usize,
    hits: &mut Vec<(Rect, Hit)>,
) {
    let blk = Block::bordered()
        .title(format!(
            " Task Inspector · {} task(s) · {} update(s) ",
            tasks.rows().len(),
            tasks.updates
        ))
        .border_style(p.border(true));
    let inner = blk.inner(area);
    f.render_widget(blk, area);
    if inner.height < 2 || inner.width < 30 {
        return;
    }
    let rows = tasks.rows();
    if rows.is_empty() {
        let hint = [
            "No task data yet. Run a FreeRTOS/Zephyr program (▶ Run or the Serial Monitor) that prints:",
            "  lowlvl:task name=sensor state=blocked prio=3 stack=2048 used=812 cpu=4.2",
            "  or FreeRTOS vTaskList() / vTaskGetRunTimeStats(), or Zephyr's thread analyzer.",
            "The RTOS templates from New Project already print these lines.",
        ];
        f.render_widget(
            Paragraph::new(hint.join("\n")).style(p.fg(Slot::UiMuted)),
            inner,
        );
        return;
    }
    let name_w = (inner.width as usize).saturating_sub(48).clamp(8, 32);
    let header = format!(
        "  {:<name_w$} {:<10} {:>5} {:>18} {:>7}",
        "Name", "State", "Prio", "Stack used / HWM", "CPU %"
    );
    f.render_widget(
        Paragraph::new(header).style(p.fg(Slot::UiAccent).add_modifier(Modifier::BOLD)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    let h = inner.height as usize - 1;
    let sel = sel.min(rows.len() - 1);
    let top = crate::widgets::scroll_to(sel, h);
    for (i, t) in rows.iter().enumerate().skip(top).take(h) {
        let y = inner.y + 1 + (i - top) as u16;
        let r = Rect::new(inner.x, y, inner.width, 1);
        crate::hover::item(r);
        hits.push((r, Hit::Row(i)));
        let stack = match (t.stack_pct(), t.stack_used, t.stack_size, t.stack_free) {
            (Some(pct), Some(u), Some(s), _) => format!("{u}/{s} {pct:>3.0}%"),
            (Some(pct), _, _, _) => format!("{pct:>3.0}%"),
            (None, _, _, Some(free)) => format!("HWM {free} free"),
            _ => "—".into(),
        };
        let level = match t.stack_level() {
            StackLevel::Danger => p.fg(Slot::DiagError),
            StackLevel::Warn => p.fg(Slot::DiagWarning),
            StackLevel::Ok | StackLevel::Unknown => p.base(),
        };
        let base = p.row(i == sel, p.base());
        let line = Line::from(vec![
            Span::styled(
                format!(
                    "{}{:<name_w$} {:<10} {:>5} ",
                    crate::widgets::mark(i == sel),
                    crate::editor::view::clip(&t.name, name_w),
                    t.state.label(),
                    t.priority.map_or("—".into(), |v| v.to_string())
                ),
                base,
            ),
            Span::styled(format!("{stack:>18}"), p.row(i == sel, level)),
            Span::styled(
                format!(" {:>7}", t.cpu.map_or("—".into(), |c| format!("{c:.1}"))),
                base,
            ),
        ]);
        f.render_widget(Paragraph::new(line).style(base), r);
    }
}

/// Trace Timeline Gantt chart; returns the plot area (for the mouse).
pub fn render_trace(
    f: &mut Frame,
    area: Rect,
    p: &Palette,
    tl: &Timeline,
    view: Option<(f64, f64)>,
    hover: Option<(u16, u16)>,
    sel: usize,
) -> Rect {
    let blk = Block::bordered()
        .title(format!(
            " Trace Timeline · {} lane(s) · {} event(s) ",
            tl.lanes.len(),
            tl.events
        ))
        .border_style(p.border(true));
    let inner = blk.inner(area);
    f.render_widget(blk, area);
    let Some((lo, hi)) = tl.bounds() else {
        if inner.height > 0 {
            f.render_widget(
                Paragraph::new(
                    "No trace yet. Programs print `lowlvl:trace <µs> <in|out|block|ready|isr|isr_end> <task>` lines;\nthe FreeRTOS simulator template does this from trace hooks.",
                )
                .style(p.fg(Slot::UiMuted)),
                inner,
            );
        }
        return Rect::default();
    };
    if inner.height < 3 || inner.width < 24 {
        return Rect::default();
    }
    let (v0, v1) = view.unwrap_or((lo, hi));
    let span = (v1 - v0).max(1.0);
    let label_w = tl
        .lanes
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(4)
        .clamp(4, 16) as u16;
    let label_w = label_w + 2; // selection marker
    let plot = Rect::new(
        inner.x + label_w + 1,
        inner.y + 1,
        inner.width.saturating_sub(label_w + 1),
        inner.height - 2,
    );
    if plot.width == 0 {
        return Rect::default();
    }
    // axis
    let axis = format!(
        "{:.0} µs{:>w$}",
        v0,
        format!("{:.0} µs (span {:.0} µs)", v1, span),
        w = (plot.width as usize).saturating_sub(format!("{:.0} µs", v0).len())
    );
    f.render_widget(
        Paragraph::new(axis).style(p.fg(Slot::UiMuted)),
        Rect::new(plot.x, inner.y, plot.width, 1),
    );
    let spans = tl.visible(v0, v1);
    let cols = plot.width as usize;
    let sel = sel.min(tl.lanes.len().saturating_sub(1));
    let top = crate::widgets::scroll_to(sel, plot.height as usize);
    for (lane, name) in tl
        .lanes
        .iter()
        .enumerate()
        .skip(top)
        .take(plot.height as usize)
    {
        let y = plot.y + (lane - top) as u16;
        f.render_widget(
            Paragraph::new(format!(
                "{}{}",
                crate::widgets::mark(lane == sel),
                crate::editor::view::clip(name, label_w as usize - 2)
            ))
            .style(p.row(lane == sel, p.fg(Slot::UiAccent))),
            Rect::new(inner.x, y, label_w, 1),
        );
        let mut cells: Vec<(char, Style)> = vec![('·', p.fg(Slot::UiMuted)); cols];
        for s in spans.iter().filter(|s| s.lane == lane) {
            // `as usize` saturates (NaN → 0); keep a < b <= cols.
            let a =
                ((((s.start - v0) / span) * cols as f64).floor().max(0.0) as usize).min(cols - 1);
            let b = ((((s.end - v0) / span) * cols as f64).ceil().max(0.0) as usize)
                .max(a + 1)
                .min(cols);
            let (ch, st) = match s.kind {
                SpanKind::Run => ('█', p.fg(Slot::UiAccent)),
                SpanKind::Block => ('░', p.fg(Slot::DiagWarning)),
                SpanKind::Isr => ('▌', p.fg(Slot::DiagError)),
            };
            for c in cells.iter_mut().take(b).skip(a) {
                // a running span wins over a block in the same column
                if c.0 != '█' || ch == '▌' {
                    *c = (ch, st);
                }
            }
        }
        let line: Vec<Span> = cells
            .into_iter()
            .map(|(c, s)| Span::styled(c.to_string(), s))
            .collect();
        f.render_widget(
            Paragraph::new(Line::from(line)),
            Rect::new(plot.x, y, plot.width, 1),
        );
    }
    // hover read-out / legend
    let foot = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let text = match hover {
        Some((hx, hy)) if plot.contains((hx, hy).into()) => {
            let t = v0 + span * f64::from(hx - plot.x) / f64::from(plot.width);
            let lane = top + (hy - plot.y) as usize;
            let name = tl.lanes.get(lane).map_or("", String::as_str);
            match spans
                .iter()
                .find(|s| s.lane == lane && s.start <= t && t <= s.end)
            {
                Some(s) => format!(
                    "{name} · {} {:.0}–{:.0} µs ({:.0} µs) · cursor {t:.0} µs",
                    match s.kind {
                        SpanKind::Run => "running",
                        SpanKind::Block => "blocked",
                        SpanKind::Isr => "ISR",
                    },
                    s.start,
                    s.end,
                    s.end - s.start
                ),
                None => format!("{name} · idle · cursor {t:.0} µs"),
            }
        }
        _ => "█ running  ░ blocked  ▌ ISR  · idle    hover for details".into(),
    };
    f.render_widget(
        Paragraph::new(crate::editor::view::clip(&text, foot.width as usize))
            .style(p.fg(Slot::UiAccent2)),
        foot,
    );
    plot
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn text(t: &ratatui::Terminal<TestBackend>) -> String {
        let b = t.backend().buffer();
        (0..b.area.height)
            .map(|y| {
                (0..b.area.width)
                    .map(|x| b[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn pal() -> Palette {
        let reg = lowlvl_core::theme::ThemeRegistry::load(None);
        Palette::new(reg.resolve("Lowlvl Dark").0)
    }

    #[test]
    fn inspector_colors_stack_thresholds() {
        let mut t = TaskTable::default();
        for l in [
            "lowlvl:task name=sensor state=blocked prio=3 stack=1000 used=500 cpu=4.2",
            "lowlvl:task name=logger state=ready prio=2 stack=1000 used=800 cpu=1.0",
            "lowlvl:task name=monitor state=running prio=1 stack=1000 used=950 cpu=90.5",
        ] {
            assert!(t.feed(l));
        }
        let p = pal();
        let mut term = ratatui::Terminal::new(TestBackend::new(90, 8)).unwrap();
        term.draw(|f| render_tasks(f, Rect::new(0, 0, 90, 8), &p, &t, 0, &mut Vec::new()))
            .unwrap();
        let s = text(&term);
        for part in [
            "Task Inspector · 3 task(s)",
            "sensor",
            "logger",
            "monitor",
            "Stack used / HWM",
            "50%",
            "80%",
            "95%",
            "90.5",
        ] {
            assert!(s.contains(part), "missing {part}\n{s}");
        }
        let buf = term.backend().buffer();
        let color_of = |needle: &str| {
            let y = (0..8u16)
                .find(|y| {
                    (0..90u16)
                        .map(|x| buf[(x, *y)].symbol().to_string())
                        .collect::<String>()
                        .contains(needle)
                })
                .unwrap();
            let x = (0..90u16).find(|x| buf[(*x, y)].symbol() == "%").unwrap();
            buf[(x, y)].fg
        };
        assert_eq!(color_of("monitor"), p.fg(Slot::DiagError).fg.unwrap());
        assert_eq!(color_of("logger"), p.fg(Slot::DiagWarning).fg.unwrap());
        assert_ne!(color_of("sensor"), color_of("logger"));
        // empty table explains itself; tiny areas never panic
        let empty = TaskTable::default();
        term.draw(|f| render_tasks(f, Rect::new(0, 0, 90, 8), &p, &empty, 0, &mut Vec::new()))
            .unwrap();
        assert!(text(&term).contains("No task data yet"));
        for (w, h) in [(1, 1), (29, 3), (40, 2)] {
            let mut t2 = ratatui::Terminal::new(TestBackend::new(w, h)).unwrap();
            t2.draw(|f| render_tasks(f, Rect::new(0, 0, w, h), &p, &t, 0, &mut Vec::new()))
                .unwrap();
        }
    }

    #[test]
    fn timeline_draws_lanes_and_hover() {
        let mut tl = Timeline::default();
        for l in [
            "lowlvl:trace 0 in sensor",
            "lowlvl:trace 400 block sensor",
            "lowlvl:trace 400 in logger",
            "lowlvl:trace 900 out logger",
            "lowlvl:trace 950 isr tick",
            "lowlvl:trace 980 isr_end tick",
            "lowlvl:trace 1000 in sensor",
        ] {
            tl.feed(l);
        }
        let p = pal();
        let mut term = ratatui::Terminal::new(TestBackend::new(80, 9)).unwrap();
        let mut plot = Rect::default();
        term.draw(|f| plot = render_trace(f, Rect::new(0, 0, 80, 9), &p, &tl, None, None, 0))
            .unwrap();
        let s = text(&term);
        assert!(
            s.contains("sensor") && s.contains("logger") && s.contains("█") && s.contains("░"),
            "{s}"
        );
        assert!(s.contains("running") && s.contains("blocked"));
        assert!(plot.width > 0);
        // hover over the sensor lane at its start
        term.draw(|f| {
            render_trace(
                f,
                Rect::new(0, 0, 80, 9),
                &p,
                &tl,
                Some((0.0, 1000.0)),
                Some((plot.x + 1, plot.y)),
                0,
            );
        })
        .unwrap();
        assert!(text(&term).contains("sensor · running"), "{}", text(&term));
        // a span that starts at the right edge of the window used to panic
        for v in [(0.0, 400.0), (0.0, 1000.0), (999.0, 1000.0), (-50.0, 10.0)] {
            term.draw(|f| {
                render_trace(f, Rect::new(0, 0, 80, 9), &p, &tl, Some(v), None, 0);
            })
            .unwrap();
        }
        let empty = Timeline::default();
        term.draw(|f| {
            render_trace(f, Rect::new(0, 0, 80, 9), &p, &empty, None, None, 0);
        })
        .unwrap();
        assert!(text(&term).contains("No trace yet"));
    }

    #[test]
    fn serial_bytes_are_split_into_lines() {
        let mut st = RtosState::default();
        assert!(!st.feed_bytes(b"lowlvl:task name=a state=ready pri"));
        assert!(st.feed_bytes(b"o=1 stack=100 used=10\r\nnoise\n"));
        assert_eq!(st.tasks.rows().len(), 1);
        // a line without a newline never grows past the cap
        st.feed_bytes(&vec![b'x'; LINE_MAX * 3]);
        assert!(st.line_buf.len() <= LINE_MAX);
    }

    #[test]
    fn boards_manager_shows_rtos_support() {
        let s = crate::views::manager::rtos_support("esp32:esp32:XIAO_ESP32C6").unwrap();
        assert!(
            s.contains("FreeRTOS ✔") && s.contains("Zephyr ✔") && s.contains("QNX ✕ no MMU"),
            "{s}"
        );
        let uno = crate::views::manager::rtos_support("arduino:renesas_uno").unwrap();
        assert!(uno.contains("UNO R4"), "{uno}");
        assert!(crate::views::manager::rtos_support("nope:nope:nope").is_none());
    }

    #[test]
    fn wizard_texts_explain_licences() {
        let q = wizard_text(RtosKind::Qnx);
        assert!(q.contains("qnx.com/getqnx") && q.contains("never downloads") && q.contains("MMU"));
        let v = wizard_text(RtosKind::Vxworks);
        assert!(v.contains("labs.windriver.com") && v.contains("RTP") && v.contains("DKM"));
    }
}
