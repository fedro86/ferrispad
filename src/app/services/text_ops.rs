use regex_lite::RegexBuilder;
use std::path::Path;

use crate::app::services::encoding::{TextEncoding, Unrepresentable};

/// Extract filename from a file path
///
/// Returns the filename component of a path, or "Unknown" if it can't be extracted.
pub fn extract_filename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

/// U+FFFD REPLACEMENT CHARACTER: how the editor shows a file's NUL bytes,
/// when the file holds no U+FFFD of its own (T0205).
pub const NUL_PLACEHOLDER: char = '\u{FFFD}';

/// U+00A4 CURRENCY SIGN: the placeholder when the file already holds a
/// U+FFFD, and always in the streaming load of large files (T0205).
pub const NUL_PLACEHOLDER_ALT: char = '\u{A4}';

/// How a text read from a file shows its NUL bytes (T0205).
///
/// FLTK's text buffer takes and returns C strings, so a NUL (0x00) would end
/// the text there: the rest of the file would be lost on screen and, after
/// a save, on disk. Each NUL is shown as a placeholder character instead,
/// one that occurs nowhere else in the text, so a save can write each one
/// back as a NUL (the user's design, 2026-12-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NulBytes {
    /// The text held no NUL byte.
    #[default]
    None,
    /// Each NUL is shown as this character, which the text held nowhere
    /// else: a save writes it back as a NUL.
    Shown(char),
    /// The text held U+FFFD and U+00A4 as well, so no placeholder is safe:
    /// each NUL is shown as this character, and the text is never saved.
    Unsafe(char),
}

impl NulBytes {
    /// The character the NUL bytes are shown as, if there were any.
    pub fn shown_as(self) -> Option<char> {
        match self {
            NulBytes::None => None,
            NulBytes::Shown(c) | NulBytes::Unsafe(c) => Some(c),
        }
    }

    /// `text` as it goes back to the file: each placeholder written as a
    /// NUL again. `None` when no placeholder is safe.
    pub fn restore(self, text: String) -> Option<String> {
        match self {
            NulBytes::None => Some(text),
            NulBytes::Shown(c) if text.contains(c) => Some(text.replace(c, "\0")),
            NulBytes::Shown(_) => Some(text),
            NulBytes::Unsafe(_) => None,
        }
    }
}

/// `text` as the editor can hold it, and how it shows its NUL bytes: as
/// U+FFFD, or as U+00A4 when the text already holds a U+FFFD. With both in
/// the text, the NULs are shown as U+FFFD and marked unsafe.
pub fn show_nul_bytes(text: String) -> (String, NulBytes) {
    if !text.contains('\0') {
        return (text, NulBytes::None);
    }
    let mark = if !text.contains(NUL_PLACEHOLDER) {
        NulBytes::Shown(NUL_PLACEHOLDER)
    } else if !text.contains(NUL_PLACEHOLDER_ALT) {
        NulBytes::Shown(NUL_PLACEHOLDER_ALT)
    } else {
        NulBytes::Unsafe(NUL_PLACEHOLDER)
    };
    let shown_as = mark.shown_as().unwrap_or(NUL_PLACEHOLDER);
    (text.replace('\0', shown_as.encode_utf8(&mut [0; 4])), mark)
}

/// U+FEFF: a UTF-8 byte order mark (`EF BB BF`) as `read_to_string` gives
/// it, at the start of the text (T0206).
pub const BOM: char = '\u{FEFF}';

/// How a file's text sits on disk, apart from the text itself (T0205,
/// T0206, T0221): its encoding, whether the file starts with a byte order
/// mark, and how its NUL bytes are shown. [`DiskFormat::decode`] is the one way a text read
/// from a file becomes the editor's text, and [`DiskFormat::encode`] the one
/// way back, so every read and every write keeps both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiskFormat {
    /// The file's encoding (T0221): UTF-8 unless a UTF-16 byte order mark
    /// or File > Reopen with Encoding says otherwise.
    pub encoding: TextEncoding,
    /// The file starts with a byte order mark, which is not in the text.
    pub bom: bool,
    /// How the file's NUL bytes are shown in the text.
    pub nul: NulBytes,
    /// The file held bytes that are not valid in its encoding (not UTF-8,
    /// T0210), each invalid sequence shown as U+FFFD: a save writes them as
    /// U+FFFD. Only a decode that replaced bytes sets it, never a real
    /// U+FFFD in the file.
    pub invalid_bytes: bool,
}

impl DiskFormat {
    /// The text read from a file, as the editor holds it, and how it sat on
    /// disk. `at_file_start`: the text starts at the file's byte 0 (a tail
    /// or a chunk may start later). Only there is a leading U+FEFF a byte
    /// order mark; anywhere else it is a character of the text.
    pub fn decode(mut raw: String, at_file_start: bool) -> (String, DiskFormat) {
        let bom = at_file_start && raw.starts_with(BOM);
        if bom {
            raw.drain(..BOM.len_utf8());
        }
        let (text, nul) = show_nul_bytes(raw);
        (
            text,
            DiskFormat {
                encoding: TextEncoding::Utf8,
                bom,
                nul,
                invalid_bytes: false,
            },
        )
    }

    /// The status bar's name for it (T0221): "UTF-8", "UTF-8 with BOM",
    /// "Windows-1252", "UTF-8 (invalid bytes)" when bytes of the file were
    /// shown as U+FFFD (T0210).
    pub fn label(self) -> &'static str {
        match (self.encoding, self.bom, self.invalid_bytes) {
            (encoding, _, true) => encoding.invalid_label(),
            (TextEncoding::Utf8, true, false) => "UTF-8 with BOM",
            (encoding, _, false) => encoding.label(),
        }
    }

    /// `text`, as [`DiskFormat::encode`] gives it, as the file's bytes in
    /// its encoding (T0221). A character the encoding cannot hold refuses
    /// it: the save says which one, and writes nothing.
    pub fn to_bytes(self, text: &str) -> Result<std::borrow::Cow<'_, [u8]>, Unrepresentable> {
        self.encoding.encode(text)
    }

    /// `text` as it goes back to the file: the byte order mark first if the
    /// file had one, each NUL placeholder written as a NUL byte. `None`
    /// when no NUL placeholder is safe: such a text is never written.
    pub fn encode(self, text: String) -> Option<String> {
        self.nul.restore(text).map(|text| self.with_bom(text))
    }

    /// `text` with the byte order mark in front if the file had one, its
    /// NUL placeholders left as they are: the session's copy of a text that
    /// [`DiskFormat::encode`] cannot write.
    pub fn with_bom(self, mut text: String) -> String {
        if self.bom {
            text.insert(0, BOM);
        }
        text
    }

    /// The inverse of [`DiskFormat::with_bom`]: the text just written to
    /// the file, without the byte order mark the encode put in front. The
    /// Markdown preview and the lint hook after a save get this, so they
    /// see line 1 as the editor holds it. NUL bytes stay as written
    /// (T0205: the lint hook gets them as they are on disk).
    pub fn without_bom(self, mut text: String) -> String {
        if self.bom && text.starts_with(BOM) {
            text.drain(..BOM.len_utf8());
        }
        text
    }
}

/// The streaming load of a large file reads it block by block (T0205,
/// T0206, T0207), and this is its one decoder. [`DiskStream::push`] takes a
/// block's bytes as read; a character cut by the block's end waits for the
/// next block, so the text is the whole file's lossy decoding, whatever the
/// block sizes. [`DiskStream::flush`] ends it. Only the start of the text
/// can be the byte order mark. NUL bytes cannot wait for the whole text to
/// choose their placeholder: bytes that are not UTF-8 become U+FFFD, in any
/// block. They are always shown as U+00A4, which a lossy decoding never
/// makes, and the text is unsafe if it held a U+00A4 of its own.
#[derive(Default)]
pub struct DiskStream {
    started: bool,
    /// A UTF-16 file, told by its byte order mark (T0221): its decoder,
    /// which keeps a code unit cut by a block for the next one.
    utf16: Option<(TextEncoding, encoding_rs::Decoder)>,
    bom: bool,
    nul: bool,
    alt: bool,
    /// A U+FFFD was shown for bytes that are not UTF-8 (T0210).
    invalid_bytes: bool,
    /// The bytes of a character the last block cut off (at most 3).
    kept: Vec<u8>,
}

impl DiskStream {
    /// The text of the next block of the file, as the editor holds it.
    /// Bytes that are not UTF-8 become U+FFFD, one per invalid sequence, as
    /// `String::from_utf8_lossy` gives for the whole file. The block's last
    /// invalid run, which may be a character the block cut off, is kept for
    /// the next block.
    pub fn push(&mut self, block: &[u8]) -> String {
        if !self.started && self.utf16.is_none() && self.kept.is_empty() {
            let utf16 = match TextEncoding::sniff(block) {
                Some(TextEncoding::Utf16Le) => Some((TextEncoding::Utf16Le, encoding_rs::UTF_16LE)),
                Some(TextEncoding::Utf16Be) => Some((TextEncoding::Utf16Be, encoding_rs::UTF_16BE)),
                _ => None,
            };
            self.utf16 = utf16.map(|(e, rs)| (e, rs.new_decoder_without_bom_handling()));
        }
        if self.utf16.is_some() {
            return self.push_utf16(block, false);
        }
        let joined;
        let bytes = if self.kept.is_empty() {
            block
        } else {
            self.kept.extend_from_slice(block);
            joined = std::mem::take(&mut self.kept);
            &joined[..]
        };
        let mut text = String::with_capacity(bytes.len());
        let mut chunks = bytes.utf8_chunks().peekable();
        while let Some(chunk) = chunks.next() {
            text.push_str(chunk.valid());
            let invalid = chunk.invalid();
            if invalid.is_empty() {
                continue;
            }
            // The block's last invalid run (at most 3 bytes) may be a
            // character its end cut off: it waits for the next block, which
            // decides. A run that is invalid on its own stays so there, and
            // is the same U+FFFD one block later.
            if chunks.peek().is_none() {
                self.kept.extend_from_slice(invalid);
            } else {
                text.push(char::REPLACEMENT_CHARACTER);
                self.invalid_bytes = true;
            }
        }
        if text.is_empty() {
            text
        } else {
            self.show(text)
        }
    }

    /// The end of the file: a character cut off by it is one U+FFFD, as
    /// `String::from_utf8_lossy` gives for the whole file.
    pub fn flush(&mut self) -> String {
        if self.utf16.is_some() {
            return self.push_utf16(&[], true);
        }
        if std::mem::take(&mut self.kept).is_empty() {
            String::new()
        } else {
            self.invalid_bytes = true;
            self.show(char::REPLACEMENT_CHARACTER.to_string())
        }
    }

    /// The text of a UTF-16 file's next block (T0221); `last` at its end,
    /// where a code unit cut off by it is one U+FFFD.
    fn push_utf16(&mut self, block: &[u8], last: bool) -> String {
        let Some((_, decoder)) = self.utf16.as_mut() else {
            return String::new();
        };
        let room = decoder
            .max_utf8_buffer_length(block.len())
            .unwrap_or(block.len().saturating_mul(3).saturating_add(4));
        let mut text = String::with_capacity(room);
        let mut read = 0;
        loop {
            let rest = block.get(read..).unwrap_or(&[]);
            let (result, n, replaced) = decoder.decode_to_string(rest, &mut text, last);
            read += n;
            self.invalid_bytes |= replaced;
            match result {
                encoding_rs::CoderResult::InputEmpty => break,
                encoding_rs::CoderResult::OutputFull => text.reserve(text.capacity().max(1024)),
            }
        }
        if text.is_empty() {
            text
        } else {
            self.show(text)
        }
    }

    /// Decoded text as the editor holds it: no byte order mark at the start
    /// of the file, its NUL bytes shown as U+00A4.
    fn show(&mut self, mut chunk: String) -> String {
        if !self.started {
            self.started = true;
            self.bom = chunk.starts_with(BOM);
            if self.bom {
                chunk.drain(..BOM.len_utf8());
            }
        }
        self.alt |= chunk.contains(NUL_PLACEHOLDER_ALT);
        if chunk.contains('\0') {
            self.nul = true;
            chunk.replace('\0', NUL_PLACEHOLDER_ALT.encode_utf8(&mut [0; 4]))
        } else {
            chunk
        }
    }

    /// How the whole text sat on disk.
    pub fn finish(&self) -> DiskFormat {
        let nul = match (self.nul, self.alt) {
            (false, _) => NulBytes::None,
            (true, false) => NulBytes::Shown(NUL_PLACEHOLDER_ALT),
            (true, true) => NulBytes::Unsafe(NUL_PLACEHOLDER_ALT),
        };
        DiskFormat {
            encoding: self.utf16.as_ref().map_or(TextEncoding::Utf8, |(e, _)| *e),
            bom: self.bom,
            nul,
            invalid_bytes: self.invalid_bytes,
        }
    }
}

/// Lowercased view of `text[start_pos..]` that remembers where every lowered
/// byte came from in the original string.
///
/// `str::to_lowercase()` is **not** length-preserving (e.g. `İ` U+0130 is 2
/// bytes and lowercases to 3; `ẞ` → `ß`), so an offset found in the lowered
/// string is not a valid index into the original. This map lets a
/// case-insensitive match be translated back to correct original byte offsets.
struct LowerMap {
    lowered: String,
    /// `orig_of[b]` = original byte offset of the character that produced
    /// lowered byte `b`.
    orig_of: Vec<usize>,
    /// `char_start[b]` = true if lowered byte `b` is the first byte of some
    /// original character's lowercasing. Used to reject matches that land on a
    /// proper sub-part of a character's (possibly multi-char) expansion.
    char_start: Vec<bool>,
    /// Original length of `text`, for mapping a match that ends at the very end.
    orig_end: usize,
}

impl LowerMap {
    fn build(text: &str, start_pos: usize) -> Self {
        let mut lowered = String::new();
        let mut orig_of = Vec::new();
        let mut char_start = Vec::new();
        for (i, ch) in text[start_pos..].char_indices() {
            let orig_off = start_pos + i;
            let mut is_first_byte = true;
            for lc in ch.to_lowercase() {
                let mut buf = [0u8; 4];
                let s = lc.encode_utf8(&mut buf);
                for _ in 0..s.len() {
                    orig_of.push(orig_off);
                    char_start.push(is_first_byte);
                    is_first_byte = false;
                }
                lowered.push_str(s);
            }
        }
        Self {
            lowered,
            orig_of,
            char_start,
            orig_end: text.len(),
        }
    }

    /// A lowered offset is "aligned" if it begins an original character (or is
    /// the very end), so a match spans whole original characters.
    fn aligned(&self, b: usize) -> bool {
        b == self.lowered.len() || self.char_start.get(b).copied().unwrap_or(false)
    }

    /// Map a lowered byte offset back to an original byte offset.
    fn orig_at(&self, b: usize) -> usize {
        self.orig_of.get(b).copied().unwrap_or(self.orig_end)
    }

    /// Advance a lowered offset to the next char boundary (so re-slicing on a
    /// rejected match never splits a codepoint).
    fn next_boundary(&self, b: usize) -> usize {
        let mut n = b + 1;
        while n < self.lowered.len() && !self.lowered.is_char_boundary(n) {
            n += 1;
        }
        n
    }
}

/// Case-insensitive forward search in the lowered text of `map`, from `from`:
/// the match's range there. Only whole-character matches are reported, so
/// [`LowerMap::orig_at`] gives valid indices into the original text.
fn find_ci(map: &LowerMap, needle_lower: &str, mut from: usize) -> Option<(usize, usize)> {
    while let Some(rel) = map.lowered.get(from..)?.find(needle_lower) {
        let pos = from + rel;
        let end = pos + needle_lower.len();
        if map.aligned(pos) && map.aligned(end) {
            return Some((pos, end));
        }
        from = map.next_boundary(pos);
    }
    None
}

/// Case-insensitive backward search returning `(start, end)` original offsets.
fn rfind_ci(map: &LowerMap, needle_lower: &str) -> Option<(usize, usize)> {
    let mut end_limit = map.lowered.len();
    while let Some(pos) = map.lowered[..end_limit].rfind(needle_lower) {
        let end = pos + needle_lower.len();
        if map.aligned(pos) && map.aligned(end) {
            return Some((map.orig_at(pos), map.orig_at(end)));
        }
        if pos == 0 {
            break;
        }
        // Search strictly before this rejected match; keep the slice on a
        // codepoint boundary.
        end_limit = end - 1;
        while end_limit > 0 && !map.lowered.is_char_boundary(end_limit) {
            end_limit -= 1;
        }
    }
    None
}

/// Find next occurrence of search string in text.
///
/// Returns `(start, end)` byte offsets of the match in `text` (valid indices,
/// even for case-insensitive matches where the matched region's byte length
/// differs from `search`), or None if not found. Searches from `start_pos`.
pub fn find_in_text(
    text: &str,
    search: &str,
    start_pos: usize,
    case_sensitive: bool,
) -> Option<(usize, usize)> {
    if search.is_empty() || start_pos >= text.len() {
        return None;
    }
    // Never slice on a non-boundary (start_pos comes from FLTK cursor state).
    let start_pos = floor_char_boundary(text, start_pos);

    if case_sensitive {
        text[start_pos..]
            .find(search)
            .map(|pos| (start_pos + pos, start_pos + pos + search.len()))
    } else {
        let map = LowerMap::build(text, start_pos);
        find_ci(&map, &search.to_lowercase(), 0)
            .map(|(start, end)| (map.orig_at(start), map.orig_at(end)))
    }
}

/// Find previous occurrence of search string in text (backward search).
///
/// Returns `(start, end)` byte offsets of the match in `text`, or None.
/// Searches backwards from `start_pos` (exclusive).
pub fn find_in_text_backward(
    text: &str,
    search: &str,
    start_pos: usize,
    case_sensitive: bool,
) -> Option<(usize, usize)> {
    if search.is_empty() || start_pos == 0 {
        return None;
    }
    // Guard the slice: start_pos may be off a codepoint boundary.
    let end = floor_char_boundary(text, start_pos.min(text.len()));
    let haystack = &text[..end];

    if case_sensitive {
        haystack.rfind(search).map(|pos| (pos, pos + search.len()))
    } else {
        let map = LowerMap::build(haystack, 0);
        rfind_ci(&map, &search.to_lowercase())
    }
}

/// Convert a 1-based line number to a byte position in the text
///
/// Returns None if the line number is 0 or beyond the end of the text.
pub fn line_number_to_byte_position(text: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return None;
    }
    if line == 1 {
        return Some(0);
    }

    let mut current_line = 1;
    for (i, ch) in text.char_indices() {
        if ch == '\n' {
            current_line += 1;
            if current_line == line {
                return Some(i + 1);
            }
        }
    }
    None
}

/// Why nothing was replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplaceError {
    InvalidRegex(String),
    /// The new text would be longer than the editor holds.
    TooLong,
}

/// A text while its matches are replaced, from the first to the last.
struct Replacing<'a> {
    text: &'a str,
    /// The most bytes the new text can have.
    max_len: usize,
    /// The new text up to the last match, and where that one ended in `text`.
    out: String,
    done: usize,
    count: usize,
    cursor: usize,
    new_cursor: usize,
}

impl<'a> Replacing<'a> {
    fn new(text: &'a str, cursor: usize, max_len: usize) -> Self {
        Self {
            text,
            max_len,
            out: String::with_capacity(text.len()),
            done: 0,
            count: 0,
            cursor,
            new_cursor: cursor,
        }
    }

    fn check_len(&self) -> Result<(), ReplaceError> {
        if self.out.len() > self.max_len {
            return Err(ReplaceError::TooLong);
        }
        Ok(())
    }

    /// Replaces the match `start..end`: `push` appends what each of `pieces`
    /// gives. Stops at the piece that makes the new text too long.
    fn replace(
        &mut self,
        (start, end): (usize, usize),
        pieces: &[&str],
        push: impl Fn(&str, &mut String),
    ) -> Result<(), ReplaceError> {
        self.out.push_str(&self.text[self.done..start]);
        let new_start = self.out.len();
        for piece in pieces {
            push(piece, &mut self.out);
            self.check_len()?;
        }
        self.done = end;
        self.count += 1;
        if end <= self.cursor {
            self.new_cursor = self.out.len() + self.cursor - end;
        } else if start < self.cursor {
            // In the match: as far into what replaces it.
            self.new_cursor = floor_char_boundary(&self.out, new_start + self.cursor - start);
        }
        Ok(())
    }

    fn finish(mut self, cursor: &mut usize) -> Result<(String, usize), ReplaceError> {
        self.out.push_str(&self.text[self.done..]);
        if self.count > 0 {
            self.check_len()?;
        }
        *cursor = self.new_cursor;
        Ok((self.out, self.count))
    }
}

/// `replacement` in pieces with at most one reference to a group in each
/// (`$1`, `${name}`), which expand to the same text as the whole.
fn group_pieces(replacement: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut rest = replacement;
    while !rest.is_empty() {
        let start = if rest.starts_with("$$") {
            2
        } else if rest.starts_with("${") {
            rest.find('}').map_or(1, |end| end + 1)
        } else {
            usize::from(rest.starts_with('$'))
        };
        let end = rest[start..].find('$').map_or(rest.len(), |i| start + i);
        let (piece, after) = rest.split_at(end);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

/// Replace all occurrences of search string with replacement
///
/// `cursor`, a position in `text`, moves to the same place in the new one.
/// A new text of more than `max_len` bytes is refused while it is made.
/// Returns (new_text, count_of_replacements)
pub fn replace_all_in_text(
    text: &str,
    search: &str,
    replace: &str,
    case_sensitive: bool,
    cursor: &mut usize,
    max_len: usize,
) -> Result<(String, usize), ReplaceError> {
    let mut new = Replacing::new(text, *cursor, max_len);
    let push = |by: &str, out: &mut String| out.push_str(by);
    if search.is_empty() {
        return new.finish(cursor);
    }
    if case_sensitive {
        for (start, found) in text.match_indices(search) {
            new.replace((start, start + found.len()), &[replace], push)?;
        }
        return new.finish(cursor);
    }
    // Line by line: a `LowerMap` takes ten times the memory of its text.
    let needle = search.to_lowercase();
    let by_line = !needle.contains('\n');
    let mut line_start = 0;
    for line in text.split_inclusive(|c| by_line && c == '\n') {
        let map = LowerMap::build(line, 0);
        let mut from = 0;
        while let Some((start, end)) = find_ci(&map, &needle, from) {
            let (start, end_in_line) = (map.orig_at(start), map.orig_at(end));
            let found = (line_start + start, line_start + end_in_line);
            new.replace(found, &[replace], push)?;
            from = end;
        }
        line_start += line.len();
    }
    new.finish(cursor)
}

/// Snap a byte index to the nearest preceding UTF-8 codepoint boundary.
/// Defensive helper: positions handed in from FLTK should already land on a
/// boundary, but a single-byte miss would panic on `&text[idx..]` slicing.
pub(crate) fn floor_char_boundary(text: &str, mut idx: usize) -> usize {
    if idx >= text.len() {
        return text.len();
    }
    while !text.is_char_boundary(idx) {
        idx = idx.saturating_sub(1);
    }
    idx
}

/// `s` with only `keep` of its characters, the first half and the last half,
/// joined by "…" (so `keep + 1` characters). `s` itself when it has `keep`
/// characters or fewer. Counts characters, never bytes, so it cannot split a
/// multi-byte character. The tail gets the odd character, so a file name
/// keeps its extension.
pub fn elide_keeping(s: &str, keep: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if keep >= chars.len() {
        return s.to_string();
    }
    let head = keep / 2;
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// `s` shortened in the middle to at most `max_chars` characters, "…"
/// included; unchanged when it already fits (T0164).
pub fn shorten_middle(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    elide_keeping(s, max_chars.saturating_sub(1))
}

/// `s` itself when `fits` accepts it, otherwise `s` shortened in the middle
/// with "…" (as [`elide_keeping`]) to the most characters `fits` accepts.
/// "…" alone when nothing fits. `fits` is usually a pixel width check: a
/// character count cannot bound the width, since capitals and CJK
/// characters are much wider than lowercase Latin letters (T0164).
pub fn shorten_middle_to_fit(s: &str, fits: impl Fn(&str) -> bool) -> String {
    let len = s.chars().count();
    (0..=len)
        .rev()
        .map(|keep| elide_keeping(s, keep))
        .find(|candidate| fits(candidate))
        .unwrap_or_else(|| "…".to_string())
}

/// Find the first regex match starting at or after `start_pos`, returns
/// (match_start, match_end) byte positions.
///
/// The regex runs over the whole text from `start_pos`, so `^`, `$` and `\b`
/// see the characters around the cursor instead of treating it as the start
/// of the text.
pub fn find_in_text_regex(
    text: &str,
    pattern: &str,
    start_pos: usize,
    case_sensitive: bool,
) -> Result<Option<(usize, usize)>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    let start = floor_char_boundary(text, start_pos);
    Ok(re.find_at(text, start).map(|m| (m.start(), m.end())))
}

/// Find the last regex match ending at or before `end_pos` (backward search),
/// returns (match_start, match_end).
///
/// Matches come from a scan of the whole text, so `$` and `\b` do not match
/// at `end_pos` just because the search stops there.
pub fn find_in_text_regex_backward(
    text: &str,
    pattern: &str,
    end_pos: usize,
    case_sensitive: bool,
) -> Result<Option<(usize, usize)>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    let end = floor_char_boundary(text, end_pos);
    // Successive matches never overlap, so their ends only grow: stop at the
    // first one that ends past `end`.
    Ok(re
        .find_iter(text)
        .take_while(|m| m.end() <= end)
        .last()
        .map(|m| (m.start(), m.end())))
}

/// Replace all regex matches; replacement may reference capture groups as $1, $2, etc.
/// `cursor` and `max_len` as in [`replace_all_in_text`].
pub fn replace_all_in_text_regex(
    text: &str,
    pattern: &str,
    replacement: &str,
    case_sensitive: bool,
    cursor: &mut usize,
    max_len: usize,
) -> Result<(String, usize), ReplaceError> {
    let mut new = Replacing::new(text, *cursor, max_len);
    if pattern.is_empty() {
        return new.finish(cursor);
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| ReplaceError::InvalidRegex(e.to_string()))?;
    if replacement.contains('$') {
        let pieces = group_pieces(replacement);
        for found in re.captures_iter(text) {
            let Some(whole) = found.get(0) else { continue };
            new.replace((whole.start(), whole.end()), &pieces, |piece, out| {
                found.expand(piece, out)
            })?;
        }
    } else {
        for found in re.find_iter(text) {
            new.replace((found.start(), found.end()), &[replacement], |by, out| {
                out.push_str(by)
            })?;
        }
    }
    new.finish(cursor)
}

/// Replace the regex match starting exactly at `start_pos`, expanding capture
/// groups (`$1`, `${name}`) from the live document — anchors like `^`/`$`
/// resolve against the surrounding text, not the stripped selection.
///
/// Returns `Ok(Some((replacement_text, match_byte_len)))` when there is a
/// match starting at `start_pos`, `Ok(None)` otherwise. The caller should
/// verify (or ignore) that `match_byte_len` matches the current selection.
pub fn replace_at_position_regex(
    text: &str,
    pattern: &str,
    replacement: &str,
    start_pos: usize,
    case_sensitive: bool,
) -> Result<Option<(String, usize)>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    let start = floor_char_boundary(text, start_pos);
    let Some(caps) = re.captures_at(text, start) else {
        return Ok(None);
    };
    let m = match caps.get(0) {
        Some(m) if m.start() == start => m,
        _ => return Ok(None),
    };
    let mut expanded = String::new();
    caps.expand(replacement, &mut expanded);
    Ok(Some((expanded, m.end() - m.start())))
}

/// Replace the first regex match in text; replacement may reference capture groups as $1, $2, etc.
pub fn replace_first_regex(
    text: &str,
    pattern: &str,
    replacement: &str,
    case_sensitive: bool,
) -> Result<Option<String>, String> {
    if pattern.is_empty() {
        return Ok(None);
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    if re.is_match(text) {
        Ok(Some(re.replace(text, replacement).into_owned()))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0205: the pure NUL mapping, on the cases a file can hold.
    #[test]
    fn nul_bytes_are_shown_as_a_placeholder() {
        let shown = |text: &str| show_nul_bytes(text.to_string());
        let fffd = NulBytes::Shown('\u{FFFD}');
        assert_eq!(
            shown("plain text\n"),
            ("plain text\n".into(), NulBytes::None)
        );
        assert_eq!(shown(""), (String::new(), NulBytes::None));
        assert_eq!(
            shown("Port: 64839\0 [after NUL]\r\nnext\r\n"),
            ("Port: 64839\u{FFFD} [after NUL]\r\nnext\r\n".into(), fffd)
        );
        assert_eq!(
            shown("a\0b\0\0c"),
            ("a\u{FFFD}b\u{FFFD}\u{FFFD}c".into(), fffd)
        );
        assert_eq!(shown("\0start"), ("\u{FFFD}start".into(), fffd));
        assert_eq!(shown("end\0"), ("end\u{FFFD}".into(), fffd));
        assert_eq!(shown("\0"), ("\u{FFFD}".into(), fffd));
        // A real U+00A4 alone does not stop U+FFFD.
        assert_eq!(shown("\u{A4}\0"), ("\u{A4}\u{FFFD}".into(), fffd));
    }

    /// T0205: the placeholder occurs nowhere else in the text: U+00A4 when
    /// the file holds a U+FFFD, unsafe when it holds both.
    #[test]
    fn nul_bytes_the_placeholder_never_collides() {
        let shown = |text: &str| show_nul_bytes(text.to_string());
        assert_eq!(
            shown("a\u{FFFD}b"),
            ("a\u{FFFD}b".into(), NulBytes::None),
            "a real U+FFFD without a NUL is left alone"
        );
        assert_eq!(
            shown("a\u{FFFD}b\0"),
            ("a\u{FFFD}b\u{A4}".into(), NulBytes::Shown('\u{A4}'))
        );
        assert_eq!(
            shown("a\u{FFFD}b\u{A4}\0"),
            (
                "a\u{FFFD}b\u{A4}\u{FFFD}".into(),
                NulBytes::Unsafe('\u{FFFD}')
            )
        );
    }

    /// T0205: what a save writes is the file as it was, with the edits.
    #[test]
    fn nul_bytes_round_trip() {
        for original in [
            "plain\n",
            "Port: 64839\0 [after NUL]\r\nnext\r\n",
            "\0\0",
            "a\u{FFFD}b\0c\0",
            "\u{A4}\0",
        ] {
            let (shown, mark) = show_nul_bytes(original.to_string());
            assert_eq!(
                mark.restore(shown).as_deref(),
                Some(original),
                "{original:?}"
            );
        }
        let (shown, mark) = show_nul_bytes("a\u{FFFD}b\u{A4}\0".to_string());
        assert_eq!(mark.restore(shown), None, "both: no safe placeholder");
        // A placeholder put into the text after the load, by any means
        // (typing, a paste, Find & Replace, an MCP or plugin edit), is
        // written as a NUL too: the known limit of the design.
        assert_eq!(
            NulBytes::Shown('\u{FFFD}')
                .restore("x\u{FFFD}".into())
                .as_deref(),
            Some("x\0")
        );
    }

    /// T0205: the streaming load shows NUL bytes as U+00A4 in every chunk,
    /// keeps a lossy U+FFFD as it is, and is unsafe with a real U+00A4.
    #[test]
    fn nul_bytes_in_a_stream() {
        let mut stream = DiskStream::default();
        assert_eq!(stream.show("a\u{FFFD}b".into()), "a\u{FFFD}b");
        assert_eq!(stream.finish().nul, NulBytes::None);
        assert_eq!(stream.show("c\0d".into()), "c\u{A4}d");
        assert_eq!(stream.show("\0".into()), "\u{A4}");
        assert_eq!(stream.finish().nul, NulBytes::Shown('\u{A4}'));
        let shown = "a\u{FFFD}bc\u{A4}d\u{A4}".to_string();
        assert_eq!(
            stream.finish().encode(shown).as_deref(),
            Some("a\u{FFFD}bc\0d\0")
        );
        assert_eq!(stream.show("e\u{A4}".into()), "e\u{A4}");
        assert_eq!(stream.finish().nul, NulBytes::Unsafe('\u{A4}'));
        // A real U+00A4 in an earlier chunk counts too.
        let mut stream = DiskStream::default();
        stream.show("\u{A4}".into());
        stream.show("\0".into());
        assert_eq!(stream.finish().nul, NulBytes::Unsafe('\u{A4}'));
    }

    /// T0206: only the first chunk of a stream can hold the byte order
    /// mark; a U+FEFF at the start of a later chunk is text.
    #[test]
    fn bom_in_a_stream() {
        let mut stream = DiskStream::default();
        assert_eq!(stream.show("\u{FEFF}a".into()), "a");
        assert_eq!(stream.show("\u{FEFF}b".into()), "\u{FEFF}b");
        assert!(stream.finish().bom);
        assert_eq!(
            stream.finish().encode("a\u{FEFF}bx".into()).as_deref(),
            Some("\u{FEFF}a\u{FEFF}bx")
        );
        let mut stream = DiskStream::default();
        assert_eq!(stream.show("a".into()), "a");
        assert_eq!(stream.show("\u{FEFF}b".into()), "\u{FEFF}b");
        assert!(!stream.finish().bom);
        assert!(!DiskStream::default().finish().bom, "an empty file");
    }

    /// The streamed text and format of `blocks`, read one after another.
    fn stream_blocks<'a>(blocks: impl IntoIterator<Item = &'a [u8]>) -> (String, DiskFormat) {
        let mut stream = DiskStream::default();
        let mut text = String::new();
        for block in blocks {
            text.push_str(&stream.push(block));
        }
        text.push_str(&stream.flush());
        (text, stream.finish())
    }

    /// T0207: the stream's text is the whole file decoded at once, without
    /// its byte order mark, NUL bytes shown as U+00A4, wherever the blocks
    /// end: split at every byte, and byte by byte.
    #[test]
    fn split_char_stream_matches_the_whole_file() {
        let mut sample = b"\xEF\xBB\xBFa\0b".to_vec();
        sample.extend_from_slice("è€😀 \u{FFFD}".as_bytes());
        // An incomplete lead, then ASCII: one U+FFFD, then the ASCII.
        sample.extend_from_slice(b"\xE2\x82a");
        sample.extend_from_slice(b"\x80b\xF0\x9Fc\xFF\n");
        // A file cut off inside a character.
        sample.extend_from_slice(b"end\xF0\x9F\x98");
        let samples: [(&str, &[u8]); 6] = [
            ("the sample", &sample),
            ("an empty file", b""),
            ("only a BOM", b"\xEF\xBB\xBF"),
            ("a BOM cut off by the file's end", b"\xEF\xBB"),
            ("a BOM, then a character", "\u{FEFF}è".as_bytes()),
            ("no BOM, a U+FEFF later", "a\u{FEFF}".as_bytes()),
        ];
        for (what, bytes) in samples {
            let whole = String::from_utf8_lossy(bytes);
            let bom = whole.starts_with(BOM);
            let want = whole
                .strip_prefix(BOM)
                .unwrap_or(&whole)
                .replace('\0', "\u{A4}");
            let mut runs: Vec<(String, Vec<&[u8]>)> = (0..=bytes.len())
                .map(|at| (format!("split at {at}"), vec![&bytes[..at], &bytes[at..]]))
                .collect();
            runs.push(("byte by byte".into(), bytes.chunks(1).collect()));
            for (how, blocks) in runs {
                let (text, format) = stream_blocks(blocks);
                assert_eq!(text, want, "{what}, {how}: the text");
                assert_eq!(format.bom, bom, "{what}, {how}: the BOM");
                let nul = if bytes.contains(&0) {
                    NulBytes::Shown('\u{A4}')
                } else {
                    NulBytes::None
                };
                assert_eq!(format.nul, nul, "{what}, {how}: the NUL bytes");
            }
        }
    }

    /// T0221: a stream that starts with a UTF-16 byte order mark is decoded
    /// as UTF-16, whatever the block sizes cut (a code unit, a surrogate
    /// pair), as the whole file decodes; an odd byte at the end is one
    /// U+FFFD, and marked.
    #[test]
    fn a_utf16_stream_matches_the_whole_file() {
        let text = "\u{FEFF}café 😀\r\n日本\0end";
        for (little, encoding) in [
            (true, TextEncoding::Utf16Le),
            (false, TextEncoding::Utf16Be),
        ] {
            let bytes: Vec<u8> = text
                .encode_utf16()
                .flat_map(|u| {
                    if little {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    }
                })
                .collect();
            for size in 1..=7 {
                let mut stream = DiskStream::default();
                let mut shown = String::new();
                for block in bytes.chunks(size) {
                    shown.push_str(&stream.push(block));
                }
                shown.push_str(&stream.flush());
                let format = stream.finish();
                if size >= 2 {
                    assert_eq!(shown, "café 😀\r\n日本\u{A4}end", "{encoding:?} {size}");
                    assert_eq!(format.encoding, encoding, "{size}");
                    assert!(format.bom && !format.invalid_bytes, "{size}");
                    assert_eq!(format.nul, NulBytes::Shown(NUL_PLACEHOLDER_ALT));
                }
            }
            let mut odd = bytes.clone();
            odd.push(b'z');
            let mut stream = DiskStream::default();
            let mut shown = stream.push(&odd);
            shown.push_str(&stream.flush());
            assert!(shown.ends_with("end\u{FFFD}"), "{shown:?}");
            assert!(stream.finish().invalid_bytes);
        }
    }

    /// T0210, red first: the stream says when it replaced bytes that are
    /// not UTF-8, wherever the blocks end (a sequence cut by a block is one
    /// replacement, and it counts); a real U+FFFD in the file is not one.
    #[test]
    fn a_stream_says_when_it_replaced_bytes() {
        let samples: [(&str, &[u8], bool); 8] = [
            ("a Latin-1 byte", b"caf\xE9\nplain\n", true),
            ("an invalid byte at the end", b"ab\xFF", true),
            (
                "a character cut off by the file's end",
                b"end\xF0\x9F\x98",
                true,
            ),
            ("an incomplete lead, then ASCII", b"x\xE2\x82a", true),
            ("a BOM, then a Latin-1 byte", b"\xEF\xBB\xBFcaf\xE9", true),
            ("a real U+FFFD", "a real \u{FFFD}\n".as_bytes(), false),
            (
                "a BOM, a NUL and a U+00A4",
                b"\xEF\xBB\xBFa\0\xC2\xA4",
                false,
            ),
            ("an empty file", b"", false),
        ];
        for (what, bytes, replaced) in samples {
            let mut runs: Vec<(String, Vec<&[u8]>)> = (0..=bytes.len())
                .map(|at| (format!("split at {at}"), vec![&bytes[..at], &bytes[at..]]))
                .collect();
            runs.push(("byte by byte".into(), bytes.chunks(1).collect()));
            let whole = String::from_utf8_lossy(bytes);
            for (how, blocks) in runs {
                let (text, format) = stream_blocks(blocks);
                assert_eq!(
                    text.matches('\u{FFFD}').count(),
                    whole.matches('\u{FFFD}').count(),
                    "{what}, {how}: the replacements"
                );
                assert_eq!(format.invalid_bytes, replaced, "{what}, {how}: the mark");
            }
        }
        let (_, format) = DiskFormat::decode("a real \u{FFFD}".into(), true);
        assert!(!format.invalid_bytes, "a text read whole is all UTF-8");
    }

    /// T0207: a character cut off by a block is not shown before the block
    /// that completes it, and bytes kept for one never turn into a wrong
    /// character: an incomplete lead followed by ASCII is U+FFFD and the
    /// ASCII.
    #[test]
    fn split_char_waits_for_its_next_block() {
        let mut stream = DiskStream::default();
        assert_eq!(stream.push(b"a\xE2\x82"), "a");
        assert_eq!(stream.push(b"\xAC b"), "\u{20AC} b");
        assert_eq!(stream.push(b"\xE2\x82"), "");
        assert_eq!(stream.push(b"a"), "\u{FFFD}a");
        assert_eq!(stream.push(b"\xF0"), "");
        assert_eq!(stream.flush(), "\u{FFFD}");
        assert_eq!(stream.flush(), "", "flushed once");
    }

    /// T0206: decode takes the byte order mark off the start of a file, and
    /// only there; encode puts it back first; the NUL bytes go both ways
    /// with it. Every text comes back as it was read.
    #[test]
    fn bom_decode_and_encode_round_trip() {
        let cases: [(&str, bool, &str, bool); 8] = [
            ("\u{FEFF}Port: 64839\r\n", true, "Port: 64839\r\n", true),
            ("\u{FEFF}", true, "", true),
            ("", true, "", false),
            ("\u{FEFF}\u{FEFF}text", true, "\u{FEFF}text", true),
            ("a\u{FEFF}b", true, "a\u{FEFF}b", false),
            ("x\u{FEFF}Port", true, "x\u{FEFF}Port", false),
            // A tail or a chunk that starts later in the file.
            ("\u{FEFF}line", false, "\u{FEFF}line", false),
            ("\u{FEFF}a\0b", true, "a\u{FFFD}b", true),
        ];
        for (raw, at_start, shown, bom) in cases {
            let (text, format) = DiskFormat::decode(raw.to_string(), at_start);
            assert_eq!(text, shown, "{raw:?}: the text");
            assert_eq!(format.bom, bom, "{raw:?}: the BOM");
            let written = format.encode(text.clone()).expect("a safe text");
            assert_eq!(written, raw, "{raw:?}: back");
            // What the preview and the lint hook get after a save: the
            // written text without the BOM, NUL bytes as written.
            assert_eq!(
                format.without_bom(written),
                text.replace('\u{FFFD}', "\0"),
                "{raw:?}: after a save"
            );
        }
        // A text that starts with a U+FEFF of its own (a late tail) keeps it.
        let (text, format) = DiskFormat::decode("\u{FEFF}line".into(), false);
        assert_eq!(format.without_bom(text), "\u{FEFF}line");
        // The session copy of a text that cannot be written keeps its BOM.
        let (text, format) = DiskFormat::decode("\u{FEFF}a\0\u{FFFD}\u{A4}".into(), true);
        assert_eq!(format.encode(text.clone()), None);
        assert_eq!(format.with_bom(text), "\u{FEFF}a\u{FFFD}\u{FFFD}\u{A4}");
    }

    #[test]
    fn shorten_middle_keeps_a_short_string() {
        assert_eq!(shorten_middle("notes.txt", 9), "notes.txt");
        assert_eq!(shorten_middle("notes.txt", 40), "notes.txt");
        assert_eq!(shorten_middle("", 0), "");
    }

    #[test]
    fn shorten_middle_cuts_to_the_limit_and_keeps_the_extension() {
        let name = format!("{}.log", "x".repeat(300));
        let short = shorten_middle(&name, 40);
        assert_eq!(short.chars().count(), 40);
        assert!(short.starts_with("xxxxxxxxx"), "{short}");
        assert!(short.ends_with(".log"), "{short}");
        assert_eq!(short.matches('…').count(), 1, "{short}");
        assert_eq!(shorten_middle("abcdef", 5), "ab…ef");
        assert_eq!(shorten_middle("abcdef", 1), "…");
        assert_eq!(shorten_middle("abcdef", 0), "…");
    }

    #[test]
    fn shorten_middle_counts_characters_not_bytes() {
        let name = "é".repeat(300);
        let short = shorten_middle(&name, 40);
        assert_eq!(short.chars().count(), 40);
        assert_eq!(short, format!("{}…{}", "é".repeat(19), "é".repeat(20)));
        // A name under the limit in characters but over it in bytes is kept.
        assert_eq!(shorten_middle(&"é".repeat(30), 40), "é".repeat(30));
    }

    #[test]
    fn elide_keeping_elides_from_one_character_less() {
        assert_eq!(elide_keeping("abcdef", 6), "abcdef");
        assert_eq!(elide_keeping("abcdef", 5), "ab…def");
        assert_eq!(elide_keeping("abcdef", 0), "…");
    }

    #[test]
    fn shorten_middle_to_fit_keeps_what_fits() {
        // A fake width: "W" is 3 units, any other character 1.
        let width = |t: &str| {
            t.chars()
                .map(|c| if c == 'W' { 3 } else { 1 })
                .sum::<usize>()
        };
        assert_eq!(
            shorten_middle_to_fit("abc.log", |t| width(t) <= 7),
            "abc.log"
        );
        assert_eq!(
            shorten_middle_to_fit("abcdef.log", |t| width(t) <= 7),
            "abc…log"
        );
        // Wide characters are shortened further than narrow ones.
        let wide = shorten_middle_to_fit("WWWWWWWWWW.log", |t| width(t) <= 12);
        assert_eq!(wide, "WW…log");
        assert!(width(&wide) <= 12);
        // The longest that fits, not just one that fits.
        let narrow = shorten_middle_to_fit(&"a".repeat(50), |t| width(t) <= 12);
        assert_eq!(narrow.chars().count(), 12);
        // Nothing fits: "…" alone; multi-byte input is cut by characters.
        assert_eq!(shorten_middle_to_fit("abc", |_| false), "…");
        assert_eq!(
            shorten_middle_to_fit(&"é".repeat(300), |t| t.chars().count() <= 9),
            format!("{}…{}", "é".repeat(4), "é".repeat(4))
        );
    }

    #[test]
    fn test_extract_filename_from_path() {
        assert_eq!(extract_filename("/home/user/test.txt"), "test.txt");
        assert_eq!(extract_filename("/home/user/document.md"), "document.md");
        assert_eq!(extract_filename("test.txt"), "test.txt");
        assert_eq!(
            extract_filename("/path/with/many/levels/file.rs"),
            "file.rs"
        );
    }

    #[test]
    fn test_extract_filename_edge_cases() {
        assert_eq!(extract_filename("/home/user/"), "user");
        assert_eq!(extract_filename(""), "Unknown");
        assert_eq!(extract_filename("."), "Unknown");
        assert_eq!(extract_filename("/"), "Unknown");
    }

    #[test]
    fn test_find_next_simple() {
        let text = "Hello world, hello Rust, hello FerrisPad";
        let search = "hello";
        let result = find_in_text(text, search, 0, false);
        assert_eq!(result, Some((0, 5)));
    }

    #[test]
    fn test_find_case_sensitive() {
        let text = "Hello world, hello Rust, hello FerrisPad";
        let search = "Hello";
        let result = find_in_text(text, search, 0, true);
        assert_eq!(result, Some((0, 5)));
    }

    #[test]
    fn test_find_no_match() {
        let text = "Hello world";
        let search = "rust";
        let result = find_in_text(text, search, 0, false);
        assert_eq!(result, None);
    }

    #[test]
    fn test_find_from_position() {
        let text = "cat dog cat mouse cat";
        let search = "cat";
        let result = find_in_text(text, search, 10, false);
        assert_eq!(result, Some((18, 21)));
    }

    #[test]
    fn test_replace_all_simple() {
        let text = "cat cat cat";
        let result = replace_all_in_text(text, "cat", "dog", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result.0, "dog dog dog");
        assert_eq!(result.1, 3);
    }

    #[test]
    fn test_replace_all_case_sensitive() {
        let text = "Cat cat CAT";
        let result = replace_all_in_text(text, "cat", "dog", true, &mut 0, usize::MAX).unwrap();
        assert_eq!(result.0, "Cat dog CAT");
        assert_eq!(result.1, 1);
    }

    #[test]
    fn test_replace_all_case_insensitive() {
        let text = "Cat cat CAT";
        let result = replace_all_in_text(text, "cat", "dog", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result.0, "dog dog dog");
        assert_eq!(result.1, 3);
    }

    #[test]
    fn test_replace_all_no_matches() {
        let text = "hello world";
        let result =
            replace_all_in_text(text, "rust", "ferris", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result.0, "hello world");
        assert_eq!(result.1, 0);
    }

    // Regression (T0013, audit S6): `İ` (U+0130) lowercases to 2 chars / 3 bytes,
    // so an offset taken from the lowercased haystack is not a valid index into
    // the original. Case-insensitive find must return offsets valid for `text`.
    #[test]
    fn test_find_ci_maps_offsets_back_to_original() {
        let text = "aİb"; // bytes: a=0, İ=1..3, b=3..4
        let found = find_in_text(text, "b", 0, false);
        assert_eq!(found, Some((3, 4)));
        let (s, e) = found.unwrap();
        assert_eq!(&text[s..e], "b"); // valid slice, no panic
    }

    // Replacing next to such a character must not panic (old code sliced out of
    // bounds) or corrupt: the offset from the lowercased haystack was wrong.
    #[test]
    fn test_replace_ci_near_multibyte_lowercasing() {
        let (result, count) =
            replace_all_in_text("aİb", "b", "X", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "aİX");
        assert_eq!(count, 1);
    }

    // A whole-character case-insensitive match maps to the full original span.
    #[test]
    fn test_replace_ci_replaces_full_original_char() {
        let needle = "İ".to_lowercase(); // "i̇" (i + combining dot)
        let (result, count) =
            replace_all_in_text("aİb", &needle, "I", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "aIb");
        assert_eq!(count, 1);
    }

    // Replace-all over a string mixing multi-byte-lowercasing characters.
    #[test]
    fn test_replace_all_ci_mixed_multibyte() {
        // x at original 0, 3, 6; İ at 1..3; ı (U+0131) at 4..6.
        let (result, count) =
            replace_all_in_text("xİxıx", "x", "-", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "-İ-ı-");
        assert_eq!(count, 3);
    }

    // Backward search must also return valid original offsets and never slice
    // off a codepoint boundary.
    #[test]
    fn test_find_backward_ci_multibyte() {
        let text = "aİb";
        let found = find_in_text_backward(text, "b", text.len(), false);
        assert_eq!(found, Some((3, 4)));
    }

    #[test]
    fn test_replace_all_empty_replacement() {
        let text = "hello world hello";
        let result = replace_all_in_text(text, "hello", "", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result.0, " world ");
        assert_eq!(result.1, 2);
    }

    // Find backward tests

    #[test]
    fn test_find_backward_simple() {
        let text = "cat dog cat mouse cat";
        let result = find_in_text_backward(text, "cat", text.len(), false);
        assert_eq!(result, Some((18, 21)));
    }

    #[test]
    fn test_find_backward_from_middle() {
        let text = "cat dog cat mouse cat";
        // Search backward from position 18 (last "cat"), should find middle "cat"
        let result = find_in_text_backward(text, "cat", 18, false);
        assert_eq!(result, Some((8, 11)));
    }

    #[test]
    fn test_find_backward_no_match() {
        let text = "hello world";
        let result = find_in_text_backward(text, "rust", text.len(), false);
        assert_eq!(result, None);
    }

    #[test]
    fn test_find_backward_case_insensitive() {
        let text = "Hello world HELLO";
        let result = find_in_text_backward(text, "hello", text.len(), false);
        assert_eq!(result, Some((12, 17)));
    }

    #[test]
    fn test_find_backward_start_zero() {
        let text = "cat dog cat";
        let result = find_in_text_backward(text, "cat", 0, false);
        assert_eq!(result, None);
    }

    // Line number tests

    #[test]
    fn test_line_to_pos_first_line() {
        let text = "first line\nsecond line\nthird line";
        assert_eq!(line_number_to_byte_position(text, 1), Some(0));
    }

    #[test]
    fn test_line_to_pos_middle() {
        let text = "first\nsecond\nthird";
        assert_eq!(line_number_to_byte_position(text, 2), Some(6));
        assert_eq!(line_number_to_byte_position(text, 3), Some(13));
    }

    #[test]
    fn test_line_to_pos_out_of_range() {
        let text = "first\nsecond\nthird";
        assert_eq!(line_number_to_byte_position(text, 4), None);
        assert_eq!(line_number_to_byte_position(text, 100), None);
    }

    #[test]
    fn test_line_to_pos_zero() {
        let text = "hello";
        assert_eq!(line_number_to_byte_position(text, 0), None);
    }

    // Additional edge case tests

    #[test]
    fn test_find_empty_search() {
        let text = "hello world";
        assert_eq!(find_in_text(text, "", 0, false), None);
        assert_eq!(find_in_text_backward(text, "", text.len(), false), None);
    }

    #[test]
    fn test_find_start_beyond_text() {
        let text = "hello";
        assert_eq!(find_in_text(text, "hello", 100, false), None);
    }

    #[test]
    fn test_replace_empty_search() {
        let text = "hello world";
        let (result, count) =
            replace_all_in_text(text, "", "X", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "hello world");
        assert_eq!(count, 0);
    }

    #[test]
    fn test_replace_with_longer_string() {
        let text = "a b c";
        let (result, count) =
            replace_all_in_text(text, " ", "---", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "a---b---c");
        assert_eq!(count, 2);
    }

    #[test]
    fn test_line_to_pos_empty_text() {
        let text = "";
        assert_eq!(line_number_to_byte_position(text, 1), Some(0));
        assert_eq!(line_number_to_byte_position(text, 2), None);
    }

    #[test]
    fn test_line_to_pos_single_newline() {
        let text = "\n";
        assert_eq!(line_number_to_byte_position(text, 1), Some(0));
        assert_eq!(line_number_to_byte_position(text, 2), Some(1));
        assert_eq!(line_number_to_byte_position(text, 3), None);
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn test_extract_filename_windows_path() {
        // Windows Path parses Windows paths correctly
        assert_eq!(extract_filename("C:\\Users\\test\\file.txt"), "file.txt");
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn test_extract_filename_unix_absolute() {
        // Unix systems parse forward-slash paths
        assert_eq!(extract_filename("/usr/local/bin/program"), "program");
    }

    #[test]
    fn test_find_unicode() {
        let text = "Hello 世界 world";
        // 世界 = two 3-byte chars starting at byte 6.
        assert_eq!(find_in_text(text, "世界", 0, false), Some((6, 12)));
    }

    #[test]
    fn test_replace_unicode() {
        let text = "Hello 世界";
        let (result, count) =
            replace_all_in_text(text, "世界", "World", false, &mut 0, usize::MAX).unwrap();
        assert_eq!(result, "Hello World");
        assert_eq!(count, 1);
    }

    // Regex find tests

    #[test]
    fn test_find_regex_basic() {
        let text = "foo bar foo";
        let result = find_in_text_regex(text, "foo", 0, true).unwrap();
        assert_eq!(result, Some((0, 3)));
    }

    #[test]
    fn test_find_regex_from_pos() {
        let text = "foo bar foo";
        let result = find_in_text_regex(text, "foo", 1, true).unwrap();
        assert_eq!(result, Some((8, 11)));
    }

    #[test]
    fn test_find_regex_case_insensitive() {
        let text = "Hello HELLO hello";
        let result = find_in_text_regex(text, "hello", 0, false).unwrap();
        assert_eq!(result, Some((0, 5)));
    }

    #[test]
    fn test_find_regex_word_boundary() {
        let text = "foobar foo";
        let result = find_in_text_regex(text, r"\bfoo\b", 0, true).unwrap();
        assert_eq!(result, Some((7, 10)));
    }

    #[test]
    fn test_find_regex_no_match() {
        let text = "hello world";
        let result = find_in_text_regex(text, "xyz", 0, true).unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn test_find_regex_invalid_pattern() {
        let result = find_in_text_regex("hello", "[", 0, true);
        assert!(result.is_err());
    }

    #[test]
    fn test_find_regex_empty_pattern() {
        let result = find_in_text_regex("hello", "", 0, true).unwrap();
        assert_eq!(result, None);
    }

    // Regex backward find tests

    #[test]
    fn test_find_regex_backward_basic() {
        let text = "foo bar foo";
        let result = find_in_text_regex_backward(text, "foo", text.len(), true).unwrap();
        assert_eq!(result, Some((8, 11)));
    }

    #[test]
    fn test_find_regex_backward_before_pos() {
        let text = "foo bar foo";
        let result = find_in_text_regex_backward(text, "foo", 8, true).unwrap();
        assert_eq!(result, Some((0, 3)));
    }

    #[test]
    fn test_find_regex_backward_no_match() {
        let text = "foo bar foo";
        let result = find_in_text_regex_backward(text, "xyz", text.len(), true).unwrap();
        assert_eq!(result, None);
    }

    // Regex replace all tests

    #[test]
    fn test_replace_all_regex_basic() {
        let (result, count) =
            replace_all_in_text_regex("cat cat cat", "cat", "dog", true, &mut 0, usize::MAX)
                .unwrap();
        assert_eq!(result, "dog dog dog");
        assert_eq!(count, 3);
    }

    #[test]
    fn test_replace_all_regex_capture_groups() {
        let (result, count) =
            replace_all_in_text_regex("foo bar baz", r"(\w+)", "[$1]", true, &mut 0, usize::MAX)
                .unwrap();
        assert_eq!(result, "[foo] [bar] [baz]");
        assert_eq!(count, 3);
    }

    #[test]
    fn test_replace_all_regex_case_insensitive() {
        let (result, count) =
            replace_all_in_text_regex("Cat cat CAT", "cat", "dog", false, &mut 0, usize::MAX)
                .unwrap();
        assert_eq!(result, "dog dog dog");
        assert_eq!(count, 3);
    }

    #[test]
    fn test_replace_all_regex_invalid_pattern() {
        let result = replace_all_in_text_regex("hello", "[", "x", true, &mut 0, usize::MAX);
        assert!(result.is_err());
    }

    // Regex replace first tests

    #[test]
    fn test_replace_first_regex_basic() {
        let result = replace_first_regex("cat cat cat", "cat", "dog", true).unwrap();
        assert_eq!(result, Some("dog cat cat".to_string()));
    }

    #[test]
    fn test_replace_first_regex_no_match() {
        let result = replace_first_regex("hello", "xyz", "dog", true).unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn test_replace_first_regex_capture_groups() {
        let result = replace_first_regex("hello world", r"(\w+)", "[$1]", true).unwrap();
        assert_eq!(result, Some("[hello] world".to_string()));
    }

    // Multi-line anchor tests — `^`/`$` should match per-line, not per-buffer.

    #[test]
    fn test_find_regex_anchor_start_of_line() {
        let text = "first\nsecond\nthird";
        let result = find_in_text_regex(text, r"^second", 0, true).unwrap();
        assert_eq!(result, Some((6, 12)));
    }

    #[test]
    fn test_find_regex_anchor_end_of_line() {
        let text = "first\nsecond\nthird";
        let result = find_in_text_regex(text, r"second$", 0, true).unwrap();
        assert_eq!(result, Some((6, 12)));
    }

    #[test]
    fn test_replace_all_regex_per_line_anchor() {
        let (result, count) =
            replace_all_in_text_regex("a\nb\nc", "^", "> ", true, &mut 0, usize::MAX).unwrap();
        // ^ matches before each line, so every line gets the prefix.
        assert_eq!(result, "> a\n> b\n> c");
        assert_eq!(count, 3);
    }

    // Anchors and word boundaries see the whole text, not a slice cut at the
    // cursor (T0048).

    #[test]
    fn regex_caret_does_not_match_mid_line_at_cursor() {
        // Byte 1 is after the `x`, mid-line: `^foo` must skip to line two.
        let result = find_in_text_regex("xfoo\nfoo", "^foo", 1, true).unwrap();
        assert_eq!(result, Some((5, 8)));
    }

    #[test]
    fn regex_dollar_backward_does_not_match_at_cut() {
        // Byte 2 is mid-line: the only `o$` is (2,3), which ends after it.
        let result = find_in_text_regex_backward("foo\nbar", "o$", 2, true).unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn regex_word_boundary_sees_text_before_cursor() {
        // Byte 1 is inside "foo": `\bo` must not treat the cursor as a boundary.
        let result = find_in_text_regex("foo oo", r"\bo", 1, true).unwrap();
        assert_eq!(result, Some((4, 5)));
    }

    // Regex search folds case for ASCII letters only (T0049). The `regex`
    // crate would fold `é`/`É` too, but grows the release binary by ~1.4 MB,
    // so the Find dialog says "case folding: ASCII only" instead. These tests
    // pin that documented behaviour: if the engine changes, the hint in
    // `ui/dialogs/find.rs` must change with it.

    #[test]
    fn regex_case_insensitive_is_ascii_only() {
        // `é` and `É` do not fold onto each other...
        assert_eq!(find_in_text_regex("CAFÉ", "café", 0, false).unwrap(), None);
        // ...while the ASCII letters around them do. `É` is 2 bytes.
        assert_eq!(
            find_in_text_regex("CAFÉ", "cafÉ", 0, false).unwrap(),
            Some((0, 5))
        );
    }

    #[test]
    fn regex_case_insensitive_is_ascii_only_backward_and_replace() {
        let text = "café CAFÉ";
        let back = find_in_text_regex_backward(text, "CAFé", text.len(), false).unwrap();
        assert_eq!(back, Some((0, 5)));
        let (out, count) =
            replace_all_in_text_regex(text, "Café", "tea", false, &mut 0, usize::MAX).unwrap();
        assert_eq!((out.as_str(), count), ("tea CAFÉ", 1));
    }

    #[test]
    fn regex_case_sensitive_distinguishes_non_ascii() {
        let result = find_in_text_regex("CAFÉ", "café", 0, true).unwrap();
        assert_eq!(result, None);
    }

    #[test]
    fn regex_word_class_is_ascii_only() {
        // `\w` is `[0-9A-Za-z_]`, consistent with ASCII-only case folding.
        let result = find_in_text_regex("CAFÉ!", r"\w+", 0, true).unwrap();
        assert_eq!(result, Some((0, 3)));
    }

    // replace_at_position_regex — anchor-aware "replace current selection"

    #[test]
    fn test_replace_at_position_basic() {
        let text = "foo bar foo";
        let r = replace_at_position_regex(text, "foo", "baz", 8, true).unwrap();
        assert_eq!(r, Some(("baz".to_string(), 3)));
    }

    #[test]
    fn test_replace_at_position_only_matches_at_start() {
        // No match starting exactly at byte 1 — there's a match at 0 but we
        // require start to align.
        let text = "foo";
        let r = replace_at_position_regex(text, "foo", "x", 1, true).unwrap();
        assert_eq!(r, None);
    }

    #[test]
    fn test_replace_at_position_capture_groups() {
        let text = "alice bob";
        let r = replace_at_position_regex(text, r"(\w+)", "[$1]", 6, true).unwrap();
        assert_eq!(r, Some(("[bob]".to_string(), 3)));
    }

    #[test]
    fn test_replace_at_position_anchor_uses_full_context() {
        // `^foo` only matches `foo` at the start of a line. Position 6 is the
        // start of "foo" on the second line, so the anchor resolves correctly
        // because the regex sees the surrounding newline.
        let text = "bar\nfoo";
        let r = replace_at_position_regex(text, "^foo", "baz", 4, true).unwrap();
        assert_eq!(r, Some(("baz".to_string(), 3)));
    }

    #[test]
    fn test_replace_at_position_invalid_pattern() {
        let r = replace_at_position_regex("text", "[", "x", 0, true);
        assert!(r.is_err());
    }

    #[test]
    fn test_replace_at_position_no_match() {
        let r = replace_at_position_regex("hello", "xyz", "x", 0, true).unwrap();
        assert_eq!(r, None);
    }

    /// T0249: `|` is the cursor.
    #[test]
    fn replace_all_moves_the_cursor_with_its_text() {
        for (text, search, by, regex, expected) in [
            ("cat |x cat", "cat", "horse", false, "horse |x horse"),
            ("|cat cat", "cat", "horse", false, "|horse horse"),
            ("cat| cat", "cat", "horse", false, "horse| horse"),
            ("cat c|at", "cat", "horse", false, "horse h|orse"),
            ("cat ca|t", "cat", "ö", false, "ö ö|"),
            ("cat ca|t", "cat", "", false, " |"),
            ("cat\nCAT\ncat|", "Cat", "é", false, "é\né\né|"),
            ("aİ\nİ|b", "b", "X", false, "aİ\nİ|X"),
            ("a\nb|\nc", "^", "> ", true, "> a\n> b|\n> c"),
            ("ab |ab", "(a)(b)", "$2-$1", true, "b-a |b-a"),
            ("no| match", "cat", "dog", false, "no| match"),
        ] {
            let mut cursor = text.find('|').unwrap();
            let text = text.replace('|', "");
            let (mut new, _) = if regex {
                replace_all_in_text_regex(&text, search, by, true, &mut cursor, usize::MAX)
            } else {
                replace_all_in_text(&text, search, by, false, &mut cursor, usize::MAX)
            }
            .unwrap();
            new.insert(cursor, '|');
            assert_eq!(new, expected);
        }
    }

    #[test]
    fn replace_all_finds_a_match_over_a_line_end() {
        let (text, count) =
            replace_all_in_text("a\nB\na\nb", "A\nb", "-", false, &mut 0, usize::MAX).unwrap();
        assert_eq!((text.as_str(), count), ("-\n-", 2));
    }

    /// T0249: 12 bytes are the most.
    #[test]
    fn replace_all_refuses_a_text_that_is_too_long() {
        for (text, search, by, regex, fits) in [
            ("a a a", "a", "1234", false, false),
            ("a a a", "a", "123", false, true),
            ("a a a", "A", "1234", false, false),
            ("a a a", "a", "1234", true, false),
            ("a a a", "(a)", "$1234", true, true),
            ("a a a", "(a) ", "$1$1$1$1$1$1", true, false),
            ("a, and more", "a,", "1234", false, false),
            ("no match in 12", "z", "", false, true),
        ] {
            let mut cursor = 1;
            let found = if regex {
                replace_all_in_text_regex(text, search, by, true, &mut cursor, 12)
            } else {
                replace_all_in_text(text, search, by, search == "a,", &mut cursor, 12)
            };
            assert_eq!(found.is_ok(), fits, "{text:?} {search:?} {by:?}: {found:?}");
            if !fits {
                assert_eq!((found, cursor), (Err(ReplaceError::TooLong), 1));
            }
        }
        let bad = replace_all_in_text_regex("a", "[", "b", true, &mut 0, 12);
        assert!(matches!(bad, Err(ReplaceError::InvalidRegex(_))), "{bad:?}");
    }

    /// T0249: gigabytes are not made first and refused after.
    #[test]
    fn a_text_that_is_too_long_is_not_made() {
        let mut new = Replacing::new("a b", 0, 12);
        let push = |by: &str, out: &mut String| out.push_str(by);
        assert_eq!(new.replace((0, 1), &["12345", "12345"], push), Ok(()));
        let more = ["12345"; 100];
        let refused = new.replace((2, 3), &more, push);
        assert_eq!(refused, Err(ReplaceError::TooLong));
        assert_eq!(new.out.len(), "1234512345 12345".len());
    }

    #[test]
    fn group_pieces_expand_to_the_same_text() {
        let re = RegexBuilder::new("(?<x>b)(c)").build().unwrap();
        let found = re.captures("abcd").unwrap();
        for (by, count) in [
            ("$1$2$0", 3),
            ("é$1é${2}0$x", 4),
            ("$$1$1", 2),
            ("$$$1", 2),
            ("$1$$", 2),
            ("${1$2}$2", 2),
            ("${1$2", 2),
            ("$", 1),
            ("a$ $", 3),
            ("plain", 1),
        ] {
            let (mut whole, mut parts) = (String::new(), String::new());
            found.expand(by, &mut whole);
            let pieces = group_pieces(by);
            pieces
                .iter()
                .for_each(|piece| found.expand(piece, &mut parts));
            assert_eq!((parts, pieces.len()), (whole, count), "{by:?}");
        }
    }
}
