// SPDX-License-Identifier: Apache-2.0
//! Starting background programs without a console window on Windows.

/// `CREATE_NO_WINDOW`: a console child of a GUI process (lowlvl-desktop,
/// lowlvl-sim) would otherwise open a console window of its own.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// No console window for `cmd` on Windows; a no-op elsewhere.
pub fn no_console(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, CREATE_NO_WINDOW);
    cmd
}
