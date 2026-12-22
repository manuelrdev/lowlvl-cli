// SPDX-License-Identifier: Apache-2.0
//! Pure, I/O-light logic for lowlvl-cli: diagnostic parsers, the C/C++
//! lexer, project manifests, themes, keymap and configuration.
#![forbid(unsafe_code)]

pub mod config;
pub mod diag;
pub mod ino;
pub mod keymap;
pub mod lex;
pub mod manifest;
pub mod memory;
pub mod my_boards;
pub mod paths;
pub mod process;
pub mod project_mode;
pub mod rtos;
pub mod serial;
pub mod simlink;
pub mod theme;
