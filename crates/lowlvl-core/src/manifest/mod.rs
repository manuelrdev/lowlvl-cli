// SPDX-License-Identifier: Apache-2.0
//! Project manifests: native `lowlvl.toml` and the `platformio.ini` importer.

mod lowlvl;
pub mod pio;

pub use lowlvl::{
    CMAKE_PRESETS, Env, EnvKind, KNOWN_FILTERS, LibrarySpec, MANIFEST_FILE, Manifest,
    ProjectSection, is_valid_env_name, is_valid_fqbn, is_valid_target, set_project_keys,
};
