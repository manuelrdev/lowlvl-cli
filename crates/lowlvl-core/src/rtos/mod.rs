// SPDX-License-Identifier: Apache-2.0
//! RTOS support: the board compatibility catalog, `FreeRTOSConfig.h` and
//! Zephyr `prj.conf` editors, task/trace parsers and SDK detection.

pub mod catalog;
pub mod freertos;
pub mod kconfig;
pub mod sdk;
pub mod trace;

pub use catalog::{Board, Catalog, Eligibility, Status, Support};
