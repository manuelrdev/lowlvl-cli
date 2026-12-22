// SPDX-License-Identifier: Apache-2.0
//! Side-effecting engine for lowlvl-cli: external processes (arduino-cli,
//! compilers, clangd), toolchain detection, serial ports and the doctor.
#![forbid(unsafe_code)]

pub mod arduino_cli;
pub mod boards;
pub mod cpp;
pub mod debug;
pub mod doctor;
pub mod ino_shadow;
pub mod library_index;
pub mod lsp;
pub mod memory;
pub mod net;
pub mod portable;
pub mod proc;
pub mod process_registry;
pub mod project;
pub mod rtos;
pub mod serial;
pub mod sim;
pub mod storage;
pub mod toolchain;
pub mod updater;
