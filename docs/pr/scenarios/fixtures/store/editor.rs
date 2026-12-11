use crate::buffer::TextBuffer;
use crate::highlight::Syntect;
use std::path::{Path, PathBuf};

/// The core editor: one buffer, its highlighter, and the cursor.
/// Highlighting runs in chunks, only when the text changes.
pub struct Editor {
    buffer: TextBuffer,
    highlighter: Syntect,
    cursor: (usize, usize),
    path: Option<PathBuf>,
}

impl Editor {
    pub fn open(path: &Path) -> Result<Self> {
        let buffer = TextBuffer::load(path)?;
        let highlighter = Syntect::for_path(path);
        Ok(Self {
            buffer,
            highlighter,
            cursor: (0, 0),
            path: Some(path.to_path_buf()),
        })
    }

    /// Line and column of the cursor, as the status bar shows them.
    pub fn position(&self) -> (usize, usize) {
        let (line, col) = self.cursor;
        (line + 1, col + 1)
    }
}
