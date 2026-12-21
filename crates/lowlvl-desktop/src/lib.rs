// SPDX-License-Identifier: Apache-2.0
//! lowlvl-desktop: the lowlvl-cli IDE in its own native window, drawn on the
//! CPU. Shares every view, theme, shortcut and setting with the terminal
//! build through `lowlvl-tui`; only the backend and the input source differ.
#![forbid(unsafe_code)]

pub mod backend;
pub mod colors;
pub mod frame;
pub mod glyphs;
pub mod input;
pub mod png;
pub mod render;
