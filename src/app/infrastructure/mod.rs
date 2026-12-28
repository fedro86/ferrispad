//! Infrastructure layer - external integrations and utilities.
//!
//! This module contains code that interfaces with external systems:
//! - FLTK buffer utilities
//! - Platform-specific detection
//! - Error types
//! - Writing a file whole or not at all

pub mod atomic_file;
pub mod buffer;
pub mod defer;
pub mod error;
pub mod platform;
pub mod probe;
