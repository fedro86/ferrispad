//! File size checking utilities for large file handling.
//!
//! Provides pre-flight validation before loading files to prevent crashes
//! from very large files that would consume too much memory.
//!
//! Also provides tail reading and chunk reading for viewing portions
//! of very large files.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Default number of lines to read in tail mode
pub const TAIL_LINE_COUNT: usize = 10_000;

/// Result of checking a file's size
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSizeCheck {
    /// File is small enough to load normally
    Normal(u64),
    /// File is large but loadable - show warning
    Large(u64),
    /// File exceeds FLTK's limit - cannot be edited
    TooLarge(u64),
}

/// Hard ceiling for editable files.  FLTK's `Fl_Text_Buffer` uses 32-bit
/// `int` for buffer positions, so anything ≥ 2 GiB (2^31) overflows and
/// crashes.  We cap at 1.9 GiB to leave room for the gap-buffer overhead.
const FLTK_BUFFER_LIMIT: u64 = 1_900 * 1024 * 1024; // 1.9 GiB

/// The most bytes the editor takes in a tab: the `max_editable_mb` setting,
/// at most FLTK's buffer limit.
pub fn max_editable_bytes(max_editable_mb: u64) -> u64 {
    max_editable_mb
        .saturating_mul(1024 * 1024)
        .min(FLTK_BUFFER_LIMIT)
}

/// Check file size and return appropriate category.
///
/// Both thresholds are in megabytes.
/// If `warning_mb >= max_editable_mb` the Large tier is effectively skipped.
/// Files ≥ 1.9 GiB are always `TooLarge` regardless of user settings
/// (FLTK `TextBuffer` 32-bit limit).
pub fn check_file_size(
    path: &Path,
    warning_mb: u64,
    max_editable_mb: u64,
) -> io::Result<FileSizeCheck> {
    let metadata = std::fs::metadata(path)?;
    let size = metadata.len();

    let max_editable = max_editable_bytes(max_editable_mb);
    let warning = warning_mb * 1024 * 1024;

    Ok(if size > max_editable {
        FileSizeCheck::TooLarge(size)
    } else if size > warning {
        FileSizeCheck::Large(size)
    } else {
        FileSizeCheck::Normal(size)
    })
}

/// Opens a regular file for reading, and its size. Anything else is refused
/// before it is opened: a FIFO would block, a device may never end (T0213).
fn open_regular(path: &Path) -> io::Result<(std::fs::File, u64)> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "it is not a regular file",
        ));
    }
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    Ok((file, size))
}

/// The bytes of a whole file, at most `max_bytes` (T0213). A longer file is
/// refused (`FileTooLarge`) by its size, or after `max_bytes` when it grows
/// while it is read.
pub fn read_whole(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let (file, size) = open_regular(path)?;
    let mut bytes = Vec::new();
    if size <= max_bytes {
        bytes.try_reserve_exact(usize::try_from(size).unwrap_or(usize::MAX))?;
        file.take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 <= max_bytes {
            return Ok(bytes);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::FileTooLarge,
        format!("it is larger than {}", format_size(max_bytes)),
    ))
}

/// The text of a range's bytes, decoded once (T0208). A range whose bytes
/// are not UTF-8 is refused, as a whole open refuses such a file: shown
/// with U+FFFD, its save would rewrite bytes nobody edited. The byte order
/// mark and NUL bytes are the caller's (`FileText::from_range`).
fn range_text(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "the lines asked for are not valid UTF-8",
        )
    })
}

/// Where the last `lines` lines of `bytes` start: just past the `lines`-th
/// `\n` from the end, not counting a `\n` that ends the last line; `0` when
/// `bytes` holds fewer lines. Counted on the raw bytes, so a CRLF line and a
/// character cut by the start of `bytes` count like any other (T0014).
fn tail_start(bytes: &[u8], lines: usize) -> usize {
    let body = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let mut seen = 0usize;
    for (i, &b) in body.iter().enumerate().rev() {
        if b == b'\n' {
            seen += 1;
            if seen == lines {
                return i + 1;
            }
        }
    }
    0
}

/// Read the last N lines of a file efficiently.
///
/// Reads from the end of the file backwards in blocks until it holds the
/// line end before the tail's first line, so it never loads the whole file,
/// nor the line before the tail.
///
/// Returns `(content, start_byte)`: `content` is the text of the file's
/// bytes from `start_byte` to its end, line endings and last newline
/// included (T0208), so `save_partial` writes back only what was edited.
/// A tail whose bytes are not UTF-8 is refused (`InvalidData`), and one
/// longer than `max_bytes` too (`FileTooLarge`, T0211), before more than a
/// block past `max_bytes` is read.
pub fn read_tail(path: &Path, lines: usize, max_bytes: u64) -> io::Result<(String, u64)> {
    let (mut file, file_size) = open_regular(path)?;
    read_tail_from(&mut file, file_size, lines, max_bytes)
}

/// [`read_tail`] on `file`, `file_size` bytes long: tests count the bytes
/// it reads.
fn read_tail_from(
    file: &mut (impl Read + Seek),
    file_size: u64,
    lines: usize,
    max_bytes: u64,
) -> io::Result<(String, u64)> {
    if file_size == 0 || lines == 0 {
        return Ok((String::new(), file_size));
    }

    let mut chunk_size: u64 = 1024 * 1024; // 1MB
    let mut collected_bytes: Vec<u8> = Vec::new();
    // The line ends read that start a line of the file, as `tail_start`
    // counts them: not the one that ends the file. The tail starts after
    // the `lines`-th one from the end, so once they are read, its start is
    // known and nothing before it is read (T0211).
    let mut line_starts = 0usize;
    let mut position = file_size;

    while line_starts < lines && position > 0 {
        let read_size = chunk_size.min(position);
        let at_end = position == file_size;
        position = position.saturating_sub(read_size);

        file.seek(SeekFrom::Start(position))?;
        let mut buffer = vec![0u8; read_size as usize];
        file.read_exact(&mut buffer)?;

        let mut found = buffer.iter().filter(|&&b| b == b'\n').count();
        if at_end && buffer.last() == Some(&b'\n') {
            found = found.saturating_sub(1);
        }
        line_starts += found;

        buffer.append(&mut collected_bytes);
        collected_bytes = buffer;
        // Its start not read yet: the tail starts before what is read, so
        // it holds all of it.
        if line_starts < lines && collected_bytes.len() as u64 > max_bytes {
            return Err(part_too_large(max_bytes));
        }

        chunk_size = (chunk_size * 2).min(16 * 1024 * 1024);
    }

    let start = tail_start(&collected_bytes, lines);
    if (collected_bytes.len() - start) as u64 > max_bytes {
        return Err(part_too_large(max_bytes));
    }
    let tail = range_text(collected_bytes.split_off(start))?;
    Ok((tail, position + start as u64))
}

/// Read a specific line range from a file.
///
/// Reads lines from `start_line` to `end_line` (1-indexed, inclusive).
///
/// Returns `(content, start_byte, end_byte, last_line)`: `content` is the
/// text of the file's bytes `[start_byte, end_byte)`, line endings and the
/// last line's newline included (T0208). `last_line` is `end_line`, or the
/// file's last line when the range goes past it (T0215). A range wholly
/// past it is the empty range at the end of the file. A range whose bytes
/// are not UTF-8 is refused (`InvalidData`); a byte that is not UTF-8
/// before it does not matter. A range longer than `max_bytes` is refused
/// (`FileTooLarge`, T0211) once one byte past it is read, and a line before
/// the range is skipped in blocks: no line is ever held whole on the way.
pub fn read_chunk(
    path: &Path,
    start_line: usize,
    end_line: usize,
    max_bytes: u64,
) -> io::Result<(String, u64, u64, usize)> {
    if start_line == 0 || end_line < start_line {
        return Ok((String::new(), 0, 0, end_line));
    }

    let (file, _) = open_regular(path)?;
    let mut reader = io::BufReader::new(file);

    use std::io::BufRead;
    let mut range = Vec::new();
    let mut piece = Vec::new();
    let mut current_line = 0usize;
    let mut byte_pos: u64 = 0;
    let mut start_byte = None;

    // Bytes up to and with each `\n`: no UTF-8 check, no ending dropped.
    while current_line < end_line {
        let n = if current_line + 1 >= start_line {
            start_byte.get_or_insert(byte_pos);
            // At most one byte past the cap.
            let room = max_bytes
                .saturating_sub(range.len() as u64)
                .saturating_add(1);
            let n = reader.by_ref().take(room).read_until(b'\n', &mut range)?;
            if range.len() as u64 > max_bytes {
                return Err(part_too_large(max_bytes));
            }
            n
        } else {
            let mut n = 0;
            loop {
                piece.clear();
                let m = reader
                    .by_ref()
                    .take(BLOCK as u64)
                    .read_until(b'\n', &mut piece)?;
                n += m;
                if m == 0 || piece.last() == Some(&b'\n') {
                    break n;
                }
            }
        };
        if n == 0 {
            break; // EOF
        }
        current_line += 1;
        byte_pos += n as u64;
    }

    let start_byte = start_byte.unwrap_or(byte_pos);
    Ok((range_text(range)?, start_byte, byte_pos, current_line))
}

/// How a part of a file is opened again (Reload): the same lines (T0209).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartKind {
    /// The last `lines` lines: Open Tail.
    Tail { lines: usize },
    /// Lines `first..=last`: Open Lines, or a page of the read-only viewer.
    Lines { first: usize, last: usize },
}

impl PartKind {
    /// What the part is, as its tab and its Save As name say it: `tail`,
    /// `lines 2-10000`.
    pub fn label(self) -> String {
        match self {
            PartKind::Tail { .. } => "tail".to_string(),
            PartKind::Lines { first, last } => format!("lines {first}-{last}"),
        }
    }
}

/// A part of a file open in a tab (T0209): the bytes `start..end` it was
/// read from, their SHA-256, and how to open it again. A save writes over
/// those bytes only while the file still holds them ([`save_partial`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePart {
    pub start: u64,
    pub end: u64,
    pub sha256: [u8; 32],
    pub kind: PartKind,
}

impl FilePart {
    /// The part read as `bytes`, from byte `start` of the file.
    pub fn new(start: u64, bytes: &[u8], kind: PartKind) -> Self {
        Self {
            start,
            end: start + bytes.len() as u64,
            sha256: Sha256::digest(bytes).into(),
            kind,
        }
    }

    /// Whether `bytes` are the bytes this part was read from: the same
    /// SHA-256.
    pub fn was_read_as(&self, bytes: &[u8]) -> bool {
        <[u8; 32]>::from(Sha256::digest(bytes)) == self.sha256
    }
}

/// Reads `kind`'s part of the file as it is now: the last lines of a tail,
/// the same line numbers of a range (T0209). Every part is read this way:
/// Open Tail, Open Lines, the viewer's Open, Reload, and the session
/// restore of a part without unsaved edits (T0211). One longer than
/// `max_bytes`, the editable limit, is refused (`FileTooLarge`): the
/// session file, which is untrusted, cannot make FerrisPad read more.
/// Lines that go past the file's end are named up to its last line; line
/// numbers that name no line are refused ([`NoSuchLines`], T0215).
pub fn read_part(path: &Path, kind: PartKind, max_bytes: u64) -> io::Result<(String, FilePart)> {
    let (content, start, kind) = match kind {
        PartKind::Tail { lines } => {
            let (content, start) = read_tail(path, lines, max_bytes)?;
            (content, start, kind)
        }
        PartKind::Lines { first, last } => {
            let refused = |why: NoSuchLines| Err(io::Error::other(why));
            if first == 0 {
                return refused(NoSuchLines::FromZero);
            }
            if last < first {
                return refused(NoSuchLines::Reversed);
            }
            let (content, start, _, last) = read_chunk(path, first, last, max_bytes)?;
            if last < first {
                return refused(NoSuchLines::PastTheEnd { lines: last });
            }
            (content, start, PartKind::Lines { first, last })
        }
    };
    let part = FilePart::new(start, content.as_bytes(), kind);
    Ok((content, part))
}

/// Why [`read_part`] refuses line numbers that name no line of the file
/// (T0215).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSuchLines {
    /// All of them are past the last one: the file has only `lines` lines.
    PastTheEnd { lines: usize },
    /// The first is after the last.
    Reversed,
    /// The first is line 0.
    FromZero,
}

impl std::fmt::Display for NoSuchLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PastTheEnd { lines } => write!(f, "the file ends at line {lines}"),
            Self::Reversed => write!(f, "the first line is after the last"),
            Self::FromZero => write!(f, "line numbers start at 1"),
        }
    }
}

impl std::error::Error for NoSuchLines {}

/// The refusal of a part longer than `max_bytes` (T0211).
fn part_too_large(max_bytes: u64) -> io::Error {
    io::Error::new(
        io::ErrorKind::FileTooLarge,
        format!(
            "the lines asked for are more than the {} FerrisPad edits at once",
            format_size(max_bytes)
        ),
    )
}

/// Why a part was not saved.
#[derive(Debug)]
pub enum PartSaveError {
    /// The file no longer holds the part's bytes where they were read:
    /// something changed them, or before them, or cut the file short.
    Changed,
    /// The file could not be read or written (missing, permissions, ...):
    /// it holds what it held before.
    Io(io::Error),
    /// The write in place stopped (a full disk): the file may hold a piece
    /// of the new text over the part (T0236).
    HalfWritten(io::Error),
}

impl From<io::Error> for PartSaveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// What follows a part, up to this size, is moved in place when the part's
/// length changes; past it the file is rebuilt in a temp file (T0209).
pub const IN_PLACE_SUFFIX: u64 = 8 * 1024 * 1024;

/// The block a range is read in: hashing and copying never hold a whole
/// part in memory.
const BLOCK: usize = 1024 * 1024;

/// The SHA-256 of the file's bytes `start..end`, read in blocks.
fn range_sha256(file: &mut std::fs::File, start: u64, end: u64) -> io::Result<[u8; 32]> {
    file.seek(SeekFrom::Start(start))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut left = end - start;
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        hasher.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(hasher.finalize().into())
}

/// Whether `file`, `file_size` bytes long, still holds `part`'s bytes
/// where they were read: the same SHA-256 at `start..end`.
fn holds_part(file: &mut std::fs::File, file_size: u64, part: &FilePart) -> io::Result<bool> {
    Ok(part.start <= part.end
        && part.end <= file_size
        && range_sha256(file, part.start, part.end)? == part.sha256)
}

/// Whether the file at `path` still holds `part`'s bytes where they were
/// read (T0209): then saving the part loses nothing, whatever changed
/// after it.
pub fn part_on_disk(path: &Path, part: &FilePart) -> io::Result<bool> {
    let (mut file, file_size) = open_regular(path)?;
    holds_part(&mut file, file_size, part)
}

/// Whether a line of the file starts at byte `at`: the file's start, or
/// just past a line end.
fn line_starts_at(file: &mut std::fs::File, at: u64) -> io::Result<bool> {
    let Some(before) = at.checked_sub(1) else {
        return Ok(true);
    };
    file.seek(SeekFrom::Start(before))?;
    let mut byte = [0u8];
    file.read_exact(&mut byte)?;
    Ok(byte == *b"\n")
}

/// The same part of the file at `path` as `part`, as the file is now
/// (T0254): its text and where it is, or `Ok(None)` when that cannot be told.
/// `held` is the tab's text of the part, as it goes to the file; `old_size`
/// the file's size when the part was read.
///
/// - The part starts at the byte it started at, still a line start.
/// - A tail ends with the file. A range ends where its bytes did, while they
///   are all there; else where as much of the file follows as before.
/// - A part whose bytes changed is told by its lines ([`same_place`]), which
///   must be `held`, with no unsaved edits.
///
/// (Reload reads the same line numbers, or as many last lines, again: other
/// lines, once some were added or removed before the part, or after a tail.)
///
/// Reads the part, the bytes before its edges, and what it grew by, at most
/// `max_bytes` (else `FileTooLarge`): nothing else, however large the file.
pub fn part_now(
    path: &Path,
    part: &FilePart,
    held: &str,
    old_size: Option<u64>,
    max_bytes: u64,
) -> io::Result<Option<(String, FilePart)>> {
    let (mut file, size) = open_regular(path)?;
    let start = part.start;
    if start > size || !line_starts_at(&mut file, start)? {
        return Ok(None);
    }
    let tail = matches!(part.kind, PartKind::Tail { .. });
    // An empty part's bytes are anywhere.
    let intact = part.end > start && holds_part(&mut file, size, part)?;
    let end = if tail {
        Some(size)
    } else if intact {
        Some(part.end)
    } else {
        old_size.and_then(|old| part.end.checked_add(size)?.checked_sub(old))
    };
    let Some(end) = end.filter(|end| (start..=size).contains(end)) else {
        return Ok(None);
    };
    // A last line without its line end may have gone on.
    if end != size && !line_starts_at(&mut file, end)? {
        return Ok(None);
    }
    if end - start > max_bytes {
        return Err(part_too_large(max_bytes));
    }
    let mut bytes = vec![0u8; (end - start) as usize];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut bytes)?;
    let text = range_text(bytes)?;

    let to_end = tail || old_size == Some(part.end);
    let same = || part.was_read_as(held.as_bytes()) && same_place(held, &text, start == 0, to_end);
    if !intact && !same() {
        return Ok(None);
    }
    let kind = match part.kind {
        PartKind::Lines { .. } if text.is_empty() => return Ok(None),
        PartKind::Lines { first, .. } => PartKind::Lines {
            first,
            last: first.saturating_add(text.split_inclusive('\n').count() - 1),
        },
        tail => tail,
    };
    let now = FilePart::new(start, text.as_bytes(), kind);
    Ok(Some((text, now)))
}

/// `part`'s own text in `whole`, another text of the whole file at `path`
/// (T0262), or `Ok(None)` when that cannot be told: `whole` must have what the
/// file has before the part and after it, byte for byte, and the file must
/// still hold the part. So a save of the part with this text makes the file
/// `whole`, exactly.
///
/// Reads no more of the file than the part and as much as `whole` is long.
pub fn part_in_text<'a>(
    path: &Path,
    part: &FilePart,
    whole: &'a str,
) -> io::Result<Option<&'a str>> {
    let (mut file, size) = open_regular(path)?;
    let len = whole.len() as u64;
    let after = size.saturating_sub(part.end);
    let Some(end) = len.checked_sub(after).filter(|end| part.start <= *end) else {
        return Ok(None);
    };
    let (start, end) = (part.start as usize, end as usize);
    let bytes = whole.as_bytes();
    let head = FilePart::new(0, &bytes[..start], part.kind);
    let rest = FilePart::new(part.end, &bytes[end..], part.kind);
    for held in [&head, &rest, part] {
        if !holds_part(&mut file, size, held)? {
            return Ok(None);
        }
    }
    Ok(whole.get(start..end))
}

/// Whether `now` is the part whose text was `held`, edited in between
/// (T0254), with nothing in it that was outside the part. `from_start`,
/// `to_end`: the part starts, or ends, with the file, so that edge is known.
///
/// Another edge is known by an unchanged line, with only unchanged lines
/// between it and the edge, that each text holds once: had whole lines moved
/// over the edge, it would be further in, or there twice, unless lines equal
/// to those near the edge came or went too. A part whose first line itself
/// was edited is not told from one that moved: with lines of the same
/// length, both look the same.
fn same_place(held: &str, now: &str, from_start: bool, to_end: bool) -> bool {
    fn lines(text: &str) -> Vec<&str> {
        let line = |line| str::strip_suffix(line, '\n').unwrap_or(line);
        text.split_inclusive('\n').map(line).collect()
    }
    let (held, now) = (lines(held), lines(now));
    let mut times: std::collections::HashMap<&str, [usize; 2]> = Default::default();
    for (side, lines) in [&held, &now].into_iter().enumerate() {
        for line in lines {
            times.entry(line).or_default()[side] += 1;
        }
    }
    let same = |(a, b): &(&&str, &&str)| a == b;
    let once = |(line, _): (&&str, &&str)| times[*line] == [1, 1];
    let mut from_top = held.iter().zip(&now).take_while(same);
    let mut from_bottom = held.iter().rev().zip(now.iter().rev()).take_while(same);
    (from_start || from_top.any(once)) && (to_end || from_bottom.any(once))
}

/// Whether `a` and `b` name the same regular file (T0209), whatever the
/// spelling, a link or a hard link: `same_file::is_same_file` compares the
/// device and inode on Unix, the volume serial and file index on Windows.
///
/// - `Ok(false)` when either does not exist, or is not a regular file: a
///   part is read from a regular file, and opening a FIFO would block.
/// - `Err` when the two cannot be compared (one of them cannot be opened
///   for reading, or its folder cannot be entered): the caller must not
///   take a doubt for another file (T0215).
pub fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    let missing_is_false = |answer: io::Result<bool>| match answer {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        answer => answer,
    };
    let regular = |p: &Path| missing_is_false(std::fs::metadata(p).map(|m| m.is_file()));
    // `b` first: a new name is another file, whatever became of `a`.
    if !regular(b)? || !regular(a)? {
        return Ok(false);
    }
    missing_is_false(same_file::is_same_file(a, b))
}

/// Copies the next `len` bytes of `src` to `dst`, a block at a time.
fn copy_bytes(src: &mut std::fs::File, dst: &mut std::fs::File, len: u64) -> io::Result<()> {
    use std::io::Write;
    let mut buf = vec![0u8; BLOCK.min(len as usize)];
    let mut left = len;
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        src.read_exact(&mut buf[..n])?;
        dst.write_all(&buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}

/// Save a part's edited text over the bytes it was read from (T0209).
///
/// Nothing is written unless the file still holds the part's bytes, the
/// same SHA-256 at the same place: that is when replacing them loses
/// nothing. Bytes added or changed after the part (a log that grew) are
/// kept; a change before the part or inside it, or a file now shorter than
/// its end, is [`PartSaveError::Changed`].
///
/// - **Same length**: the text is written over the part, in place.
/// - **Other length, at most [`IN_PLACE_SUFFIX`] after the part**: the text
///   and the bytes after the part are written from its start, in place, and
///   the file is cut only if it got shorter. The file stays the same file,
///   so a program that still writes it (a logger) keeps writing to it.
/// - **Other length, more after the part**: prefix + text + suffix go to a
///   temp file in the same folder, which replaces the file.
///
/// Known limit: the check and the write are separate calls. Bytes another
/// program writes between them, or after them at an offset it kept from
/// before (a writer without `O_APPEND`), can be lost or misplaced.
///
/// Returns the part as saved: the same start, the text's end and SHA-256.
pub fn save_partial(
    path: &Path,
    content: &str,
    part: &FilePart,
) -> Result<FilePart, PartSaveError> {
    use std::fs::{File, OpenOptions};
    use std::io::Write;

    let saved = FilePart::new(part.start, content.as_bytes(), part.kind);
    let (start, end) = (part.start, part.end);
    let new_len = content.len() as u64;
    let suffix = {
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        let file_size = file.metadata()?.len();
        if !holds_part(&mut file, file_size, part)? {
            return Err(PartSaveError::Changed);
        }
        let suffix = file_size - end;
        if new_len == end - start || suffix <= IN_PLACE_SUFFIX {
            let mut tail = Vec::new();
            if new_len != end - start {
                tail.resize(suffix as usize, 0);
                file.seek(SeekFrom::Start(end))?;
                file.read_exact(&mut tail)?;
            }
            file.seek(SeekFrom::Start(start))?;
            let new_size = start + new_len + tail.len() as u64;
            return file
                .write_all(content.as_bytes())
                .and_then(|()| file.write_all(&tail))
                .and_then(|()| {
                    if new_len != end - start && new_size < file_size {
                        file.set_len(new_size)?;
                    }
                    file.flush()
                })
                .map(|()| saved)
                .map_err(PartSaveError::HalfWritten);
        }
        suffix
    };

    // More than IN_PLACE_SUFFIX after a part whose length changed: write
    // prefix + new content + suffix to a temp file, then rename. The file
    // above is closed first (Windows renames no open file).
    let dir = path.parent().unwrap_or(Path::new("."));
    let temp_path = dir.join(format!(
        ".ferrispad_save_{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp")
    ));

    let rebuilt = (|| -> io::Result<()> {
        let mut src = File::open(path)?;
        let mut dst = File::create(&temp_path)?;
        copy_bytes(&mut src, &mut dst, start)?;
        dst.write_all(content.as_bytes())?;
        src.seek(SeekFrom::Start(end))?;
        copy_bytes(&mut src, &mut dst, suffix)?;
        dst.flush()?;
        // Windows renames no open file.
        drop((src, dst));
        // Atomic rename (same filesystem).
        std::fs::rename(&temp_path, path)
    })();
    // A failed copy or rename leaves no temp file behind.
    if let Err(e) = rebuilt {
        let _ = std::fs::remove_file(&temp_path);
        return Err(e.into());
    }

    Ok(saved)
}

/// Format file size for display (e.g., "1.5 GB")
pub fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} bytes", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0254: `kind`'s part of a file that holds `before`, looked for in the
    /// file once it holds `after`: its text and its kind, or `None` when it
    /// cannot be told.
    fn found_now(before: &str, kind: PartKind, after: &str) -> Option<(String, PartKind)> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), before).unwrap();
        let (held, part) = read_part(file.path(), kind, u64::MAX).unwrap();
        std::fs::write(file.path(), after).unwrap();
        let old_size = Some(before.len() as u64);
        let (text, now) = part_now(file.path(), &part, &held, old_size, u64::MAX).unwrap()?;
        assert_eq!(now, FilePart::new(part.start, text.as_bytes(), now.kind));
        Some((text, now.kind))
    }

    /// T0262: every part of small files, in every text of a few lines: the
    /// part is found exactly when a save of it makes the file that text.
    #[test]
    fn part_in_text_makes_the_file_that_text_or_is_none() {
        let texts: Vec<String> = (0..=3u32)
            .flat_map(|n| (0..3usize.pow(n)).map(move |i| (n, i)))
            .flat_map(|(n, mut i)| {
                let mut text = String::new();
                for _ in 0..n {
                    text += ["\n", "a\n", "é\n"][i % 3];
                    i /= 3;
                }
                let no_line_end = text.trim_end_matches('\n').to_string();
                [text, no_line_end]
            })
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        let mut found = 0;
        for disk in texts.iter().step_by(3) {
            std::fs::write(&path, disk).unwrap();
            let lines = disk.lines().count();
            let tails = (1..=lines).map(|lines| PartKind::Tail { lines });
            let ranges = (1..=lines)
                .flat_map(|first| (first..=lines).map(move |last| PartKind::Lines { first, last }));
            for kind in tails.chain(ranges) {
                let (_, part) = read_part(&path, kind, u64::MAX).unwrap();
                let (start, end) = (part.start as usize, part.end as usize);
                let (before, after) = (&disk[..start], &disk[end..]);
                for whole in &texts {
                    let text = part_in_text(&path, &part, whole).unwrap();
                    let exists = whole.len() >= before.len() + after.len()
                        && whole.starts_with(before)
                        && whole.ends_with(after);
                    assert_eq!(text.is_some(), exists, "{disk:?} {kind:?} {whole:?}");
                    if let Some(text) = text {
                        assert_eq!(&format!("{before}{text}{after}"), whole);
                        found += 1;
                    }
                }
            }
        }
        assert!(found > 1000, "only {found} found");
    }

    /// T0262: a file that no longer holds the part, is shorter, or is gone.
    #[test]
    fn part_in_text_of_a_file_that_changed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, "a\nb\nc\n").unwrap();
        let kind = PartKind::Lines { first: 2, last: 2 };
        let (_, part) = read_part(&path, kind, u64::MAX).unwrap();
        let found = |disk: &str| {
            std::fs::write(&path, disk).unwrap();
            part_in_text(&path, &part, "a\nB\nc\n").unwrap()
        };
        assert_eq!(found("a\nb\nc\n"), Some("B\n"));
        assert_eq!(found("a\nx\nc\n"), None, "the part changed");
        assert_eq!(found("a\nb\nc\nd\n"), None, "the file grew");
        assert_eq!(found("a\n"), None, "the part is gone");
        assert_eq!(found(""), None);
        std::fs::remove_file(&path).unwrap();
        assert!(part_in_text(&path, &part, "a\nB\nc\n").is_err());
    }

    /// T0254: a tail and a range of a file that changed, lines of one length
    /// (so that a line added or removed before the part leaves its start at
    /// a line start). What is found is the part, never a line from outside
    /// it; else nothing.
    #[test]
    fn part_now_is_the_same_part_or_none() {
        let line = |n: usize| format!("line {n:02}\n");
        let lines = |from: usize, to: usize| (from..=to).map(line).collect::<String>();
        let tail = PartKind::Tail { lines: 5 };
        let range = |first, last| PartKind::Lines { first, last };
        let all = lines(1, 20);
        let edit = |n: usize, by: &str| all.replace(&line(n), by);

        // (what, the file now, its tail, its lines 11-15)
        type Row = (
            &'static str,
            String,
            Option<String>,
            Option<(String, usize)>,
        );
        let same = lines(11, 15);
        let last5 = lines(16, 20);
        let mid = |n: usize, by: &str| same.replace(&line(n), by);
        let end = |n: usize, by: &str| last5.replace(&line(n), by);
        let table: Vec<Row> = vec![
            (
                "unchanged",
                all.clone(),
                Some(last5.clone()),
                Some((same.clone(), 15)),
            ),
            (
                "a line before both edited, same length",
                edit(3, "LINE 03\n"),
                Some(last5.clone()),
                Some((same.clone(), 15)),
            ),
            (
                "grown",
                all.clone() + "new\n",
                Some(last5.clone() + "new\n"),
                Some((same.clone(), 15)),
            ),
            (
                "grown, last line edited",
                edit(20, "x\n") + "new\n",
                Some(end(20, "x\n") + "new\n"),
                Some((same.clone(), 15)),
            ),
            (
                "a line inside the range edited, and grown",
                edit(13, "longer 13\n") + "new\n",
                None,
                None,
            ),
            (
                "the range's first line edited, longer",
                edit(11, "longer 11\n"),
                None,
                None,
            ),
            (
                "the range's last line edited, longer",
                edit(15, "longer 15\n"),
                None,
                None,
            ),
            (
                "the range's last line edited, and grown",
                edit(15, "longer 15\n") + "new\n",
                None,
                None,
            ),
            (
                "two lines added in the range",
                edit(13, "a\nb\nline 13\n"),
                None,
                Some((mid(13, "a\nb\nline 13\n"), 17)),
            ),
            (
                "a line removed in the range",
                edit(13, ""),
                None,
                Some((mid(13, ""), 14)),
            ),
            (
                "every line of the range edited",
                all.replace(&same, "a\nb\nc\nd\ne\n"),
                None,
                None,
            ),
            (
                "the tail's first line edited",
                edit(16, "first\n"),
                None,
                Some((same.clone(), 15)),
            ),
            (
                "a line added in the tail",
                edit(18, "line 18\nnew\n"),
                Some(end(18, "line 18\nnew\n")),
                Some((same.clone(), 15)),
            ),
            (
                "the tail's last two lines cut",
                lines(1, 18),
                Some(lines(16, 18)),
                Some((same.clone(), 15)),
            ),
            (
                "cut inside the tail's last line",
                all[..all.len() - 3].to_string(),
                Some(last5[..last5.len() - 3].into()),
                Some((same.clone(), 15)),
            ),
            ("cut inside the range", lines(1, 13), None, None),
            ("cut before both", lines(1, 4), None, None),
            (
                "cut where the tail starts",
                lines(1, 15),
                None,
                Some((same.clone(), 15)),
            ),
            ("empty", String::new(), None, None),
            ("a line added at the top", line(99) + &all, None, None),
            ("a line removed at the top", lines(2, 20), None, None),
            (
                "three bytes removed before both",
                all.replacen("line 03", "l 03", 1),
                None,
                None,
            ),
            (
                "a line added at the top, the parts edited",
                line(99) + &edit(13, "x\n").replace(&line(18), "y\n"),
                None,
                None,
            ),
            (
                "a line moved from the tail to the top",
                line(18) + &edit(18, ""),
                None,
                None,
            ),
            (
                "a line moved from the range to the top",
                line(13) + &edit(13, ""),
                Some(last5.clone()),
                None,
            ),
            (
                "a line after the range moved into it",
                edit(18, "").replace(&line(12), &(line(12) + &line(18))),
                None,
                None,
            ),
            ("replaced", lines(50, 80), None, None),
        ];
        for (what, now, tail_now, range_now) in table {
            assert_eq!(
                found_now(&all, tail, &now),
                tail_now.map(|text| (text, tail)),
                "the tail: {what}"
            );
            let expected = range_now.map(|(text, last)| (text, range(11, last)));
            assert_eq!(
                found_now(&all, range(11, 15), &now),
                expected,
                "lines 11-15: {what}"
            );
        }
    }

    /// T0254: a part's edges that are not whole lines, and parts with
    /// nothing in them.
    #[test]
    fn part_now_at_a_parts_edges() {
        let tail = |lines| PartKind::Tail { lines };
        let range = |first, last| PartKind::Lines { first, last };
        let some = |text: &str, kind| Some((text.to_string(), kind));
        // A last line without its line end that went on is another line: a
        // range may end inside it now, a tail does not.
        let open = "a\nb\nc";
        for on in [
            "a\nb\nc and more\nd\n",
            "a\nb\nc and more\n",
            "a\nb\nc\nd\n",
        ] {
            assert_eq!(found_now(open, range(2, 3), on), None);
            assert_eq!(found_now(open, tail(2), on), some(&on[2..], tail(2)));
        }
        assert_eq!(
            found_now(open, range(1, 2), "a\nb\nc and more\nd\n"),
            some("a\nb\n", range(1, 2))
        );
        // A range that reached the end of the file. Its lines are all there:
        // the ones added after them are not its own. One of them changed too:
        // what was added at the end is not told from it, and it shows what a
        // tail does, with its name for all of the lines.
        let before = "a\nb\nc\nd\n";
        let grown = "a\nb\nc\nd\ne\n";
        assert_eq!(
            found_now(before, range(2, 4), grown),
            some("b\nc\nd\n", range(2, 4))
        );
        let edited = "a\nb\nC\nd\ne\n";
        assert_eq!(
            found_now(before, range(2, 4), edited),
            some("b\nC\nd\ne\n", range(2, 5))
        );
        assert_eq!(
            found_now(before, tail(3), edited),
            some("b\nC\nd\ne\n", tail(3))
        );
        assert_eq!(found_now(before, range(2, 4), "+\na\nb\nC\nd\n"), None);
        // CRLF, and all of its line ends changed.
        let crlf = "a\r\nb\r\nc\r\n";
        assert_eq!(
            found_now(crlf, tail(2), "a\r\nb\r\nC\r\n"),
            some("b\r\nC\r\n", tail(2))
        );
        assert_eq!(found_now(crlf, tail(2), "a\nb\nc\n"), None);
        // The start of the file does not move: a byte order mark goes.
        assert_eq!(
            found_now("\u{FEFF}a\nb\nc\n", range(1, 2), "a\nb\nc\n"),
            some("a\nb\n", range(1, 2))
        );
        // An empty file that got lines, and a file that lost all of them.
        assert_eq!(found_now("", tail(9), "a\n"), some("a\n", tail(9)));
        assert_eq!(found_now("a\nb\n", tail(9), ""), some("", tail(9)));
        assert_eq!(found_now("a\nb\n", range(1, 2), ""), None);
        // The same line again and again: where it was added is not told.
        assert_eq!(found_now("x\nx\nx\n", tail(2), "x\ny\nx\nx\nx\n"), None);
    }

    /// T0254: a part whose bytes are cut anywhere, as a session file (which
    /// is untrusted) can name it, or with nothing in it, is found or not,
    /// with no panic. One that starts inside a character is not found.
    #[test]
    fn part_now_takes_any_part() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let bytes = "one\nca\u{e8} \u{20ac}\nthree\n".as_bytes();
        std::fs::write(file.path(), bytes).unwrap();
        let kinds = [
            PartKind::Tail { lines: 0 },
            PartKind::Lines { first: 0, last: 0 },
            PartKind::Lines {
                first: usize::MAX,
                last: 1,
            },
        ];
        let len = bytes.len();
        for kind in kinds {
            for start in (0..=len + 1).chain([usize::MAX]) {
                for end in (0..=len + 1).chain([usize::MAX]) {
                    let own = bytes.get(start..end).unwrap_or_default();
                    let mut part = FilePart::new(0, own, kind);
                    (part.start, part.end) = (start as u64, end as u64);
                    for held in ["", "three\n", "ca", "\n\n\n\n\n\n"] {
                        for old_size in [None, Some(0), Some(len as u64), Some(u64::MAX)] {
                            let now = part_now(file.path(), &part, held, old_size, 1000);
                            if let Ok(Some((text, now))) = now {
                                assert_eq!(now.start, part.start);
                                assert!(bytes[start..].starts_with(text.as_bytes()));
                            }
                        }
                    }
                }
            }
        }
        // The two bytes of U+00E8 are 6 and 7: a part from 7 on.
        let part = FilePart::new(7, &bytes[7..], PartKind::Tail { lines: 2 });
        assert_eq!(part_now(file.path(), &part, "", None, 1000).unwrap(), None);
    }

    /// T0254: only the part is read, not the file before it: here 8 GiB
    /// (a hole, so no disk is used). A part over the limit is refused.
    #[cfg(target_os = "linux")]
    #[test]
    fn part_now_reads_the_part_of_a_huge_file_only() {
        use std::io::Write;
        let bytes_read = || -> u64 {
            let io = std::fs::read_to_string("/proc/thread-self/io").unwrap();
            let line = io.lines().find_map(|l| l.strip_prefix("rchar: "));
            line.unwrap().parse().unwrap()
        };
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let hole = 8 * 1024 * 1024 * 1024;
        file.as_file().set_len(hole).unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        file.write_all(b"\nline 1\nline 2\n").unwrap();
        let kind = PartKind::Tail { lines: 2 };
        let (held, part) = read_part(file.path(), kind, 1000).unwrap();
        file.write_all(b"line 3\n").unwrap();
        let old = Some(part.end);

        // The count's own read of /proc is not the file's.
        let (first, before) = (bytes_read(), bytes_read());
        let now = part_now(file.path(), &part, &held, old, 1000).unwrap();
        let read = bytes_read() - before - (before - first);
        assert_eq!(now.unwrap().0, "line 1\nline 2\nline 3\n");
        println!("read {read} bytes of a file of {hole}");
        assert!(read < 50, "read {read} bytes");

        let over = part_now(file.path(), &part, &held, old, 20).unwrap_err();
        assert_eq!(over.kind(), io::ErrorKind::FileTooLarge);
    }

    /// T0254: random changes to a file with blank and repeated lines among its
    /// own. What is found is the part with its own changes, nothing from
    /// outside it, and with every line of the part that the file still has.
    /// Of equal lines only the number is checked: the file does not say
    /// which one is which.
    #[test]
    fn part_now_never_takes_a_line_from_outside() {
        let mut seed = 1u64;
        let mut random = move |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let file = tempfile::NamedTempFile::new().unwrap();
        let (mut found, mut wrong) = (0, Vec::new());
        for round in 0..20_000 {
            let mut lines: Vec<String> = (0..12)
                .map(|n| match random(6) {
                    0 => "\n".to_string(),
                    1 => "same 00\n".to_string(),
                    _ => format!("line {n:02}\n"),
                })
                .collect();
            let original = lines.clone();
            let before = lines.concat();
            std::fs::write(file.path(), &before).unwrap();
            let (kind, inside) = match round % 3 {
                0 => (PartKind::Tail { lines: 4 }, 8..12),
                1 => (PartKind::Lines { first: 5, last: 8 }, 4..8),
                _ => (PartKind::Lines { first: 9, last: 12 }, 8..12),
            };
            let (held, part) = read_part(file.path(), kind, 1000).unwrap();
            let (mut log, mut added) = (Vec::new(), Vec::new());
            for i in 0..1 + random(3) {
                let new = match random(8) {
                    // A copy of a line of the file, as a new block's "}" is.
                    7 => original[random(12)].clone(),
                    0 => "\n".to_string(),
                    1 => "same 00\n".to_string(),
                    n => format!("new{i:02}{}\n", "x".repeat(n % 2 * 2)),
                };
                added.push(new.clone());
                let at = random(lines.len());
                let what = random(3);
                log.push((what, at, new.clone()));
                match what {
                    0 => lines.insert(at, new),
                    1 => lines[at] = new,
                    _ => drop(lines.remove(at)),
                }
            }
            let after = lines.concat();
            std::fs::write(file.path(), &after).unwrap();
            let old = Some(before.len() as u64);
            let now = part_now(file.path(), &part, &held, old, 1000).unwrap();
            let Some((text, _)) = now else { continue };
            found += 1;
            let text: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
            let times = |lines: &[String], line| lines.iter().filter(|l| *l == line).count();
            let bad = lines.iter().chain(&text).any(|line| {
                let (own, new) = (times(&original[inside.clone()], line), times(&added, line));
                let outside = times(&original, line) - own;
                let shown = times(&text, line);
                shown > own + new || times(&lines, line).saturating_sub(shown) > outside + new
            });
            if bad {
                wrong.push((original, kind, log, text));
            }
        }
        println!("{found} found");
        assert!(found > 3_000, "{found} found");
        assert!(wrong.is_empty(), "{} wrong: {:?}", wrong.len(), wrong[0]);
    }

    /// T0254, review of #530: a part that no longer starts at a line start
    /// is not told by its lines. A blank first line is equal to what is left
    /// of the line whose line end the start fell on.
    #[test]
    fn part_now_starts_at_a_line_start() {
        let line = |n: usize| match n {
            11 => "\n".to_string(),
            n => format!("line {n:03}\n"),
        };
        let lines = |from: usize, to: usize| (from..=to).map(line).collect::<String>();
        let tail = |lines| PartKind::Tail { lines };
        let range = PartKind::Lines {
            first: 11,
            last: 15,
        };
        assert_eq!(found_now(&lines(1, 20), tail(10), &lines(2, 20)), None);
        assert_eq!(found_now(&lines(1, 20), range, &lines(2, 20)), None);
        // The same at a range's end, one byte short of a line's own.
        let before = "a\nb\nsame\n\nline\nc\n";
        let range = PartKind::Lines { first: 1, last: 3 };
        assert_eq!(found_now(before, range, "a\nb\n+++\nsame\nsame\nc\n"), None);
        let before = "aaa\n}\nbbb\nccc\n";
        assert_eq!(found_now(before, tail(3), "xx{ }\nzzz\n"), None);
        // An edit before the part took the line end just before it: its bytes
        // are all there, and begin inside a line now.
        let before = "l1\nab\n\ncd\n";
        assert_eq!(found_now(before, tail(2), "l1\nabc\ncd\n"), None);
        // One that began inside a line when it was read, as a session file
        // can name it.
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), "one two\nthree\n").unwrap();
        for kind in [tail(2), PartKind::Lines { first: 1, last: 2 }] {
            let part = FilePart::new(4, b"two\nthree\n", kind);
            let now = part_now(file.path(), &part, "two\nthree\n", Some(14), 1000);
            assert_eq!(now.unwrap(), None);
        }
    }

    /// T0254, review of #530: a line that is also just outside the part does
    /// not show where the part is, whichever text it is twice in.
    #[test]
    fn part_now_is_not_told_by_a_line_that_is_there_twice() {
        let tail = PartKind::Tail { lines: 3 };
        let range = |first, last| PartKind::Lines { first, last };
        // Twice in the file now: "same" came in from above, or from below.
        let before = "a\nsame\nsame\nb\nc\n";
        let moved = "++++++\nsame\nsame\nb\nC\n";
        assert_eq!(found_now(before, tail, moved), None);
        assert_eq!(
            found_now("a\nb\nsame\nsame\n", range(1, 3), "a\nsame\nsame\n++++\n"),
            None
        );
        // Twice in the part as it was: "same" is its second line now.
        let before = "a\nb\nsame\nsame\nc\nd\n";
        let tail = PartKind::Tail { lines: 4 };
        assert_eq!(found_now(before, tail, "+++\nsame\nc\nD\n"), None);
    }

    /// T0254, second review of #530: lines added in a range that end as it
    /// ends. As many lines as before stop at the new "}", with two of the
    /// range's own lines left out, though they are still in the file.
    #[test]
    fn part_now_has_every_line_of_a_range_that_grew() {
        let before = "use x;\n\nfn a() {\n  one();\n  two();\n}\n\nfn z() {\n}\n";
        let new = "  new1();\n  new2();\n}\nfn b() {\n";
        let after = before.replace("fn a() {\n", &format!("fn a() {{\n{new}"));
        let own = format!("fn a() {{\n{new}  one();\n  two();\n}}\n");
        assert_eq!(
            found_now(before, PartKind::Lines { first: 3, last: 6 }, &after),
            Some((own, PartKind::Lines { first: 3, last: 10 }))
        );
    }

    /// T0254, review of #530: with unsaved edits, the tab's lines are not
    /// the part's, and do not show where it ends or starts.
    #[test]
    fn part_now_is_not_told_by_unsaved_lines() {
        let before = "a\nb\nu\nm\nv\nw\nx\ny\n";
        let file = tempfile::NamedTempFile::new().unwrap();
        let now = |kind, held: &str, after: &str| {
            std::fs::write(file.path(), before).unwrap();
            let (_, part) = read_part(file.path(), kind, 1000).unwrap();
            std::fs::write(file.path(), after).unwrap();
            let old = Some(before.len() as u64);
            let now = part_now(file.path(), &part, held, old, 1000).unwrap();
            now.map(|(text, _)| text)
        };
        let range = PartKind::Lines { first: 3, last: 6 };
        let edited = before.replace('m', "m2");
        // "w" deleted in the tab; "x" typed, which is the next line outside.
        assert_eq!(now(range, "u\nm\nv\n", &edited), None);
        assert_eq!(now(range, "u\nm\nv\nw\nx\n", &edited), None);
        let removed = before.replace("m\n", "");
        assert_eq!(now(range, "u\nm\nv\nw\nx\n", &removed), None);
        // "b" typed at the top of a tail, and a line added before it.
        let tail = PartKind::Tail { lines: 6 };
        let added = "+\n".to_string() + before;
        assert_eq!(now(tail, "b\nu\nm\nv\nw\nx\ny\n", &added), None);
        // The part's bytes are all there: no need.
        assert_eq!(now(range, "u\n", before).as_deref(), Some("u\nm\nv\nw\n"));
    }

    /// T0254, review of #530: a line removed in a range brings the next line
    /// into as many lines as before. That one may be not UTF-8, or longer
    /// than the limit; the range is found all the same. In the range itself,
    /// both are refused, with the reason.
    #[test]
    fn part_now_does_not_need_the_line_after_a_range() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut long = vec![b'y'; 200];
        long.push(b'\n');
        for after in [b"caf\xe9\n".to_vec(), long] {
            let write = |lines: &str| {
                let mut bytes = lines.as_bytes().to_vec();
                bytes.extend(&after);
                std::fs::write(file.path(), &bytes).unwrap();
                Some(bytes.len() as u64)
            };
            let old = write("a\nb\nc\nd\n");
            let kind = PartKind::Lines { first: 2, last: 4 };
            let (held, part) = read_part(file.path(), kind, 100).unwrap();
            write("a\nb\nd\n");
            let (text, now) = part_now(file.path(), &part, &held, old, 100)
                .unwrap()
                .unwrap();
            assert_eq!(text, "b\nd\n");
            assert_eq!(now.kind, PartKind::Lines { first: 2, last: 3 });
        }
        let refused = |c: &[u8]| {
            let old = b"a\nb\nc\nd\ne\n";
            std::fs::write(file.path(), old).unwrap();
            let kind = PartKind::Lines { first: 2, last: 4 };
            let (held, part) = read_part(file.path(), kind, 100).unwrap();
            std::fs::write(file.path(), [b"a\nb\n", c, b"\nd\ne\n"].concat()).unwrap();
            let size = Some(old.len() as u64);
            part_now(file.path(), &part, &held, size, 100).map_err(|e| e.kind())
        };
        assert_eq!(refused(b"caf\xe9"), Err(io::ErrorKind::InvalidData));
        assert_eq!(refused(&[b'y'; 200]), Err(io::ErrorKind::FileTooLarge));
    }

    /// T0254, review of #530: a part with nothing in it, saved so, is
    /// anywhere, so it is not told. The tail of an empty file is.
    #[test]
    fn part_now_of_an_empty_part() {
        let file = tempfile::NamedTempFile::new().unwrap();
        for kind in [
            PartKind::Tail { lines: 2 },
            PartKind::Lines { first: 2, last: 3 },
        ] {
            let part = FilePart::new(2, b"", kind);
            for text in ["a\n", "+\na\n"] {
                std::fs::write(file.path(), text).unwrap();
                let now = part_now(file.path(), &part, "", Some(2), 100).unwrap();
                assert_eq!(now, None);
            }
        }
        let tail = PartKind::Tail { lines: 2 };
        assert_eq!(found_now("", tail, "a\n"), Some(("a\n".into(), tail)));
    }

    /// T0211: a tail or a range up to the cap is read; one byte more is
    /// refused (`FileTooLarge`), however its lines fall: one long line, a
    /// tail of a file with no line end, a long line before a range (which
    /// is skipped, not refused).
    #[test]
    fn a_part_over_the_cap_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.log");
        let long = "y".repeat(3 * BLOCK);
        std::fs::write(&path, format!("{long}\nab\ncd\n")).unwrap();
        let refused = |r: io::Result<(String, FilePart)>| {
            r.err().map(|e| e.kind()) == Some(io::ErrorKind::FileTooLarge)
        };
        let lines = |first, last| PartKind::Lines { first, last };
        let tail = |lines| PartKind::Tail { lines };
        // "ab\ncd\n" is 6 bytes.
        assert_eq!(read_part(&path, tail(2), 6).unwrap().0, "ab\ncd\n");
        assert!(
            refused(read_part(&path, tail(2), 5)),
            "a tail one byte over"
        );
        assert_eq!(read_part(&path, lines(2, 3), 6).unwrap().0, "ab\ncd\n");
        assert!(
            refused(read_part(&path, lines(2, 3), 5)),
            "a range one byte over"
        );
        let long_line = long.len() as u64 + 1;
        assert!(
            refused(read_part(&path, lines(1, 1), long_line - 1)),
            "a long line"
        );
        assert_eq!(
            read_part(&path, lines(1, 1), long_line).unwrap().0.len() as u64,
            long_line
        );
        assert!(
            refused(read_part(&path, tail(3), BLOCK as u64)),
            "a tail with a long line"
        );
        std::fs::write(&path, &long).unwrap();
        assert!(
            refused(read_part(&path, tail(1), BLOCK as u64)),
            "no line end at all"
        );
        std::fs::write(&path, format!("{long}\nab\n")).unwrap();
        let (text, part) = read_part(&path, lines(2, 2), 3).unwrap();
        assert_eq!((text.as_str(), part.start), ("ab\n", long.len() as u64 + 1));
    }

    /// Whether `kind`'s part, `len` bytes of a file of two lines (`x`, then
    /// `long` bytes with no line end), is read with a limit of exactly
    /// `len` bytes, and refused with one byte less.
    fn check_exactly_the_limit(kind: PartKind, long: usize, len: usize) {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut bytes = b"x\n".to_vec();
        bytes.resize(2 + long, b'y');
        std::fs::write(file.path(), &bytes).unwrap();
        let read = |max: usize| {
            read_part(file.path(), kind, max as u64)
                .map(|(text, _)| text.len())
                .map_err(|e| e.kind())
        };
        let what = format!("{kind:?}, {len} bytes");
        assert_eq!(read(len), Ok(len), "{what}: at the limit");
        assert_eq!(
            read(len - 1),
            Err(io::ErrorKind::FileTooLarge),
            "{what}: one byte over"
        );
    }

    /// T0215: lines of exactly the editable limit are read, one byte more
    /// is refused.
    #[test]
    fn read_chunk_takes_exactly_the_limit() {
        check_exactly_the_limit(PartKind::Lines { first: 2, last: 2 }, 10, 10);
    }

    /// T0215: the same for a tail that starts inside the first block read,
    /// one that starts just where that block does (the line end before it
    /// is not read yet), and one that is a whole file longer than it.
    #[test]
    fn read_tail_takes_exactly_the_limit() {
        for (lines, long, len) in [(1, 10, 10), (1, BLOCK, BLOCK), (9, BLOCK, BLOCK + 2)] {
            check_exactly_the_limit(PartKind::Tail { lines }, long, len);
        }
    }

    /// A file of `giant` bytes `a`, then `suffix`, made as it is read (never
    /// held), which counts the bytes read from it.
    struct GiantLine {
        giant: u64,
        suffix: &'static [u8],
        pos: u64,
        read: u64,
    }

    impl GiantLine {
        fn new(giant: u64, suffix: &'static [u8]) -> Self {
            GiantLine {
                giant,
                suffix,
                pos: 0,
                read: 0,
            }
        }

        fn len(&self) -> u64 {
            self.giant + self.suffix.len() as u64
        }
    }

    impl Read for GiantLine {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.len().saturating_sub(self.pos) as usize);
            for (i, b) in buf[..n].iter_mut().enumerate() {
                let at = self.pos + i as u64;
                *b = if at < self.giant {
                    b'a'
                } else {
                    self.suffix[(at - self.giant) as usize]
                };
            }
            self.pos += n as u64;
            self.read += n as u64;
            Ok(n)
        }
    }

    impl Seek for GiantLine {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.pos = match to {
                SeekFrom::Start(at) => at,
                SeekFrom::End(by) => self.len().saturating_add_signed(by),
                SeekFrom::Current(by) => self.pos.saturating_add_signed(by),
            };
            Ok(self.pos)
        }
    }

    /// T0211, red first (review): a tail is refused, or read, without the
    /// giant line before it. Once its `lines` line ends are read, its start
    /// is known: the line before it is not read. (It was read to its start,
    /// however long: 64 MiB here.)
    #[test]
    fn a_tail_never_reads_the_line_before_it() {
        const GIANT: u64 = 64 * 1024 * 1024;
        const MAX: u64 = 64 * 1024;
        // One block, and the next one at most.
        const READ: u64 = 3 * BLOCK as u64;
        for (suffix, lines, want) in [
            // A small tail, with no last line end.
            (&b"\nab\ncd"[..], 2, Some("ab\ncd")),
            (&b"\nab\ncd\n"[..], 2, Some("ab\ncd\n")),
            // The tail is the whole file: too large.
            (&b"\nab\n"[..], 2, None),
            (&b"\nab\n"[..], 5, None),
            (&b"\nab"[..], 2, None),
        ] {
            let what = format!("tail({lines}) of {GIANT} a + {suffix:?}");
            let mut file = GiantLine::new(GIANT, suffix);
            let size = file.len();
            let got = read_tail_from(&mut file, size, lines, MAX);
            match want {
                Some(text) => assert_eq!(got.unwrap().0, text, "{what}"),
                None => assert_eq!(
                    got.err().map(|e| e.kind()),
                    Some(io::ErrorKind::FileTooLarge),
                    "{what}"
                ),
            }
            assert!(
                file.read <= READ,
                "{what}: {} bytes read, more than {READ}",
                file.read
            );
        }
    }

    /// T0211: a part was read as exactly its own bytes: the same length
    /// and digest, not a prefix, not other bytes of the same length.
    #[test]
    fn a_part_was_read_as_its_own_bytes_only() {
        let part = FilePart::new(7, b"line 2\n", PartKind::Tail { lines: 1 });
        assert!(part.was_read_as(b"line 2\n"));
        assert!(!part.was_read_as(b"line 3\n"), "other bytes");
        assert!(!part.was_read_as(b"line 2"), "a prefix");
        assert!(!part.was_read_as(b"line 2\n\n"), "longer");
        assert!(!part.was_read_as(b""), "empty");
    }

    #[test]
    fn test_format_size_bytes() {
        assert_eq!(format_size(500), "500 bytes");
    }

    #[test]
    fn test_format_size_kb() {
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
    }

    #[test]
    fn test_format_size_mb() {
        assert_eq!(format_size(1024 * 1024), "1.0 MB");
        assert_eq!(format_size(150 * 1024 * 1024), "150.0 MB");
    }

    #[test]
    fn test_format_size_gb() {
        assert_eq!(format_size(1024 * 1024 * 1024), "1.0 GB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn test_thresholds_default() {
        // Normal: under 50 MB
        assert!(matches!(
            check_file_size_from_value(30 * 1024 * 1024, 50, 150),
            FileSizeCheck::Normal(_)
        ));

        // Large: 50 MB to 150 MB (show warning but allow editing)
        assert!(matches!(
            check_file_size_from_value(100 * 1024 * 1024, 50, 150),
            FileSizeCheck::Large(_)
        ));

        // Too large: over 150 MB (read-only viewer only)
        assert!(matches!(
            check_file_size_from_value(200 * 1024 * 1024, 50, 150),
            FileSizeCheck::TooLarge(_)
        ));
    }

    #[test]
    fn test_thresholds_custom() {
        // Custom: warning at 10 MB, max at 20 MB
        assert!(matches!(
            check_file_size_from_value(5 * 1024 * 1024, 10, 20),
            FileSizeCheck::Normal(_)
        ));
        assert!(matches!(
            check_file_size_from_value(15 * 1024 * 1024, 10, 20),
            FileSizeCheck::Large(_)
        ));
        assert!(matches!(
            check_file_size_from_value(25 * 1024 * 1024, 10, 20),
            FileSizeCheck::TooLarge(_)
        ));
    }

    #[test]
    fn test_thresholds_warning_equals_max() {
        // When warning >= max, Large tier is skipped
        assert!(matches!(
            check_file_size_from_value(40 * 1024 * 1024, 50, 50),
            FileSizeCheck::Normal(_)
        ));
        assert!(matches!(
            check_file_size_from_value(60 * 1024 * 1024, 50, 50),
            FileSizeCheck::TooLarge(_)
        ));
    }

    // Helper for testing without actual files
    fn check_file_size_from_value(
        size: u64,
        warning_mb: u64,
        max_editable_mb: u64,
    ) -> FileSizeCheck {
        let max_editable = max_editable_mb * 1024 * 1024;
        let warning = warning_mb * 1024 * 1024;
        if size > max_editable {
            FileSizeCheck::TooLarge(size)
        } else if size > warning {
            FileSizeCheck::Large(size)
        } else {
            FileSizeCheck::Normal(size)
        }
    }

    #[test]
    fn test_read_tail_basic() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "line 1").unwrap();
        writeln!(file, "line 2").unwrap();
        writeln!(file, "line 3").unwrap();
        writeln!(file, "line 4").unwrap();
        writeln!(file, "line 5").unwrap();
        file.flush().unwrap();

        let (tail, start_byte) = read_tail(file.path(), 3, u64::MAX).unwrap();
        assert!(tail.contains("line 3"));
        assert!(tail.contains("line 4"));
        assert!(tail.contains("line 5"));
        assert!(!tail.contains("line 1"));
        assert!(!tail.contains("line 2"));
        // "line 1\n" + "line 2\n" = 14 bytes skipped
        assert_eq!(start_byte, 14);
    }

    #[test]
    fn test_read_tail_more_than_file() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "only line").unwrap();
        file.flush().unwrap();

        let (tail, start_byte) = read_tail(file.path(), 100, u64::MAX).unwrap();
        assert!(tail.contains("only line"));
        assert_eq!(start_byte, 0); // entire file returned
    }

    #[test]
    fn test_read_tail_empty_file() {
        use tempfile::NamedTempFile;

        let file = NamedTempFile::new().unwrap();
        let (tail, _) = read_tail(file.path(), 10, u64::MAX).unwrap();
        assert!(tail.is_empty());
    }

    #[test]
    fn test_read_chunk_basic() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        for i in 1..=10 {
            writeln!(file, "line {}", i).unwrap();
        }
        file.flush().unwrap();

        let (chunk, start_byte, end_byte, _) = read_chunk(file.path(), 3, 5, u64::MAX).unwrap();
        assert!(chunk.contains("line 3"));
        assert!(chunk.contains("line 4"));
        assert!(chunk.contains("line 5"));
        assert!(!chunk.contains("line 1"));
        assert!(!chunk.contains("line 2"));
        assert!(!chunk.contains("line 6"));
        assert!(start_byte > 0);
        assert!(end_byte > start_byte);
    }

    #[test]
    fn test_read_chunk_from_start() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        for i in 1..=5 {
            writeln!(file, "line {}", i).unwrap();
        }
        file.flush().unwrap();

        let (chunk, start_byte, ..) = read_chunk(file.path(), 1, 2, u64::MAX).unwrap();
        assert!(chunk.contains("line 1"));
        assert!(chunk.contains("line 2"));
        assert!(!chunk.contains("line 3"));
        assert_eq!(start_byte, 0);
    }

    #[test]
    fn test_read_chunk_beyond_file() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "line 1").unwrap();
        writeln!(file, "line 2").unwrap();
        file.flush().unwrap();

        let (chunk, ..) = read_chunk(file.path(), 1, 100, u64::MAX).unwrap();
        assert!(chunk.contains("line 1"));
        assert!(chunk.contains("line 2"));
    }

    #[test]
    fn test_read_chunk_invalid_range() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "line 1").unwrap();
        file.flush().unwrap();

        let (chunk, ..) = read_chunk(file.path(), 5, 2, u64::MAX).unwrap();
        assert!(chunk.is_empty());

        let (chunk, ..) = read_chunk(file.path(), 0, 2, u64::MAX).unwrap();
        assert!(chunk.is_empty());
    }

    // Regression (T0014, audit S7): on a CRLF file, `read_tail`'s byte offset
    // must count the `\r` of every skipped line terminator. `str::lines()`
    // strips `\r\n` entirely, so the old `len() + 1` arithmetic undercounted
    // `start_byte` by one byte per skipped CRLF line. `save_partial` then seeked
    // too early and `set_len`-truncated, silently overwriting the prefix and
    // losing data. This test drives the exact save round-trip the app performs.
    #[test]
    fn read_tail_crlf_offset_is_byte_exact_and_save_preserves_prefix() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        // 20 CRLF lines, each "line NN\r\n" = 9 bytes → 180 bytes total.
        let mut original = Vec::new();
        for i in 1..=20u32 {
            original.extend_from_slice(format!("line {:02}\r\n", i).as_bytes());
        }
        assert_eq!(original.len(), 180);

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(&original).unwrap();
        file.flush().unwrap();

        // Last 3 lines → 17 lines skipped × 9 bytes = 153.
        let (tail, start_byte) = read_tail(file.path(), 3, u64::MAX).unwrap();
        assert_eq!(
            start_byte, 153,
            "CRLF offset must count each '\\r'; got the LF-undercounted value"
        );
        assert!(tail.contains("line 18") && tail.contains("line 20"));
        assert!(!tail.contains("line 17"));

        // Save the tail back exactly as the app does (end_byte = file size).
        let part = FilePart::new(start_byte, tail.as_bytes(), PartKind::Tail { lines: 3 });
        assert_eq!(part.end, original.len() as u64);
        save_partial(file.path(), &tail, &part).unwrap();

        // The prefix (lines 1-17, CRLF intact) must survive byte-for-byte; with
        // the undercounted offset it was overwritten and truncated.
        let saved = std::fs::read(file.path()).unwrap();
        assert!(
            saved.len() >= 153,
            "file was truncated into the prefix (data loss)"
        );
        assert_eq!(
            &saved[..153],
            &original[..153],
            "prefix must be preserved byte-for-byte"
        );
    }

    // Regression (T0014, audit S7, criterion 2): the large-file backward-chunk
    // path must derive the offset from raw bytes, not from the
    // `String::from_utf8_lossy` view. A multibyte sequence split at the 1 MiB
    // read boundary turns into U+FFFD (a different byte length), so the old
    // `str::lines()` length arithmetic mismeasured the offset. Byte-oriented
    // counting is immune. The constructed file forces the boundary to fall in
    // the middle of a 3-byte char.
    #[test]
    fn read_tail_large_file_offset_lands_on_line_boundary() {
        use std::io::Write;
        use tempfile::NamedTempFile;

        // Each line is exactly 10 bytes: "01" + "字"(3) + "5678" + "\n".
        // 104_858 lines → 1_048_580 bytes = 1 MiB + 4. The backward read of the
        // last 1 MiB starts at byte 4, i.e. the 3rd byte of the first "字",
        // splitting it mid-codepoint.
        let line = "01字5678\n";
        assert_eq!(line.len(), 10);
        let mut original = Vec::with_capacity(1_048_580);
        for _ in 0..104_858 {
            original.extend_from_slice(line.as_bytes());
        }
        assert_eq!(original.len(), 1_048_580);

        let mut file = NamedTempFile::new().unwrap();
        file.write_all(&original).unwrap();
        file.flush().unwrap();

        let (tail, start_byte) = read_tail(file.path(), 3, u64::MAX).unwrap();

        // The offset must sit exactly after a real '\n', i.e. at a line start.
        assert!(start_byte > 0);
        assert_eq!(
            original[start_byte as usize - 1],
            b'\n',
            "offset must land on a real line boundary, not a lossy-shifted one"
        );
        // And the tail must be the last three clean lines.
        assert_eq!(tail, "01字5678\n01字5678\n01字5678\n");
        assert_eq!(
            &original[start_byte as usize..],
            b"01\xe5\xad\x975678\n01\xe5\xad\x975678\n01\xe5\xad\x975678\n",
        );
    }

    /// T0208: a tail or a chunk is the exact text of the bytes it covers,
    /// line endings and last newline included, and its save writes back
    /// only what was changed.
    mod line_endings {
        use super::super::*;
        use std::io::Write;

        /// Files whose ranges are read: every line ending a file can have.
        fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
            let long = "y".repeat(20_000);
            vec![
                ("CRLF", b"one\r\ntwo\r\nthree\r\n".to_vec()),
                ("CRLF, no last newline", b"one\r\ntwo\r\nthree".to_vec()),
                ("LF", b"one\ntwo\nthree\n".to_vec()),
                ("LF, no last newline", b"one\ntwo\nthree".to_vec()),
                ("mixed", b"one\r\ntwo\nthree\r\nfour\n".to_vec()),
                ("lone CR", b"one\rstill one\r\ntwo\r\r\nthree\r".to_vec()),
                ("BOM", b"\xEF\xBB\xBFone\r\ntwo\r\n".to_vec()),
                ("NUL", b"one\0 after\r\ntwo\r\n".to_vec()),
                (
                    "line longer than a read buffer",
                    format!("one\r\n{long}\r\nthree\r\n").into_bytes(),
                ),
                ("one line", b"only\r\n".to_vec()),
                ("empty lines", b"\r\n\r\n\n".to_vec()),
                (
                    "accents",
                    "caff\u{e8}\r\n\u{20ac} 5\r\n\u{1F600}\r\n"
                        .as_bytes()
                        .to_vec(),
                ),
            ]
        }

        /// A file over the 1 MiB the tail reads from the end at a time.
        fn large() -> Vec<u8> {
            let mut bytes = Vec::new();
            let mut n = 0u32;
            while bytes.len() <= 1024 * 1024 + 100 {
                n += 1;
                let end: &[u8] = if n.is_multiple_of(3) { b"\n" } else { b"\r\n" };
                bytes.extend_from_slice(format!("line {n:07}").as_bytes());
                bytes.extend_from_slice(end);
            }
            bytes.extend_from_slice(b"last, no newline");
            bytes
        }

        fn write(bytes: &[u8]) -> tempfile::NamedTempFile {
            let mut file = tempfile::NamedTempFile::new().unwrap();
            file.write_all(bytes).unwrap();
            file.flush().unwrap();
            file
        }

        /// Where each line starts: byte 0, and after each `\n` but a last one.
        fn line_starts(bytes: &[u8]) -> Vec<usize> {
            if bytes.is_empty() {
                return Vec::new();
            }
            let mut starts = vec![0];
            for (i, &b) in bytes.iter().enumerate() {
                if b == b'\n' && i + 1 < bytes.len() {
                    starts.push(i + 1);
                }
            }
            starts
        }

        /// Lines `first..=last` (1-indexed), as bytes: `[start, end)`.
        fn chunk_bounds(bytes: &[u8], first: usize, last: usize) -> (usize, usize) {
            let starts = line_starts(bytes);
            if first > starts.len() {
                return (bytes.len(), bytes.len());
            }
            (
                starts[first - 1],
                starts.get(last).copied().unwrap_or(bytes.len()),
            )
        }

        /// The last `lines` lines, as bytes: `[start, end of file)`.
        fn tail_start(bytes: &[u8], lines: usize) -> usize {
            let starts = line_starts(bytes);
            if lines == 0 || starts.is_empty() {
                return bytes.len();
            }
            starts[starts.len().saturating_sub(lines)]
        }

        fn text_of(bytes: &[u8]) -> String {
            String::from_utf8_lossy(bytes).into_owned()
        }

        /// `bytes` with `x` put at `at`.
        fn with_x_at(bytes: &[u8], at: usize) -> Vec<u8> {
            let mut out = bytes[..at].to_vec();
            out.push(b'x');
            out.extend_from_slice(&bytes[at..]);
            out
        }

        /// The tail and chunk ranges a test reads in a file of `lines` lines.
        fn tails(lines: usize) -> Vec<usize> {
            (0..=lines + 1).collect()
        }

        fn chunks(lines: usize) -> Vec<(usize, usize)> {
            let mut out = Vec::new();
            for first in 1..=lines + 2 {
                for last in first..=lines + 2 {
                    out.push((first, last));
                }
            }
            out
        }

        fn check_ranges(what: &str, bytes: &[u8], tails: &[usize], chunks: &[(usize, usize)]) {
            let file = write(bytes);
            for &n in tails {
                let (text, start) = read_tail(file.path(), n, u64::MAX).unwrap();
                let want = tail_start(bytes, n);
                assert_eq!(start, want as u64, "{what}, tail {n}: start_byte");
                assert_eq!(
                    text,
                    text_of(&bytes[want..]),
                    "{what}, tail {n}: not the text of its bytes"
                );
            }
            for &(first, last) in chunks {
                let (text, start, end, _) = read_chunk(file.path(), first, last, u64::MAX).unwrap();
                let (s, e) = chunk_bounds(bytes, first, last);
                assert_eq!(
                    (start, end),
                    (s as u64, e as u64),
                    "{what}, lines {first}-{last}: the byte range"
                );
                assert_eq!(
                    text,
                    text_of(&bytes[s..e]),
                    "{what}, lines {first}-{last}: not the text of its bytes"
                );
            }
        }

        #[test]
        fn every_range_is_the_text_of_its_bytes() {
            for (what, bytes) in fixtures() {
                let lines = line_starts(&bytes).len();
                check_ranges(what, &bytes, &tails(lines), &chunks(lines));
            }
            let bytes = large();
            let lines = line_starts(&bytes).len();
            check_ranges(
                "large",
                &bytes,
                &[1, 2, 3, 1000, lines - 1, lines, lines + 1],
                &[(1, 1), (2, 4), (lines - 2, lines), (lines, lines + 5)],
            );
            // A line longer than the block the tail reads from the end: the
            // last block holds the last two line ends and no line start.
            let mut bytes = vec![b'x'; 2 * 1024 * 1024];
            bytes.extend_from_slice(b"\r\nshort\r\n");
            check_ranges(
                "a line longer than the tail's block",
                &bytes,
                &[1, 2, 3],
                &[(1, 1), (1, 2)],
            );
        }

        /// Saves `text + "x"` over `[start, end)`, and the range unedited.
        fn check_save(what: &str, bytes: &[u8], text: &str, start: u64, end: u64) {
            let part = FilePart::new(start, text.as_bytes(), PartKind::Tail { lines: 1 });
            assert_eq!(part.end, end, "{what}: the part's end");
            let file = write(bytes);
            save_partial(file.path(), text, &part).unwrap();
            assert_eq!(
                std::fs::read(file.path()).unwrap(),
                bytes,
                "{what}: an unedited range did not save byte-identical"
            );
            let file = write(bytes);
            save_partial(file.path(), &format!("{text}x"), &part).unwrap();
            assert_eq!(
                std::fs::read(file.path()).unwrap(),
                with_x_at(bytes, end as usize),
                "{what}: more than the edit changed"
            );
        }

        #[test]
        fn an_edited_range_saves_only_the_edit() {
            let mut all = fixtures();
            all.push(("large", large()));
            for (what, bytes) in all {
                let lines = line_starts(&bytes).len();
                let file = write(&bytes);
                for n in [1, 2, lines] {
                    let (text, start) = read_tail(file.path(), n, u64::MAX).unwrap();
                    let end = bytes.len() as u64;
                    check_save(&format!("{what}, tail {n}"), &bytes, &text, start, end);
                }
                for (first, last) in [(1, 1), (1, 2), (2, 2), (2, lines), (1, lines)] {
                    let (text, start, end, _) =
                        read_chunk(file.path(), first, last, u64::MAX).unwrap();
                    let what = format!("{what}, lines {first}-{last}");
                    check_save(&what, &bytes, &text, start, end);
                }
            }
        }

        /// A chunk asked for past the file's last line is an empty range at
        /// the end of the file: saving it changes nothing before it.
        #[test]
        fn a_chunk_past_the_last_line_saves_nothing_over_the_file() {
            let bytes = b"one\r\ntwo\r\n";
            let file = write(bytes);
            let (text, start, end, _) = read_chunk(file.path(), 5, 9, u64::MAX).unwrap();
            assert_eq!(text, "");
            check_save("lines 5-9 of 2", bytes, &text, start, end);
        }

        /// A byte that is not UTF-8 before the range does not matter: the
        /// tail and the chunk after it open (they were refused).
        #[test]
        fn a_byte_that_is_not_utf8_before_the_range_does_not_refuse_it() {
            let bytes = b"caf\xe9\r\ntwo\r\nthree\r\n";
            let file = write(bytes);
            let (text, start) = read_tail(file.path(), 2, u64::MAX).expect("the tail opens");
            assert_eq!((text.as_str(), start), ("two\r\nthree\r\n", 6));
            let (text, start, end, _) =
                read_chunk(file.path(), 2, 2, u64::MAX).expect("the chunk opens");
            assert_eq!((text.as_str(), start, end), ("two\r\n", 6, 11));
        }

        /// A range whose own bytes are not UTF-8 is refused, as a whole open
        /// refuses such a file: its save would rewrite bytes nobody edited.
        #[test]
        fn a_range_with_a_byte_that_is_not_utf8_is_refused() {
            let bytes = b"one\r\ncaf\xe9\r\nthree\r\n";
            let file = write(bytes);
            for (what, read) in [
                (
                    "tail 2",
                    read_tail(file.path(), 2, u64::MAX).map(|(text, _)| text),
                ),
                (
                    "tail 9",
                    read_tail(file.path(), 9, u64::MAX).map(|(text, _)| text),
                ),
                (
                    "lines 2-2",
                    read_chunk(file.path(), 2, 2, u64::MAX).map(|(text, ..)| text),
                ),
                (
                    "lines 1-3",
                    read_chunk(file.path(), 1, 3, u64::MAX).map(|(text, ..)| text),
                ),
            ] {
                let err = read.expect_err(&format!("{what}: a range that is not UTF-8 opened"));
                assert_eq!(err.kind(), io::ErrorKind::InvalidData, "{what}");
                assert_eq!(
                    err.to_string(),
                    "the lines asked for are not valid UTF-8",
                    "{what}"
                );
            }
            assert_eq!(
                std::fs::read(file.path()).unwrap(),
                bytes,
                "the file changed"
            );
        }
    }

    /// T0209: a part is saved over its bytes only while the file still
    /// holds them.
    mod identity {
        use super::*;

        const SIX: &[u8] = b"line 1\nline 2\nline 3\nline 4\nline 5\nline 6\n";

        fn write(bytes: &[u8]) -> tempfile::NamedTempFile {
            let file = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(file.path(), bytes).unwrap();
            file
        }

        /// Lines 3-4 of SIX, as Open Lines reads them.
        fn lines_3_4(path: &Path) -> (String, FilePart) {
            let (text, start, end, _) = read_chunk(path, 3, 4, u64::MAX).unwrap();
            let part = FilePart::new(
                start,
                text.as_bytes(),
                PartKind::Lines { first: 3, last: 4 },
            );
            assert_eq!((part.start, part.end), (start, end));
            (text, part)
        }

        fn refused(result: Result<FilePart, PartSaveError>) -> bool {
            matches!(result, Err(PartSaveError::Changed))
        }

        #[test]
        fn a_changed_file_is_refused_and_left_as_it_is() {
            let cases: [(&str, &[u8]); 4] = [
                (
                    "a line inserted before",
                    b"line 0\nline 1\nline 2\nline 3\nline 4\nline 5\nline 6\n",
                ),
                (
                    "a byte of the part changed",
                    b"line 1\nline 2\nline 3\nline 4!line 5\nline 6\n",
                ),
                ("cut inside the part", b"line 1\nline 2\nline 3\nli"),
                ("emptied", b""),
            ];
            for (what, now) in cases {
                let file = write(SIX);
                let (text, part) = lines_3_4(file.path());
                std::fs::write(file.path(), now).unwrap();
                assert!(
                    refused(save_partial(file.path(), &format!("x{text}"), &part)),
                    "{what}: not refused"
                );
                assert_eq!(
                    std::fs::read(file.path()).unwrap(),
                    now,
                    "{what}: the file changed"
                );
            }
        }

        #[test]
        fn a_reversed_range_is_refused_without_a_panic() {
            let file = write(SIX);
            let part = FilePart {
                start: 21,
                end: 14,
                ..FilePart::new(14, b"line 3\n", PartKind::Lines { first: 3, last: 3 })
            };
            assert!(refused(save_partial(file.path(), "x", &part)));
            assert_eq!(std::fs::read(file.path()).unwrap(), SIX);
        }

        #[test]
        fn a_missing_file_is_not_created() {
            let file = write(SIX);
            let (text, part) = lines_3_4(file.path());
            let path = file.path().to_path_buf();
            drop(file);
            let result = save_partial(&path, &text, &part);
            assert!(
                matches!(&result, Err(PartSaveError::Io(e)) if e.kind() == io::ErrorKind::NotFound),
                "{result:?}"
            );
            assert!(!path.exists(), "the save created the file");
        }

        /// Bytes after the part changed, or added (a log that grew): the
        /// part's bytes are still there, so the save writes the edit and
        /// keeps them. The returned part is the saved text, and saving with
        /// it again replaces exactly that text.
        #[test]
        fn bytes_after_the_part_are_kept_and_the_saved_part_saves_again() {
            let file = write(SIX);
            let (text, part) = lines_3_4(file.path());
            let mut now = SIX[..35].to_vec();
            now.extend_from_slice(b"LINE 6 changed\nappended\n");
            std::fs::write(file.path(), &now).unwrap();
            let edit = format!("xx{text}");
            let saved = save_partial(file.path(), &edit, &part).unwrap();
            let expected = |edit: &str| {
                let mut bytes = now[..14].to_vec();
                bytes.extend_from_slice(edit.as_bytes());
                bytes.extend_from_slice(&now[28..]);
                bytes
            };
            assert_eq!(std::fs::read(file.path()).unwrap(), expected(&edit));
            assert_eq!(
                saved,
                FilePart::new(14, edit.as_bytes(), part.kind),
                "the returned part is not the saved text"
            );
            let saved = save_partial(file.path(), "y", &saved).unwrap();
            assert_eq!(std::fs::read(file.path()).unwrap(), expected("y"));
            assert_eq!(saved, FilePart::new(14, b"y", part.kind));
        }

        /// A part longer than the block it is hashed in: a change at its
        /// last byte is still seen.
        #[test]
        fn every_block_of_a_long_part_is_checked() {
            let mut bytes = vec![b'a'; 3 * BLOCK + 10];
            bytes.push(b'\n');
            let file = write(&bytes);
            let part = FilePart::new(0, &bytes, PartKind::Lines { first: 1, last: 1 });
            let mut now = bytes.clone();
            let last = now.len() - 2;
            now[last] = b'b';
            std::fs::write(file.path(), &now).unwrap();
            assert!(refused(save_partial(file.path(), "x\n", &part)));
            assert_eq!(std::fs::read(file.path()).unwrap(), now);
            std::fs::write(file.path(), &bytes).unwrap();
            save_partial(file.path(), "x\n", &part).unwrap();
            assert_eq!(std::fs::read(file.path()).unwrap(), b"x\n");
        }

        /// The file's identity (inode) after saving a part whose length
        /// changed, with `after` bytes after it.
        #[cfg(unix)]
        fn same_file_after_save(after: usize) -> bool {
            use std::os::unix::fs::MetadataExt;
            let mut bytes = SIX.to_vec();
            bytes.extend(std::iter::repeat_n(b'z', after));
            let file = write(&bytes);
            let (text, part) = lines_3_4(file.path());
            let before = std::fs::metadata(file.path()).unwrap().ino();
            save_partial(file.path(), &format!("x{text}"), &part).unwrap();
            let mut expected = bytes[..14].to_vec();
            expected.push(b'x');
            expected.extend_from_slice(&bytes[14..]);
            assert_eq!(
                std::fs::read(file.path()).unwrap(),
                expected,
                "{after} bytes after"
            );
            std::fs::metadata(file.path()).unwrap().ino() == before
        }

        /// Up to IN_PLACE_SUFFIX after the part, the save stays in the same
        /// file (a logger still writing it keeps writing to it); past it,
        /// the file is rebuilt and replaced.
        #[cfg(unix)]
        #[test]
        fn a_short_suffix_is_moved_in_place_and_a_long_one_rebuilt() {
            let in_place = IN_PLACE_SUFFIX as usize - 14;
            assert!(same_file_after_save(0), "a tail was rebuilt");
            assert!(
                same_file_after_save(in_place),
                "IN_PLACE_SUFFIX after was rebuilt"
            );
            assert!(
                !same_file_after_save(in_place + 1),
                "a long suffix was moved in place"
            );
        }

        /// The focus check's question (T0209 review): a file that only grew
        /// after the part still holds it; one changed inside it does not.
        #[test]
        fn part_on_disk_sees_only_the_parts_own_bytes() {
            let file = write(SIX);
            let (_, part) = lines_3_4(file.path());
            let mut grown = SIX.to_vec();
            grown.extend_from_slice(b"appended\n");
            std::fs::write(file.path(), &grown).unwrap();
            assert!(part_on_disk(file.path(), &part).unwrap(), "a grown file");
            std::fs::write(file.path(), b"line 1\nline 2\nLINE 3\nline 4\n").unwrap();
            assert!(!part_on_disk(file.path(), &part).unwrap(), "a changed part");
            std::fs::write(file.path(), b"line 1\n").unwrap();
            assert!(!part_on_disk(file.path(), &part).unwrap(), "a shorter file");
        }

        /// Save As's guard (T0209 review): any spelling of a file's path, or
        /// a hard link to it, is the same file; another file or a missing
        /// one is not.
        #[test]
        fn same_file_follows_the_file_not_the_spelling() {
            let dir = tempfile::tempdir().unwrap();
            let a = dir.path().join("a.log");
            let b = dir.path().join("b.log");
            std::fs::write(&a, SIX).unwrap();
            std::fs::write(&b, SIX).unwrap();
            assert!(same_file(&a, &a).unwrap());
            assert!(same_file(&a, &dir.path().join(".").join("a.log")).unwrap());
            assert!(
                !same_file(&a, &b).unwrap(),
                "another file with the same bytes"
            );
            assert!(!same_file(&a, &dir.path().join("missing.log")).unwrap());
            assert!(!same_file(&dir.path().join("missing.log"), &a).unwrap());
            let link = dir.path().join("link.log");
            std::fs::hard_link(&a, &link).unwrap();
            assert!(same_file(&a, &link).unwrap(), "a hard link");
        }

        /// A FIFO is never a part's file, and is not opened: opening it
        /// for reading would block until a writer comes.
        #[cfg(unix)]
        #[test]
        fn same_file_does_not_open_a_fifo() {
            let dir = tempfile::tempdir().unwrap();
            let a = dir.path().join("a.log");
            let fifo = dir.path().join("pipe");
            std::fs::write(&a, SIX).unwrap();
            let made = std::process::Command::new("mkfifo").arg(&fifo).status();
            assert!(made.is_ok_and(|s| s.success()), "mkfifo");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(same_file(&a, &fifo).ok());
            });
            let answer = rx.recv_timeout(std::time::Duration::from_secs(5));
            assert_eq!(answer, Ok(Some(false)), "the FIFO was opened and blocked");
        }

        /// Review of #469 (N1), red first: a part is never read from a
        /// FIFO that took its file's place: opening it would block.
        #[cfg(unix)]
        #[test]
        fn a_part_does_not_open_a_fifo() {
            let dir = tempfile::tempdir().unwrap();
            let fifo = dir.path().join("pipe");
            let made = std::process::Command::new("mkfifo").arg(&fifo).status();
            assert!(made.is_ok_and(|s| s.success()), "mkfifo");
            let part = FilePart::new(0, b"x", PartKind::Tail { lines: 1 });
            type Read = fn(&Path, &FilePart) -> bool;
            let reads: [(&str, Read); 3] = [
                ("part_on_disk", |p, part| part_on_disk(p, part).is_err()),
                ("read_tail", |p, _| read_tail(p, 1, 10).is_err()),
                ("read_chunk", |p, _| read_chunk(p, 1, 1, 10).is_err()),
            ];
            let blocked: Vec<&str> = reads
                .into_iter()
                .filter(|(_, read)| {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (fifo, part, read) = (fifo.clone(), part.clone(), *read);
                    std::thread::spawn(move || tx.send(read(&fifo, &part)));
                    rx.recv_timeout(std::time::Duration::from_secs(2)) != Ok(true)
                })
                .map(|(name, _)| name)
                .collect();
            assert!(blocked.is_empty(), "{blocked:?} opened the FIFO");
        }

        /// Review of #469 (N4): a file that is longer than its size says
        /// (one that grows while it is read; here `/proc`, whose files say
        /// 0) is refused, never cut at the limit.
        #[cfg(target_os = "linux")]
        #[test]
        fn read_whole_refuses_a_file_longer_than_its_size() {
            let refused = read_whole(Path::new("/proc/self/status"), 10);
            assert_eq!(
                refused.map_err(|e| e.kind()),
                Err(io::ErrorKind::FileTooLarge)
            );
        }

        /// A file that cannot be opened for reading cannot be compared: the
        /// answer is neither yes nor no (T0215), and Save As refuses it.
        #[cfg(unix)]
        #[test]
        fn same_file_says_when_it_cannot_compare() {
            use std::os::unix::fs::PermissionsExt;
            let dir = tempfile::tempdir().unwrap();
            let a = dir.path().join("a.log");
            let locked = dir.path().join("locked.log");
            std::fs::write(&a, SIX).unwrap();
            std::fs::write(&locked, SIX).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o200)).unwrap();
            if std::fs::File::open(&locked).is_ok() {
                // Root reads it anyway: the doubt this test needs never arises.
                return;
            }
            let answer = same_file(&a, &locked).map_err(|e| e.kind());
            assert_eq!(answer, Err(io::ErrorKind::PermissionDenied));

            // Its folder cannot be entered: a new name is still another file.
            let folder = dir.path().join("folder");
            std::fs::create_dir(&folder).unwrap();
            let own = folder.join("a.log");
            std::fs::write(&own, SIX).unwrap();
            let mode = |m| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(m));
            mode(0).unwrap();
            let existing = same_file(&own, &a).map_err(|e| e.kind());
            let new = same_file(&own, &dir.path().join("new.log")).map_err(|e| e.kind());
            mode(0o700).unwrap();
            assert_eq!(existing, Err(io::ErrorKind::PermissionDenied));
            assert_eq!(new, Ok(false));
        }

        /// A shorter edit cuts the file at the end of what follows the
        /// part; nothing stays behind it.
        #[test]
        fn a_shorter_edit_leaves_nothing_behind() {
            let file = write(SIX);
            let (_, part) = lines_3_4(file.path());
            save_partial(file.path(), "", &part).unwrap();
            assert_eq!(
                std::fs::read(file.path()).unwrap(),
                b"line 1\nline 2\nline 5\nline 6\n"
            );
        }
    }
}
