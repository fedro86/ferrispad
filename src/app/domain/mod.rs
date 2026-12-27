//! Domain layer - core data structures and types.
//!
//! This module contains the fundamental domain models:
//! - Document and DocumentId
//! - Application settings
//! - Message types for the event system
//! - The view zoom (T0219)
//! - A document's reading order (T0231)

pub mod document;
pub mod messages;
pub mod reading_order;
pub mod settings;
pub mod zoom;

pub use document::{Document, DocumentId};
pub use messages::Message;
pub use settings::{AppSettings, SyntaxTheme, ThemeMode, ThemeRef};
