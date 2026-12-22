// SPDX-License-Identifier: Apache-2.0
//! Messages from background work to the UI thread. Only the main loop mutates
//! application state; everything else communicates through these.

use crate::diag::Origin;
use lowlvl_core::diag::Diagnostic;
use lowlvl_engine::arduino_cli::{BoardMatch, DetectedPort, InstalledPlatform, LibraryInfo};
use lowlvl_engine::doctor::DoctorReport;
use lowlvl_engine::lsp::LspEvent;
use lowlvl_engine::memory::MemoryReport;
use lowlvl_engine::serial::{PortInfo, SerialEvent};
use lowlvl_engine::toolchain::Toolchains;
use lowlvl_engine::updater::Release;
use ratatui::crossterm::event::Event;
use std::path::PathBuf;

pub enum AppEvent {
    Catalog(Vec<crate::views::manager::Platform>),
    Term(Event),
    Toolchains(Box<Toolchains>),
    Ports(Vec<PortInfo>),
    Job(JobMsg),
    Lsp(LspEvent),
    Doctor(Box<DoctorReport>),
    Manager(ManagerMsg),
    Storage(crate::storage_ui::StorageMsg),
    ThemeFetched(Result<(String, String), String>),
    Formatted {
        window: u64,
        version: i32,
        result: Result<String, String>,
    },
    /// arduino-cli compilation database ready for clangd (`.lowlvl/clangd`).
    LspDbReady(Result<PathBuf, String>),
    Status {
        text: String,
        error: bool,
    },
    /// Bytes / status from an open serial port.
    Serial(SerialEvent),
    /// The lowlvl-sim control link.
    Sim(lowlvl_engine::sim::SimEvent),
    /// Integrated debugger session events.
    Debug(lowlvl_engine::debug::DebugEvent),
    /// RTOS Manager background results.
    Rtos(crate::rtos_ui::RtosMsg),
    /// A port we released for an upload is back (possibly renamed).
    PortBack {
        old: String,
        new: Option<PortInfo>,
    },
    /// Resolved ESP backtrace lines for a monitor.
    Decoded {
        port: String,
        lines: Result<Vec<String>, String>,
    },
    /// Size summary of the last arduino-cli build (name, used, max).
    BuildSizes(Vec<(String, u64, u64)>),
    Memory(Result<Box<MemoryReport>, String>),
    Update(UpdateMsg),
    /// Result of a connected-board update check.
    BoardFailure {
        job: u64,
        failure: crate::board_diag::Failure,
    },
    BoardIdentified {
        fqbn: Option<String>,
        id: u64,
        name: Option<String>,
    },
    BoardChecked {
        id: u64,
        manual: bool,
        check: bool,
        result: Result<Option<lowlvl_engine::boards::BoardCheck>, String>,
    },
    /// Text for a named Output window.
    Output {
        window: String,
        text: String,
        done: bool,
    },
}

pub enum JobMsg {
    Line { job: u64, text: String, error: bool },
    Done { job: u64, outcome: Box<JobOutcome> },
}

/// What to do after a successful build.
#[derive(Debug, Clone)]
pub enum FollowUp {
    RetryChip(String, String, std::path::PathBuf),
    None,
    /// Upload the Arduino build in this directory to this port.
    Upload {
        port: String,
        programmer: Option<String>,
    },
    /// Run a host program interactively.
    Run(PathBuf),
    /// Open the integrated debugger on a built program.
    Debug {
        exe: PathBuf,
        cwd: PathBuf,
    },
    /// Hand the terminal to an external program (debugger).
    Suspend {
        program: PathBuf,
        args: Vec<String>,
        cwd: PathBuf,
    },
}

pub struct JobOutcome {
    pub success: bool,
    pub summary: String,
    pub diagnostics: Option<(Origin, Vec<Diagnostic>)>,
    pub follow: FollowUp,
}

pub enum ManagerMsg {
    Inventory(Vec<BoardMatch>, Vec<crate::views::manager::Platform>),
    Platforms(Result<Vec<InstalledPlatform>, String>),
    PlatformSearch(Result<Vec<InstalledPlatform>, String>),
    Libraries(Result<Vec<LibraryInfo>, String>),
    /// Registry matches for a query (from the cached index or arduino-cli).
    LibrarySearch(
        String,
        Result<Vec<lowlvl_engine::library_index::LibraryMeta>, String>,
    ),
    /// Registry metadata for installed and starter libraries.
    Known(Vec<lowlvl_engine::library_index::LibraryMeta>),
    Installed(Result<String, String>),
    Boards(u64, Result<Vec<BoardMatch>, String>),
    DetectedPorts(Result<Vec<DetectedPort>, String>),
}

pub enum UpdateMsg {
    /// Result of a check; `quiet` = started automatically at launch.
    Checked {
        result: Result<Release, String>,
        quiet: bool,
    },
    Installed(Result<String, String>),
}
