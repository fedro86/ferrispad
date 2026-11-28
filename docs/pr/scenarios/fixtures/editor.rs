use crate::buffer::StreamingBuffer;
use crate::highlight::Syntect;

/// The core editor. Streams content on demand,
/// keeping RAM flat regardless of file size.
pub struct Editor {
    buffer: StreamingBuffer,
    highlighter: Syntect,
    cursor: (usize, usize),
}

impl Editor {
    pub fn open(path: &Path) -> Result<Self> {
        let buffer = StreamingBuffer::mmap(path)?;
