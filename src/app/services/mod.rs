//! Services layer - business operations and utilities.
//!
//! This module contains business logic and operations:
//! - Session persistence
//! - Update checking
//! - Text operations
//! - Syntax highlighting
//! - Plugin registry

pub mod bidi;
pub mod current_line;
pub mod custom_themes;
pub mod disk_state;
pub mod editor_context;
pub mod encoding;
pub mod file_moves;
pub mod file_size;
pub mod font_catalog;
pub mod http;
pub mod line_endings;
pub mod notices;
pub mod open_document;
pub mod plugin_registry;
pub mod plugin_update_checker;
pub mod plugin_verify;
pub mod recent_files;
pub mod scope_atoms;
pub mod session;
pub mod shortcut_registry;
pub mod single_instance;
pub mod syntax;
pub mod system_appearance;
pub mod terminal;
pub mod text_ops;
pub mod updater;
pub mod viewer_lines;
pub mod window_geometry;
pub mod yaml_parser;
