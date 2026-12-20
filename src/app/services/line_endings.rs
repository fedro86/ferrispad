//! Line endings: the CRLF → LF normalization shared with `build.rs` (T0133),
//! and what the editor shows and converts (T0220): which line ending a text
//! uses, and the text with all of them made one.
//!
//! `build.rs` includes this file with `#[path]`: a Windows checkout
//! (`core.autocrlf`) turns THIRD-PARTY-NOTICES.md into CRLF, and the
//! embedded notices must be the same text on every platform. So this file
//! uses `std` only.

/// `bytes` with every CRLF turned into LF. A lone CR stays as it is.
pub fn to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// One line ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineEnding {
    /// `\r\n`, Windows.
    Crlf,
    /// `\n`, Linux, macOS and the other Unixes.
    Lf,
    /// `\r` alone, the classic Mac OS.
    Cr,
}

impl LineEnding {
    /// Every line ending, in the order the menu lists them.
    pub const ALL: [LineEnding; 3] = [LineEnding::Crlf, LineEnding::Lf, LineEnding::Cr];

    /// Its bytes.
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Crlf => "\r\n",
            LineEnding::Lf => "\n",
            LineEnding::Cr => "\r",
        }
    }

    /// Its name, as Windows Notepad shows it.
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Crlf => "Windows (CRLF)",
            LineEnding::Lf => "Unix (LF)",
            LineEnding::Cr => "Macintosh (CR)",
        }
    }

    /// The platform's own: CRLF on Windows, LF elsewhere. What a new
    /// document's lines end with.
    pub fn platform() -> Self {
        if cfg!(windows) {
            LineEnding::Crlf
        } else {
            LineEnding::Lf
        }
    }
}

/// How many of each line ending a text holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineEndingCounts {
    pub crlf: u64,
    pub lf: u64,
    pub cr: u64,
}

impl LineEndingCounts {
    /// The counts of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let mut scan = LineEndingScan::default();
        scan.feed(bytes);
        scan.finish()
    }

    /// These counts after an edit that replaced the text `before` with
    /// `after`, each with its unchanged neighbour byte on both sides (none
    /// at the text's start or end). The neighbours make a pair cut or made
    /// at the edit's edges count, and whatever lies beyond them counts the
    /// same in both, so the difference is exact.
    pub fn edited(self, before: &[u8], after: &[u8]) -> Self {
        self.replaced(Self::of(before), Self::of(after))
    }

    /// These counts with the counts `old` of a piece of the text replaced
    /// by `new`, as [`LineEndingCounts::edited`] counts them.
    pub fn replaced(self, old: Self, new: Self) -> Self {
        // Added before it is subtracted: a neighbour byte can count in
        // `old` as what it is not in the whole text (an LF whose CR lies
        // outside), more than the whole text holds of it. The same
        // miscount is in `new`, so the sum never falls below `old`.
        let apply = |n: u64, old: u64, new: u64| n.saturating_add(new).saturating_sub(old);
        Self {
            crlf: apply(self.crlf, old.crlf, new.crlf),
            lf: apply(self.lf, old.lf, new.lf),
            cr: apply(self.cr, old.cr, new.cr),
        }
    }

    /// How many bytes a text of `len` bytes with these counts holds once
    /// every line ending is `to` (T0220): computed, so a conversion that
    /// would not fit can be refused before the text is read.
    pub fn converted_len(&self, len: u64, to: LineEnding) -> u64 {
        let endings = self.crlf.saturating_add(self.lf).saturating_add(self.cr);
        let ending_bytes = self
            .crlf
            .saturating_mul(2)
            .saturating_add(self.lf)
            .saturating_add(self.cr);
        len.saturating_sub(ending_bytes)
            .saturating_add(endings.saturating_mul(to.as_str().len() as u64))
    }

    /// What these counts say about the text.
    pub fn style(&self) -> LineEndingStyle {
        let kinds = [
            (LineEnding::Crlf, self.crlf),
            (LineEnding::Lf, self.lf),
            (LineEnding::Cr, self.cr),
        ];
        let used = kinds.iter().filter(|(_, n)| *n > 0).count();
        // Ties go to the first in the menu's order.
        let majority = kinds
            .iter()
            .rev()
            .max_by_key(|(_, n)| *n)
            .map_or(LineEnding::Lf, |(e, _)| *e);
        match used {
            0 => LineEndingStyle::None,
            1 => LineEndingStyle::One(majority),
            _ => LineEndingStyle::Mixed(majority),
        }
    }
}

/// Counts the line endings of a text read in pieces: a CRLF cut between
/// two pieces counts once, as a CRLF.
#[derive(Debug, Clone, Copy, Default)]
pub struct LineEndingScan {
    /// Every `\n`, every `\r`, and every `\r\n` pair.
    lf_bytes: u64,
    cr_bytes: u64,
    pairs: u64,
    /// The last byte fed so far was a `\r`.
    after_cr: bool,
}

impl LineEndingScan {
    /// Count the next piece of the text.
    pub fn feed(&mut self, bytes: &[u8]) {
        let Some((&first, _)) = bytes.split_first() else {
            return;
        };
        if self.after_cr && first == b'\n' {
            self.pairs += 1;
        }
        // Branch-free sums, which the compiler vectorizes: a file of a
        // gigabyte is counted in a fraction of a second.
        self.lf_bytes += bytes.iter().filter(|&&b| b == b'\n').count() as u64;
        self.cr_bytes += bytes.iter().filter(|&&b| b == b'\r').count() as u64;
        self.pairs += bytes
            .windows(2)
            .filter(|w| w[0] == b'\r' && w[1] == b'\n')
            .count() as u64;
        self.after_cr = bytes.last() == Some(&b'\r');
    }

    /// The counts of everything fed.
    pub fn finish(self) -> LineEndingCounts {
        LineEndingCounts {
            crlf: self.pairs,
            lf: self.lf_bytes - self.pairs,
            cr: self.cr_bytes - self.pairs,
        }
    }
}

/// Which line ending a text uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEndingStyle {
    /// None: an empty text or a single line.
    None,
    /// This one only.
    One(LineEnding),
    /// More than one; the one most lines end with.
    Mixed(LineEnding),
}

impl LineEndingStyle {
    /// What a new line in this text ends with: its own line ending, the
    /// most used one when mixed, and `new` (the platform's) when it has
    /// none yet.
    pub fn for_new_lines(self, new: LineEnding) -> LineEnding {
        match self {
            LineEndingStyle::None => new,
            LineEndingStyle::One(e) | LineEndingStyle::Mixed(e) => e,
        }
    }

    /// The single line ending the text is in, as the menu checks it:
    /// `new` when it has none yet, `None` when mixed.
    pub fn checked(self, new: LineEnding) -> Option<LineEnding> {
        match self {
            LineEndingStyle::None => Some(new),
            LineEndingStyle::One(e) => Some(e),
            LineEndingStyle::Mixed(_) => None,
        }
    }

    /// The status bar's name for it: a text with no line ending yet shows
    /// the one its new lines get (`new`).
    pub fn label(self, new: LineEnding) -> &'static str {
        match self.checked(new) {
            Some(e) => e.label(),
            None => "Mixed",
        }
    }
}

/// `bytes` with every line ending (CRLF, LF, lone CR) made `to`, and where
/// the byte offset `pos` of `bytes` is in the result. An offset inside a
/// CRLF goes to the start of the new line ending.
pub fn convert(bytes: &[u8], to: LineEnding, pos: usize) -> (Vec<u8>, usize) {
    let to = to.as_str().as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 32);
    let mut new_pos = None;
    let mut i = 0;
    while i < bytes.len() {
        if i >= pos && new_pos.is_none() {
            new_pos = Some(out.len());
        }
        match bytes[i] {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {
                if i + 1 == pos {
                    new_pos = Some(out.len());
                }
                out.extend_from_slice(to);
                i += 2;
            }
            b'\r' | b'\n' => {
                out.extend_from_slice(to);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    let new_pos = new_pos.unwrap_or(out.len());
    (out, new_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_crlf_becomes_lf() {
        assert_eq!(to_lf(b"a\r\nb\r\n\r\nc"), b"a\nb\n\nc");
        assert_eq!(to_lf(b"a\nb\n"), b"a\nb\n");
        assert_eq!(to_lf(b"lone\rcr\r"), b"lone\rcr\r");
        assert_eq!(to_lf("é\r\n→".as_bytes()), "é\n→".as_bytes());
        assert_eq!(to_lf(b""), b"");
    }

    fn style(bytes: &[u8]) -> LineEndingStyle {
        LineEndingCounts::of(bytes).style()
    }

    #[test]
    fn line_ending_of_each_kind_of_text() {
        use LineEnding::*;
        use LineEndingStyle::*;
        let cases: &[(&[u8], LineEndingStyle)] = &[
            (b"one\r\ntwo\r\n", One(Crlf)),
            (b"one\r\ntwo", One(Crlf)),
            (b"one\ntwo\n", One(Lf)),
            (b"one\rtwo\r", One(Cr)),
            (b"", None),
            (b"one line", None),
            ("é→日本".as_bytes(), None),
            (b"\r\n", One(Crlf)),
            (b"\n\r", Mixed(Lf)),
            (b"a\r\nb\nc\r\n", Mixed(Crlf)),
            (b"a\nb\r\nc\n", Mixed(Lf)),
            (b"a\rb\rc\n", Mixed(Cr)),
            (b"a\r\r\n", Mixed(Crlf)),
        ];
        for (bytes, want) in cases {
            assert_eq!(style(bytes), *want, "{:?}", String::from_utf8_lossy(bytes));
        }
        assert_eq!(
            LineEndingCounts::of(b"a\r\nb\nc\rd\r\r\n"),
            LineEndingCounts {
                crlf: 2,
                lf: 1,
                cr: 2
            }
        );
    }

    /// A text read in pieces counts as the whole text: a CRLF cut between
    /// two pieces (the editor reads its buffer 1 MiB at a time) is one
    /// CRLF, never a CR and an LF.
    #[test]
    fn line_ending_crlf_split_across_a_chunk_edge() {
        const MIB: usize = 1 << 20;
        let mut text = vec![b'a'; MIB - 1];
        text.extend_from_slice(b"\r\nb\r\n");
        let whole = LineEndingCounts::of(&text);
        assert_eq!(whole.style(), LineEndingStyle::One(LineEnding::Crlf));
        for cut in [MIB - 2, MIB - 1, MIB, MIB + 1, text.len()] {
            let mut scan = LineEndingScan::default();
            for piece in [&text[..cut], &[][..], &text[cut..]] {
                scan.feed(piece);
            }
            assert_eq!(scan.finish(), whole, "cut at {cut}");
        }
        let mut scan = LineEndingScan::default();
        text.chunks(MIB).for_each(|c| scan.feed(c));
        assert_eq!(scan.finish(), whole, "1 MiB chunks");
        // A CR at the end of the text, and at the end of a piece with no
        // LF after it, is a lone CR.
        let mut scan = LineEndingScan::default();
        scan.feed(b"a\r");
        scan.feed(b"b\r");
        assert_eq!(scan.finish().style(), LineEndingStyle::One(LineEnding::Cr));
    }

    /// Every edit at every place of a mixed text: the counts updated from
    /// the edited bytes and their neighbours are the counts of the result.
    #[test]
    fn line_ending_counts_follow_every_edit() {
        let text: &[u8] = b"a\r\nb\nc\r\r\nd\re\n\r";
        let inserts: &[&[u8]] = &[b"", b"\r", b"\n", b"\r\n", b"x", b"\n\r", b"y\r"];
        let with_neighbours = |t: &[u8], start: usize, end: usize| -> Vec<u8> {
            t[start.saturating_sub(1)..(end + 1).min(t.len())].to_vec()
        };
        for start in 0..=text.len() {
            for end in start..=text.len() {
                for ins in inserts {
                    let mut edited = text[..start].to_vec();
                    edited.extend_from_slice(ins);
                    edited.extend_from_slice(&text[end..]);
                    let before = with_neighbours(text, start, end);
                    let after = with_neighbours(&edited, start, start + ins.len());
                    assert_eq!(
                        LineEndingCounts::of(text).edited(&before, &after),
                        LineEndingCounts::of(&edited),
                        "{start}..{end} replaced by {ins:?}"
                    );
                }
            }
        }
    }

    /// Review of #452: the size after a conversion, from the counts alone,
    /// is the size of the converted text, and an LF text near FLTK's limit
    /// grows past it as CRLF.
    #[test]
    fn line_ending_converted_len_matches_the_conversion() {
        let texts: &[&[u8]] = &[b"", b"one line", b"a\r\nb\nc\rd\r\r\n", b"\n\n\n", b"x\r"];
        for text in texts {
            let counts = LineEndingCounts::of(text);
            for to in LineEnding::ALL {
                assert_eq!(
                    counts.converted_len(text.len() as u64, to),
                    convert(text, to, 0).0.len() as u64,
                    "{text:?} to {to:?}"
                );
            }
        }
        // 1.6 GiB of LF text in 600 million lines: 600 million more bytes
        // as CRLF, past the 1.9 GiB an FLTK buffer takes.
        let gib = 1u64 << 30;
        let len = gib * 16 / 10;
        let lf = LineEndingCounts {
            crlf: 0,
            lf: 600_000_000,
            cr: 0,
        };
        assert_eq!(lf.converted_len(len, LineEnding::Crlf), len + 600_000_000);
        assert_eq!(lf.converted_len(len, LineEnding::Cr), len);
        let crlf = LineEndingCounts {
            crlf: 600_000_000,
            lf: 0,
            cr: 0,
        };
        assert_eq!(crlf.converted_len(len, LineEnding::Lf), len - 600_000_000);
        assert_eq!(
            LineEndingCounts {
                crlf: u64::MAX,
                lf: u64::MAX,
                cr: 0
            }
            .converted_len(u64::MAX, LineEnding::Crlf),
            u64::MAX,
            "saturates, never wraps"
        );
    }

    #[test]
    fn line_ending_labels_and_new_lines() {
        use LineEnding::*;
        use LineEndingStyle::*;
        assert_eq!(One(Crlf).label(Lf), "Windows (CRLF)");
        assert_eq!(One(Lf).label(Crlf), "Unix (LF)");
        assert_eq!(One(Cr).label(Lf), "Macintosh (CR)");
        assert_eq!(Mixed(Crlf).label(Lf), "Mixed");
        assert_eq!(None.label(Crlf), "Windows (CRLF)");
        assert_eq!(None.label(Lf), "Unix (LF)");
        assert_eq!(None.for_new_lines(Crlf), Crlf);
        assert_eq!(Mixed(Cr).for_new_lines(Lf), Cr);
        assert_eq!(One(Crlf).for_new_lines(Lf), Crlf);
        assert_eq!(Mixed(Cr).checked(Lf), Option::None);
        let platform = if cfg!(windows) { Crlf } else { Lf };
        assert_eq!(LineEnding::platform(), platform);
    }

    #[test]
    fn line_ending_conversion_each_direction() {
        use LineEnding::*;
        let crlf: &[u8] = b"one\r\ntwo\r\n\r\nthree";
        let lf: &[u8] = b"one\ntwo\n\nthree";
        let cr: &[u8] = b"one\rtwo\r\rthree";
        for from in [crlf, lf, cr] {
            for (to, want) in [(Crlf, crlf), (Lf, lf), (Cr, cr)] {
                assert_eq!(convert(from, to, 0).0, want, "{from:?} to {to:?}");
            }
        }
        // A mixed text becomes one line ending.
        assert_eq!(convert(b"a\r\nb\nc\rd", Crlf, 0).0, b"a\r\nb\r\nc\r\nd");
        assert_eq!(convert("é\r\n→".as_bytes(), Lf, 0).0, "é\n→".as_bytes());
        assert_eq!(convert(b"", Crlf, 0), (Vec::new(), 0));
        // Round trips: CRLF → LF → CRLF is the original, byte for byte.
        assert_eq!(convert(&convert(crlf, Lf, 0).0, Crlf, 0).0, crlf);
        assert_eq!(convert(&convert(crlf, Cr, 0).0, Crlf, 0).0, crlf);
    }

    #[test]
    fn line_ending_conversion_keeps_the_cursor_on_its_character() {
        use LineEnding::*;
        let crlf: &[u8] = b"ab\r\ncd\r\n";
        // Offsets of 'a', 'b', '\r', '\n' (inside the pair), 'c', 'd', end.
        let to_lf = [(0, 0), (1, 1), (2, 2), (3, 2), (4, 3), (5, 4), (8, 6)];
        for (pos, want) in to_lf {
            assert_eq!(convert(crlf, Lf, pos).1, want, "offset {pos}");
        }
        assert_eq!(convert(b"ab\ncd", Crlf, 3).1, 4);
        assert_eq!(convert(b"ab\ncd", Crlf, 5).1, 6);
        assert_eq!(convert(b"ab", Crlf, 99).1, 2);
    }
}
