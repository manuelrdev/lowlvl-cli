// SPDX-License-Identifier: Apache-2.0
//! Toolchain discovery and host C/C++ builds.

mod detect;
pub mod host;

pub use detect::{
    DetectOptions, DetectedTool, EmbeddedToolchain, TOOLS, ToolSpec, Toolchains, arduino_data_dir,
    detect, extra_search_dirs, first_version_line, scan_embedded, which_in,
};
