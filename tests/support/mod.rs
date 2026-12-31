//! Shared helpers for integration test binaries (`mod support;`).

// Each test binary uses only some of these helpers; the rest would warn.
#![allow(dead_code)]

pub mod caret;
pub mod composed;
#[cfg(target_os = "linux")]
pub mod draw_timing;
#[cfg(target_os = "linux")]
pub mod pixels;
pub mod random;
pub mod replace_all;
pub mod ui_layout;
pub mod undo_redo;
#[cfg(target_os = "linux")]
pub mod x11;
