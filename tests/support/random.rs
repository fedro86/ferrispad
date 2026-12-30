//! The random numbers and lines of the random UI tests (T0226, T0235).

/// What a line is made of. Runs of signs come before, between and after the
/// letters by chance.
const PARTS: &[&str] = &[
    "abc",
    "Wx",
    "12",
    "3.5",
    "1.",
    "//",
    "#",
    "(",
    ")",
    "[",
    "]",
    "-",
    ",",
    "\"",
    ":",
    "!",
    "…",
    "\u{2014}",
    "\t",
    "אבג",
    "דה",
    "מַר",
    "مرح",
    "با",
    "لا",
    "الله",
    "مُحَمَّد",
    "ـمـ",
    "،",
    "؟",
    "سلام",
    "پژ",
    "۱۲",
    "٣٤",
    "日本",
    "Ελ",
    "é",
    "e\u{301}",
    "ﺍﻟ",
    "──",
    "😀",
    "👍🏽",
    "🇮🇹",
    "👨\u{200d}👩\u{200d}👧",
    "\u{200c}",
    "\u{200d}",
    "\u{200e}",
    "\u{200f}",
    "\u{202b}",
    "\u{202e}",
    "\u{202c}",
    "\u{2067}",
    "\u{2069}",
    "\u{202a}",
    "\u{202d}",
    "\u{2066}",
    "\u{2068}",
    "\u{61c}",
];

/// Xorshift: the same numbers everywhere.
pub struct Random(u64);

impl Random {
    /// `seed` is not 0.
    pub fn new(seed: u64) -> Self {
        Self(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed))
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    /// A line that mixes scripts, digits, signs, tabs and bidi controls.
    pub fn line(&mut self) -> String {
        let mut line = String::new();
        // One line in four has a few long runs, in which a click is found by
        // halving: only the parts from the Hebrew ones to the Persian ones.
        let place = |part| PARTS.iter().position(|p| *p == part).unwrap();
        let (first, last) = (place("אבג"), place("پژ"));
        let parts = match self.below(4) {
            0 => &PARTS[first..=last],
            _ => PARTS,
        };
        for _ in 0..2 + self.below(24) {
            line.push_str(parts[self.below(parts.len())]);
            if self.below(2) == 0 {
                line.push(' ');
            }
        }
        line
    }
}
