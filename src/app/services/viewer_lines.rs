//! Line searches of the read-only viewer over the bytes of its file
//! (T0214): pure functions, with `memchr`, so a page of a file of gigabytes
//! costs the bytes looked at once, not a loop over each of them.

use memchr::{memchr, memchr_iter, memrchr};

/// The line number (1-based) of the byte at `offset`, counted from `known`,
/// a byte whose line number is known, or from the file's start when that is
/// nearer: the next page costs the page, not the file before it.
pub fn line_at(bytes: &[u8], offset: usize, known: (usize, usize)) -> usize {
    let (at, line) = known;
    let newlines = |from: usize, to: usize| memchr_iter(b'\n', &bytes[from..to]).count();
    if offset >= at {
        line + newlines(at, offset)
    } else if offset < at - offset {
        1 + newlines(0, offset)
    } else {
        // Saturating: another program can write to the mapped file.
        line.saturating_sub(newlines(offset, at)).max(1)
    }
}

/// The last line of the bytes `start..end`, whose first is line `first`:
/// the line holding byte `end - 1` (T0210).
pub fn last_line(bytes: &[u8], start: usize, end: usize, first: usize) -> usize {
    line_at(bytes, end.saturating_sub(1).max(start), (start, first))
}

/// The bytes of the whole lines holding the bytes `start..end` (T0210).
pub fn whole_lines(bytes: &[u8], start: usize, end: usize) -> (usize, usize) {
    let from = memrchr(b'\n', &bytes[..start]).map_or(0, |i| i + 1);
    // From the last byte: when it is a newline, the lines end with it.
    let last = end.saturating_sub(1).max(start);
    let to = memchr(b'\n', &bytes[last..]).map_or(bytes.len(), |i| last + i + 1);
    (from, to)
}

/// Where line `line` (1-based) of `bytes` starts, or its length when it has
/// fewer lines.
pub fn line_offset(bytes: &[u8], line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    memchr_iter(b'\n', bytes)
        .nth(line - 2)
        .map_or(bytes.len(), |i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The byte-by-byte code before T0214, kept as the reference.
    fn old_page_lines(bytes: &[u8], start: usize, end: usize) -> (usize, usize, (usize, usize)) {
        let nl = |b: &u8| *b == b'\n';
        let first = bytes[..start].iter().filter(|b| nl(b)).count() + 1;
        let inner = end.saturating_sub(1).max(start);
        let last = first + bytes[start..inner].iter().filter(|b| nl(b)).count();
        let span_start = bytes[..start].iter().rposition(nl).map_or(0, |i| i + 1);
        let span_end = if end > start && bytes[end - 1] == b'\n' {
            end
        } else {
            bytes[end..]
                .iter()
                .position(nl)
                .map_or(bytes.len(), |i| end + i + 1)
        };
        (first, last, (span_start, span_end))
    }

    fn old_line_offset(bytes: &[u8], target_line: usize) -> usize {
        if target_line <= 1 {
            return 0;
        }
        let mut line_count = 1usize;
        for (i, &byte) in bytes.iter().enumerate() {
            if line_count >= target_line {
                return i;
            }
            if byte == b'\n' {
                line_count += 1;
            }
        }
        bytes.len()
    }

    /// T0214: the lines, spans and offsets are those of the byte-by-byte
    /// code, for every range of each sample (so a page edge on, before and
    /// after a newline, and the last byte), counted from every known byte.
    #[test]
    fn viewer_lines_match_the_byte_by_byte_count() {
        let samples: [&[u8]; 9] = [
            b"",
            b"\n",
            b"no newline at all",
            b"\n\n\n\n\n\n",
            b"one\r\ntwo\r\n\r\nthree\r\n",
            b"one\ntwo\n\nfour, no newline at the end",
            b"\nstarts and ends with one\n",
            "caff\u{e8}\n\u{20ac}\u{1F600}\nend".as_bytes(),
            b"bytes \xff\n\0\n not UTF-8",
        ];
        for bytes in samples {
            let len = bytes.len();
            for start in 0..=len {
                let line = old_page_lines(bytes, start, start).0;
                for known in 0..=len {
                    let known = (known, old_page_lines(bytes, known, known).0);
                    assert_eq!(
                        line_at(bytes, start, known),
                        line,
                        "{bytes:?} {start} from {known:?}"
                    );
                }
                // The viewer never shows an empty page.
                for end in start + 1..=len {
                    let new = (
                        line,
                        last_line(bytes, start, end, line),
                        whole_lines(bytes, start, end),
                    );
                    assert_eq!(
                        new,
                        old_page_lines(bytes, start, end),
                        "{bytes:?} {start}..{end}"
                    );
                    // Whole lines stay as they are.
                    assert_eq!(whole_lines(bytes, new.2.0, new.2.1), new.2);
                }
            }
            for line in 0..len + 3 {
                assert_eq!(
                    line_offset(bytes, line),
                    old_line_offset(bytes, line),
                    "{bytes:?} line {line}"
                );
            }
        }
    }
}
