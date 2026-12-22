// SPDX-License-Identifier: Apache-2.0
//! Headless engine of `lowlvl-sim`. Everything here is pure Rust and runs in
//! CI without a display: the netlist resolver and MNA circuit solver, IEC
//! 60062 resistor colors, the part catalog and Fritzing `.fzpz` importer,
//! the ATmega328P core, a small RV32I core, the virtual-HAL co-simulator and the
//! loopback link
//! to `lowlvl-cli`.
#![forbid(unsafe_code)]

pub mod art;
pub mod avr;
pub mod circuit;
pub mod color;
pub mod demo;
pub mod devices;
pub mod elf;
pub mod fzpz;
pub mod hal;
pub mod moves;
pub mod part;
pub mod project;
pub mod runner;
pub mod rv32;
pub mod scope;
pub mod server;
pub mod sim;
