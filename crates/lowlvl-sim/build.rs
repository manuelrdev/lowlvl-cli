// SPDX-License-Identifier: Apache-2.0
//! Embeds the target triple (shown in About and used for update checks).

fn main() {
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".into());
    println!("cargo:rustc-env=LOWLVL_TARGET={target}");
    println!("cargo:rerun-if-changed=build.rs");
}
