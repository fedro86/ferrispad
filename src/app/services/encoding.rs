//! The text encodings a file can be read and written in (T0221).
//!
//! FerrisPad holds every text as UTF-8; a file's encoding says how its
//! bytes become that text and back. A file opens as UTF-8 unless a byte
//! order mark says it is UTF-16 ([`TextEncoding::sniff`]): no statistical
//! guessing. File > Reopen with Encoding reads it in another one, File >
//! Save with Encoding writes it in another one.
//!
//! The single-byte and CJK encodings come from `encoding_rs`. Two are
//! written here, because `encoding_rs` follows the WHATWG Encoding
//! Standard: there the label "ISO-8859-1" means Windows-1252, and UTF-16 is
//! decoded but never encoded.

use std::borrow::Cow;

use encoding_rs::{EncoderResult, Encoding};

/// An encoding of File > Reopen with Encoding and Save with Encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextEncoding {
    /// UTF-8, the editor's own, and every file's without a UTF-16 BOM.
    #[default]
    Utf8,
    /// UTF-16, little-endian (Notepad's "UTF-16 LE").
    Utf16Le,
    /// UTF-16, big-endian.
    Utf16Be,
    /// Windows-1252, Notepad's "ANSI" on Western systems.
    Windows1252,
    /// ISO-8859-1 (Latin-1): each byte is the character of the same
    /// number, U+0000 to U+00FF.
    Iso8859_1,
    /// ISO-8859-15 (Latin-9): Latin-1 with the euro sign.
    Iso8859_15,
    /// Windows-1250, Central European.
    Windows1250,
    /// Windows-1251, Cyrillic.
    Windows1251,
    /// Shift_JIS, Japanese.
    ShiftJis,
    /// GBK, Simplified Chinese.
    Gbk,
}

/// A character the target encoding cannot hold, and where it is: a save
/// in that encoding is refused rather than writing `?` in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unrepresentable {
    pub ch: char,
    /// The 1-based line it is on (CRLF, LF and CR each end a line).
    pub line: usize,
    /// Its 1-based column, in characters.
    pub column: usize,
}

impl Unrepresentable {
    /// The character that starts at byte `at` of `text`.
    fn at(text: &str, at: usize, ch: char) -> Self {
        let before = text.get(..at).unwrap_or(text);
        let mut line = 1;
        let mut column = 1;
        let mut chars = before.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' if chars.peek() == Some(&'\n') => {}
                '\r' | '\n' => {
                    line += 1;
                    column = 1;
                }
                _ => column += 1,
            }
        }
        Self { ch, line, column }
    }

    /// What the refused save says about it, in `encoding`.
    pub fn describe(self, encoding: TextEncoding) -> String {
        // A control, a space or a format character (category Cf, such as
        // U+202E, which would reorder the dialog's text) is not quoted.
        let shown = if self.ch.is_control() || self.ch.is_whitespace() || is_format(self.ch) {
            String::new()
        } else {
            format!("\u{201C}{}\u{201D} ", self.ch)
        };
        format!(
            "The character {shown}(U+{:04X}) on line {}, column {} cannot be written in {}.",
            u32::from(self.ch),
            self.line,
            self.column,
            encoding.label()
        )
    }
}

/// Whether `ch` is a format character, Unicode's general category Cf
/// (Unicode 16): invisible, and some of them reorder the text around them.
fn is_format(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0xAD | 0x600..=0x605
            | 0x61C
            | 0x6DD
            | 0x70F
            | 0x890..=0x891
            | 0x8E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// An item of File > Save with Encoding (T0221): an encoding, and whether
/// the file starts with its byte order mark. UTF-8 is offered with and
/// without one; UTF-16 always has one, as Notepad writes it, so the next
/// open tells it from UTF-8; the others have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveEncoding {
    pub encoding: TextEncoding,
    pub bom: bool,
}

impl SaveEncoding {
    /// Every item, in the menu's order.
    pub fn all() -> Vec<SaveEncoding> {
        let mut all = Vec::with_capacity(TextEncoding::ALL.len() + 1);
        for encoding in TextEncoding::ALL {
            if encoding == TextEncoding::Utf8 {
                all.push(SaveEncoding {
                    encoding,
                    bom: false,
                });
            }
            all.push(SaveEncoding {
                encoding,
                bom: encoding.has_bom(),
            });
        }
        all
    }

    /// Its name in the menu: "UTF-8 with BOM" for UTF-8's with one, the
    /// encoding's own for the others.
    pub fn label(self) -> &'static str {
        match self {
            SaveEncoding {
                encoding: TextEncoding::Utf8,
                bom: true,
            } => "UTF-8 with BOM",
            SaveEncoding { encoding, .. } => encoding.label(),
        }
    }
}

impl TextEncoding {
    /// Every encoding, in the menus' order.
    pub const ALL: [TextEncoding; 10] = [
        TextEncoding::Utf8,
        TextEncoding::Utf16Le,
        TextEncoding::Utf16Be,
        TextEncoding::Windows1252,
        TextEncoding::Iso8859_1,
        TextEncoding::Iso8859_15,
        TextEncoding::Windows1250,
        TextEncoding::Windows1251,
        TextEncoding::ShiftJis,
        TextEncoding::Gbk,
    ];

    /// Its name in the menus and the status bar.
    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Windows1252 => "Windows-1252",
            TextEncoding::Iso8859_1 => "ISO-8859-1",
            TextEncoding::Iso8859_15 => "ISO-8859-15",
            TextEncoding::Windows1250 => "Windows-1250",
            TextEncoding::Windows1251 => "Windows-1251",
            TextEncoding::ShiftJis => "Shift-JIS",
            TextEncoding::Gbk => "GBK",
        }
    }

    /// The status bar's name for a file with bytes that are not valid in
    /// it, shown as U+FFFD (T0210).
    pub fn invalid_label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8 (invalid bytes)",
            TextEncoding::Utf16Le => "UTF-16 LE (invalid bytes)",
            TextEncoding::Utf16Be => "UTF-16 BE (invalid bytes)",
            TextEncoding::Windows1252 => "Windows-1252 (invalid bytes)",
            TextEncoding::Iso8859_1 => "ISO-8859-1 (invalid bytes)",
            TextEncoding::Iso8859_15 => "ISO-8859-15 (invalid bytes)",
            TextEncoding::Windows1250 => "Windows-1250 (invalid bytes)",
            TextEncoding::Windows1251 => "Windows-1251 (invalid bytes)",
            TextEncoding::ShiftJis => "Shift-JIS (invalid bytes)",
            TextEncoding::Gbk => "GBK (invalid bytes)",
        }
    }

    /// Its name in the session file: the WHATWG label, lower case.
    pub fn id(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "utf-8",
            TextEncoding::Utf16Le => "utf-16le",
            TextEncoding::Utf16Be => "utf-16be",
            TextEncoding::Windows1252 => "windows-1252",
            TextEncoding::Iso8859_1 => "iso-8859-1",
            TextEncoding::Iso8859_15 => "iso-8859-15",
            TextEncoding::Windows1250 => "windows-1250",
            TextEncoding::Windows1251 => "windows-1251",
            TextEncoding::ShiftJis => "shift_jis",
            TextEncoding::Gbk => "gbk",
        }
    }

    /// The encoding the session file names, `None` for a name it does
    /// not know (the session file is not trusted: a restore then reads the
    /// file as an open does).
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|e| e.id().eq_ignore_ascii_case(id))
    }

    /// Whether a byte order mark can be written in it: the Unicode ones.
    pub fn has_bom(self) -> bool {
        matches!(
            self,
            TextEncoding::Utf8 | TextEncoding::Utf16Le | TextEncoding::Utf16Be
        )
    }

    /// The encoding a byte order mark at the start of `bytes` names:
    /// UTF-16 LE (`FF FE`), UTF-16 BE (`FE FF`) or UTF-8 (`EF BB BF`).
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\xFF\xFE") {
            Some(TextEncoding::Utf16Le)
        } else if bytes.starts_with(b"\xFE\xFF") {
            Some(TextEncoding::Utf16Be)
        } else if bytes.starts_with(b"\xEF\xBB\xBF") {
            Some(TextEncoding::Utf8)
        } else {
            None
        }
    }

    /// The `encoding_rs` encoding, for the ones it writes as they are.
    fn whatwg(self) -> Option<&'static Encoding> {
        match self {
            TextEncoding::Windows1252 => Some(encoding_rs::WINDOWS_1252),
            TextEncoding::Iso8859_15 => Some(encoding_rs::ISO_8859_15),
            TextEncoding::Windows1250 => Some(encoding_rs::WINDOWS_1250),
            TextEncoding::Windows1251 => Some(encoding_rs::WINDOWS_1251),
            TextEncoding::ShiftJis => Some(encoding_rs::SHIFT_JIS),
            TextEncoding::Gbk => Some(encoding_rs::GBK),
            TextEncoding::Utf8
            | TextEncoding::Utf16Le
            | TextEncoding::Utf16Be
            | TextEncoding::Iso8859_1 => None,
        }
    }

    /// The text of `bytes` in this encoding, and whether some of them were
    /// not valid in it (each invalid sequence is one U+FFFD). A byte order
    /// mark is not taken off: it is U+FEFF at the start of the text, where
    /// [`crate::app::services::text_ops::DiskFormat::decode`] finds it.
    pub fn decode(self, bytes: Vec<u8>) -> (String, bool) {
        match self {
            TextEncoding::Utf8 => match String::from_utf8(bytes) {
                Ok(text) => (text, false),
                Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
            },
            TextEncoding::Iso8859_1 => (bytes.iter().map(|&b| char::from(b)).collect(), false),
            TextEncoding::Utf16Le => whatwg_decode(encoding_rs::UTF_16LE, &bytes),
            TextEncoding::Utf16Be => whatwg_decode(encoding_rs::UTF_16BE, &bytes),
            other => match other.whatwg() {
                Some(encoding) => whatwg_decode(encoding, &bytes),
                None => (String::from_utf8_lossy(&bytes).into_owned(), true),
            },
        }
    }

    /// `text` as bytes in this encoding, a U+FEFF at its start written as
    /// this encoding's byte order mark. A character the encoding cannot
    /// hold refuses the whole text: nothing is replaced.
    pub fn encode(self, text: &str) -> Result<Cow<'_, [u8]>, Unrepresentable> {
        match self {
            TextEncoding::Utf8 => Ok(Cow::Borrowed(text.as_bytes())),
            TextEncoding::Utf16Le => Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
            TextEncoding::Utf16Be => Ok(text.encode_utf16().flat_map(u16::to_be_bytes).collect()),
            TextEncoding::Iso8859_1 => {
                let mut out = Vec::with_capacity(text.len());
                for (at, ch) in text.char_indices() {
                    match u8::try_from(u32::from(ch)) {
                        Ok(byte) => out.push(byte),
                        Err(_) => return Err(Unrepresentable::at(text, at, ch)),
                    }
                }
                Ok(Cow::Owned(out))
            }
            other => match other.whatwg() {
                Some(encoding) => whatwg_encode(encoding, text).map(Cow::Owned),
                None => Ok(Cow::Borrowed(text.as_bytes())),
            },
        }
    }
}

/// `bytes` decoded by `encoding_rs`, a byte order mark kept as U+FEFF.
fn whatwg_decode(encoding: &'static Encoding, bytes: &[u8]) -> (String, bool) {
    let (text, had_errors) = encoding.decode_without_bom_handling(bytes);
    (text.into_owned(), had_errors)
}

/// `text` encoded by `encoding_rs`, refused at the first character the
/// encoding cannot hold (its own encoder would write `&#NNNN;` there), or
/// writes as another one: Shift_JIS writes "¥" as 0x5C, which reads back
/// as a backslash (review of #455). The bytes are read back, and the first
/// character that differs from the text's is the one refused.
fn whatwg_encode(encoding: &'static Encoding, text: &str) -> Result<Vec<u8>, Unrepresentable> {
    let out = whatwg_encode_mapped(encoding, text)?;
    let (back, _) = encoding.decode_without_bom_handling(&out);
    if back == text {
        return Ok(out);
    }
    let mut back = back.chars();
    let mut last = None;
    for (at, ch) in text.char_indices() {
        if back.next() != Some(ch) {
            return Err(Unrepresentable::at(text, at, ch));
        }
        last = Some((at, ch));
    }
    // The text is a start of what was read back: its last character, or
    // the first one, wrote more than itself.
    let (at, ch) = last.unwrap_or((0, '\u{FFFD}'));
    Err(Unrepresentable::at(text, at, ch))
}

/// [`whatwg_encode`]'s bytes, refused only where `encoding_rs` has no
/// mapping.
fn whatwg_encode_mapped(
    encoding: &'static Encoding,
    text: &str,
) -> Result<Vec<u8>, Unrepresentable> {
    let mut encoder = encoding.new_encoder();
    let mut out = Vec::with_capacity(
        encoder
            .max_buffer_length_from_utf8_without_replacement(text.len())
            .unwrap_or(text.len()),
    );
    let mut read = 0;
    loop {
        let rest = text.get(read..).unwrap_or("");
        let (result, n) = encoder.encode_from_utf8_to_vec_without_replacement(rest, &mut out, true);
        read += n;
        match result {
            EncoderResult::InputEmpty => return Ok(out),
            EncoderResult::OutputFull => out.reserve(out.capacity().max(1024)),
            EncoderResult::Unmappable(ch) => {
                return Err(Unrepresentable::at(
                    text,
                    read.saturating_sub(ch.len_utf8()),
                    ch,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample of each script an encoding holds, and its bytes there.
    fn samples() -> Vec<(TextEncoding, &'static str, Vec<u8>)> {
        let utf16le = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let utf16be = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mixed = "café\r\nПривет 日本語 €\n😀";
        vec![
            (TextEncoding::Utf8, mixed, mixed.as_bytes().to_vec()),
            (TextEncoding::Utf16Le, mixed, utf16le(mixed)),
            (TextEncoding::Utf16Be, mixed, utf16be(mixed)),
            (
                TextEncoding::Windows1252,
                "café € “quoted” – Œuvre",
                b"caf\xE9 \x80 \x93quoted\x94 \x96 \x8Cuvre".to_vec(),
            ),
            (
                TextEncoding::Iso8859_1,
                "café ÿ \u{80}\u{9F}",
                b"caf\xE9 \xFF \x80\x9F".to_vec(),
            ),
            (
                TextEncoding::Iso8859_15,
                "€ Œ ž",
                b"\xA4 \xBC \xB8".to_vec(),
            ),
            (
                TextEncoding::Windows1250,
                "Łódź, Příliš",
                b"\xA3\xF3d\x9F, P\xF8\xEDli\x9A".to_vec(),
            ),
            (
                TextEncoding::Windows1251,
                "Привет",
                b"\xCF\xF0\xE8\xE2\xE5\xF2".to_vec(),
            ),
            (
                TextEncoding::ShiftJis,
                "日本語 ｶﾅ",
                b"\x93\xFA\x96\x7B\x8C\xEA \xB6\xC5".to_vec(),
            ),
            (
                TextEncoding::Gbk,
                "中文 €",
                b"\xD6\xD0\xCE\xC4 \x80".to_vec(),
            ),
        ]
    }

    #[test]
    fn encoding_each_sample_decodes_and_encodes_back_byte_for_byte() {
        for (encoding, text, bytes) in samples() {
            let (decoded, invalid) = encoding.decode(bytes.clone());
            assert_eq!(decoded, text, "{encoding:?}: decode");
            assert!(!invalid, "{encoding:?}: marked invalid");
            assert_eq!(
                encoding.encode(text).as_deref(),
                Ok(&bytes[..]),
                "{encoding:?}: encode"
            );
        }
    }

    /// Every byte of the single-byte encodings round-trips, the five
    /// undefined ones of Windows-1252 (0x81, 0x8D, 0x8F, 0x90, 0x9D) too:
    /// any file reopened in one of them saves back byte for byte.
    #[test]
    fn encoding_every_byte_of_a_single_byte_encoding_round_trips() {
        let all: Vec<u8> = (0..=255).collect();
        for encoding in [TextEncoding::Windows1252, TextEncoding::Iso8859_1] {
            let (text, invalid) = encoding.decode(all.clone());
            assert!(!invalid, "{encoding:?}");
            assert_eq!(text.chars().count(), 256, "{encoding:?}");
            assert_eq!(
                encoding.encode(&text).as_deref(),
                Ok(&all[..]),
                "{encoding:?}"
            );
        }
    }

    /// ISO-8859-1 is Latin-1, not WHATWG's Windows-1252: 0x80 is U+0080,
    /// and the euro sign cannot be written in it.
    #[test]
    fn encoding_iso_8859_1_is_not_windows_1252() {
        assert_eq!(
            TextEncoding::Iso8859_1.decode(vec![0x80]).0,
            "\u{80}",
            "0x80 in ISO-8859-1"
        );
        assert_eq!(TextEncoding::Windows1252.decode(vec![0x80]).0, "€");
        assert!(TextEncoding::Iso8859_1.encode("€").is_err());
    }

    #[test]
    fn encoding_a_bom_is_sniffed_and_kept_as_u_feff() {
        assert_eq!(
            TextEncoding::sniff(b"\xFF\xFEa\0"),
            Some(TextEncoding::Utf16Le)
        );
        assert_eq!(
            TextEncoding::sniff(b"\xFE\xFF\0a"),
            Some(TextEncoding::Utf16Be)
        );
        assert_eq!(
            TextEncoding::sniff(b"\xEF\xBB\xBFa"),
            Some(TextEncoding::Utf8)
        );
        assert_eq!(TextEncoding::sniff(b"caf\xE9"), None);
        assert_eq!(TextEncoding::sniff(b""), None);
        assert_eq!(TextEncoding::sniff(b"\xFF"), None);
        for (encoding, bytes) in [
            (TextEncoding::Utf16Le, b"\xFF\xFEa\0".to_vec()),
            (TextEncoding::Utf16Be, b"\xFE\xFF\0a".to_vec()),
            (TextEncoding::Utf8, b"\xEF\xBB\xBFa".to_vec()),
        ] {
            let (text, invalid) = encoding.decode(bytes.clone());
            assert_eq!(text, "\u{FEFF}a", "{encoding:?}");
            assert!(!invalid);
            assert_eq!(
                encoding.encode(&text).as_deref(),
                Ok(&bytes[..]),
                "{encoding:?}: back"
            );
        }
    }

    /// Bytes that are not valid in the encoding are U+FFFD, and marked; no
    /// input panics.
    #[test]
    fn encoding_invalid_bytes_are_marked_and_never_panic() {
        let cases: [(TextEncoding, &[u8]); 4] = [
            (TextEncoding::Utf8, b"caf\xE9"),
            (TextEncoding::Utf16Le, b"a\0b"), // an odd byte at the end
            (TextEncoding::Utf16Le, b"\x00\xD8a\0"), // a lone surrogate
            (TextEncoding::ShiftJis, b"\x81"),
        ];
        for (encoding, bytes) in cases {
            let (text, invalid) = encoding.decode(bytes.to_vec());
            assert!(invalid, "{encoding:?} {bytes:?}");
            assert!(text.contains('\u{FFFD}'), "{encoding:?} {bytes:?}");
        }
        let noise: Vec<u8> = (0..4096u32).map(|i| (i * 7919 % 251) as u8).collect();
        for encoding in TextEncoding::ALL {
            let (text, _) = encoding.decode(noise.clone());
            let _ = encoding.encode(&text);
            let _ = encoding.decode(Vec::new());
            assert_eq!(encoding.encode("").as_deref(), Ok(&[][..]));
        }
    }

    /// A character the target cannot hold refuses the text, named with its
    /// line and column; nothing is written as `?`.
    #[test]
    fn encoding_a_character_the_target_cannot_hold_is_refused() {
        let text = "cafe\r\nline two\nx → y →";
        for encoding in [
            TextEncoding::Windows1252,
            TextEncoding::Iso8859_1,
            TextEncoding::Iso8859_15,
            TextEncoding::Windows1251,
        ] {
            let refused = encoding.encode(text);
            assert_eq!(
                refused,
                Err(Unrepresentable {
                    ch: '→',
                    line: 3,
                    column: 3
                }),
                "{encoding:?}"
            );
        }
        let refused = TextEncoding::Windows1252
            .encode("a\rb😀")
            .expect_err("an emoji in Windows-1252");
        assert_eq!((refused.line, refused.column), (2, 2));
        assert_eq!(
            refused.describe(TextEncoding::Windows1252),
            "The character \u{201C}😀\u{201D} (U+1F600) on line 2, column 2 cannot be written in Windows-1252."
        );
        assert!(TextEncoding::ShiftJis.encode("Привет €").is_err());
        assert!(TextEncoding::Gbk.encode("😀").is_err());
        // The Unicode encodings hold every character.
        for encoding in [
            TextEncoding::Utf8,
            TextEncoding::Utf16Le,
            TextEncoding::Utf16Be,
        ] {
            assert!(encoding.encode(text).is_ok(), "{encoding:?}");
        }
    }

    /// Review of #455, red first: `encoding_rs`'s Shift_JIS encoder writes
    /// "¥" as 0x5C, "‾" as 0x7E and "−" as 81 7C, which read back as "\",
    /// "~" and "－". A save that would change a character is refused at it,
    /// as one the encoding cannot hold is, in every encoding.
    #[test]
    fn encoding_a_character_written_as_another_is_refused() {
        for (text, ch, column) in [("¥100", '¥', 1), ("a‾", '‾', 2), ("1 − 2", '−', 3)] {
            assert_eq!(
                TextEncoding::ShiftJis.encode(text),
                Err(Unrepresentable {
                    ch,
                    line: 1,
                    column
                }),
                "{text:?} in Shift-JIS"
            );
        }
        // What every encoding writes reads back as the same text.
        let probe: String = (0x20u32..0x3000)
            .chain(0xFF00..0xFFF0)
            .filter_map(char::from_u32)
            .collect();
        for encoding in TextEncoding::ALL {
            for ch in probe.chars() {
                let one = ch.to_string();
                if let Ok(bytes) = encoding.encode(&one) {
                    assert_eq!(
                        encoding.decode(bytes.into_owned()).0,
                        one,
                        "{encoding:?}: U+{:04X} was written as another character",
                        u32::from(ch)
                    );
                }
            }
        }
    }

    /// Review of #455, the limits the page states: a duplicate mapping of
    /// Shift-JIS or GBK reads as its character and is written back as that
    /// character's canonical bytes (the text is the same, a few bytes are
    /// not); GBK reads GB18030's four-byte sequences, and a save refuses
    /// their characters, naming them.
    #[test]
    fn encoding_duplicate_mappings_keep_the_text_not_the_bytes() {
        for (encoding, bytes, text, canonical) in [
            (
                TextEncoding::ShiftJis,
                &b"\x87\x90"[..],
                "≒",
                &b"\x81\xE0"[..],
            ),
            (TextEncoding::Gbk, &b"\xA2\xE3"[..], "€", &b"\x80"[..]),
        ] {
            let (read, invalid) = encoding.decode(bytes.to_vec());
            assert_eq!((read.as_str(), invalid), (text, false), "{encoding:?}");
            assert_eq!(
                encoding.encode(&read).as_deref(),
                Ok(canonical),
                "{encoding:?}"
            );
        }
        let (read, invalid) = TextEncoding::Gbk.decode(b"a\x81\x30\x81\x30".to_vec());
        assert_eq!((read.as_str(), invalid), ("a\u{80}", false));
        assert_eq!(
            TextEncoding::Gbk.encode(&read),
            Err(Unrepresentable {
                ch: '\u{80}',
                line: 1,
                column: 2
            })
        );
    }

    /// Review of #455: a format character (Unicode category Cf, such as
    /// the right-to-left override U+202E) is not quoted in the refusal,
    /// where it would reorder the dialog's text: only its code point is.
    #[test]
    fn encoding_a_format_character_is_named_by_its_code_point_only() {
        for ch in ['\u{202E}', '\u{200B}', '\u{2066}', '\u{FEFF}', '\u{AD}'] {
            let refused = Unrepresentable {
                ch,
                line: 1,
                column: 1,
            }
            .describe(TextEncoding::Iso8859_1);
            assert!(!refused.contains(ch), "U+{:04X} was quoted", u32::from(ch));
            assert!(
                refused.starts_with(&format!("The character (U+{:04X})", u32::from(ch))),
                "{refused}"
            );
        }
    }

    /// The session's names: every encoding's comes back; one it does not
    /// know, or a malformed one, is `None`.
    #[test]
    fn encoding_session_ids_round_trip_and_unknown_ones_are_none() {
        for encoding in TextEncoding::ALL {
            assert_eq!(TextEncoding::from_id(encoding.id()), Some(encoding));
            assert_eq!(
                TextEncoding::from_id(&encoding.id().to_uppercase()),
                Some(encoding)
            );
        }
        for bad in [
            "",
            "utf-7",
            "latin1",
            "utf-8\0",
            "ütf-8",
            &"x".repeat(10_000),
        ] {
            assert_eq!(TextEncoding::from_id(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn encoding_save_items_offer_utf8_with_and_without_a_bom() {
        let items = SaveEncoding::all();
        let labels: Vec<&str> = items.iter().map(|i| i.label()).collect();
        assert_eq!(
            labels,
            [
                "UTF-8",
                "UTF-8 with BOM",
                "UTF-16 LE",
                "UTF-16 BE",
                "Windows-1252",
                "ISO-8859-1",
                "ISO-8859-15",
                "Windows-1250",
                "Windows-1251",
                "Shift-JIS",
                "GBK"
            ]
        );
        for item in items {
            let unicode16 = matches!(item.encoding, TextEncoding::Utf16Le | TextEncoding::Utf16Be);
            if unicode16 {
                assert!(item.bom, "{item:?}: UTF-16 is written with a BOM");
            } else if item.encoding != TextEncoding::Utf8 {
                assert!(!item.bom, "{item:?}");
            }
        }
    }

    #[test]
    fn encoding_labels_are_unique_and_only_unicode_has_a_bom() {
        let labels: std::collections::HashSet<_> =
            TextEncoding::ALL.iter().map(|e| e.label()).collect();
        assert_eq!(labels.len(), TextEncoding::ALL.len());
        for encoding in TextEncoding::ALL {
            assert!(encoding.invalid_label().starts_with(encoding.label()));
            assert_eq!(
                encoding.has_bom(),
                matches!(
                    encoding,
                    TextEncoding::Utf8 | TextEncoding::Utf16Le | TextEncoding::Utf16Be
                )
            );
        }
    }
}
