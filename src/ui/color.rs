//! The one color-math API for theme derivation.
//!
//! Every themed widget (tab bar, dialogs, menus, panels, title bars) derives
//! its shades from the syntax-theme background through [`ThemeRgb`]'s
//! `darken` / `lighten` / `blend`, so there is a single rounding rule and a
//! single place to change it.

use fltk::enums::Color;

/// An 8-bit-per-channel RGB color used for theme derivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ThemeRgb {
    pub const WHITE: Self = Self::new(255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn from_tuple(rgb: (u8, u8, u8)) -> Self {
        Self::new(rgb.0, rgb.1, rgb.2)
    }

    pub const fn to_tuple(self) -> (u8, u8, u8) {
        (self.r, self.g, self.b)
    }

    pub fn from_fltk(color: Color) -> Self {
        Self::from_tuple(color.to_rgb())
    }

    pub fn to_fltk(self) -> Color {
        fltk_rgb(self.r, self.g, self.b)
    }

    /// Calculate brightness (0-255)
    pub fn brightness(&self) -> u8 {
        ((self.r as u32 + self.g as u32 + self.b as u32) / 3) as u8
    }

    /// Darken color by a factor (0.0 = black, 1.0 = unchanged)
    pub fn darken(&self, factor: f32) -> Self {
        Self {
            r: (self.r as f32 * factor) as u8,
            g: (self.g as f32 * factor) as u8,
            b: (self.b as f32 * factor) as u8,
        }
    }

    /// Lighten color towards white by a factor (0.0 = unchanged, 1.0 = white)
    pub fn lighten(&self, factor: f32) -> Self {
        let up = |c: u8| c.saturating_add(((255 - c) as f32 * factor) as u8);
        Self {
            r: up(self.r),
            g: up(self.g),
            b: up(self.b),
        }
    }

    /// Blend towards another color (0.0 = self, 1.0 = other)
    pub fn blend(&self, other: &Self, factor: f32) -> Self {
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * factor) as u8;
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
        }
    }
}

/// The FLTK color for an sRGB triple. Use this instead of
/// `Color::from_rgb` everywhere (T0098).
///
/// FLTK packs an RGB color as `0xRRGGBB00` and reads `0x00000000` as palette
/// index 0, `FL_FOREGROUND_COLOR`, which FerrisPad sets light in dark mode:
/// `Color::from_rgb(0, 0, 0)` therefore drew pure black as light gray. Black
/// is returned as `Color::Black` (`FL_BLACK`, index 56) instead; every other
/// color keeps its RGB encoding.
pub const fn fltk_rgb(r: u8, g: u8, b: u8) -> Color {
    if r == 0 && g == 0 && b == 0 {
        Color::Black
    } else {
        Color::from_rgb(r, g, b)
    }
}

/// `base` stepped away from `bg` until it reaches `min` WCAG contrast on it:
/// lighter first when `lighter` (toward white), darker otherwise (scaled
/// toward black, which keeps the hue), and the other way when that direction
/// cannot get there. One rule for every "readable on this background" color
/// (list selection, input borders).
pub fn push_to_contrast(base: ThemeRgb, bg: ThemeRgb, min: f64, lighter: bool) -> ThemeRgb {
    let rgb = |c: ThemeRgb| (c.r, c.g, c.b);
    let reaches = |c: ThemeRgb| wcag_contrast(rgb(c), rgb(bg)) >= min;
    let search = |up: bool| {
        let mut c = base;
        for _ in 0..120 {
            if reaches(c) {
                return Some(c);
            }
            c = if up { c.lighten(0.06) } else { c.darken(0.94) };
        }
        reaches(c).then_some(c)
    };
    search(lighter)
        .or_else(|| search(!lighter))
        .unwrap_or(if lighter {
            ThemeRgb::WHITE
        } else {
            ThemeRgb::new(0, 0, 0)
        })
}

/// The color nearest `base`, in its own hue, that reaches `min` WCAG contrast
/// on `bg` (T0181): `base` itself when it already does, otherwise `base`
/// mixed toward white on a background where white reads better than black,
/// toward black otherwise (the other way when that one cannot get there).
/// The mix is found by bisection and rounded once, so the hue is kept;
/// [`push_to_contrast`]'s fixed, truncated steps overshoot and turn a
/// saturated color's hue near white. White or black, whichever reads
/// better, when neither direction reaches `min`.
pub fn nearest_with_contrast(base: ThemeRgb, bg: ThemeRgb, min: f64) -> ThemeRgb {
    let bg_t = bg.to_tuple();
    let reaches = |c: ThemeRgb| wcag_contrast(c.to_tuple(), bg_t) >= min;
    if reaches(base) {
        return base;
    }
    let black = ThemeRgb::new(0, 0, 0);
    let mix = |toward: ThemeRgb, t: f64| {
        let ch = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
        ThemeRgb::new(
            ch(base.r, toward.r),
            ch(base.g, toward.g),
            ch(base.b, toward.b),
        )
    };
    // Moving toward `toward`, the colors that reach `min` are one interval
    // ending at t = 1: bisect for its start.
    let search = |toward: ThemeRgb| {
        if !reaches(mix(toward, 1.0)) {
            return None;
        }
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if reaches(mix(toward, mid)) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(mix(toward, hi))
    };
    let white_reads_better =
        wcag_contrast(ThemeRgb::WHITE.to_tuple(), bg_t) >= wcag_contrast(black.to_tuple(), bg_t);
    let (first, second) = if white_reads_better {
        (ThemeRgb::WHITE, black)
    } else {
        (black, ThemeRgb::WHITE)
    };
    search(first).or_else(|| search(second)).unwrap_or(first)
}

/// A fill for white text: `fill` itself when white already reaches `min` on
/// it, otherwise the lightest darkening of it (scaled toward black, which
/// keeps the hue) on which white does, found by bisection. White text keeps
/// its established look; only a fill too light for it gets a deeper tone
/// (T0179, the user's rule).
pub fn fill_under_white(fill: ThemeRgb, min: f64) -> ThemeRgb {
    let reads = |c: ThemeRgb| wcag_contrast((c.r, c.g, c.b), (255, 255, 255)) >= min;
    if reads(fill) {
        return fill;
    }
    // `lo` reads (black does), `hi` does not.
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if reads(fill.darken(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    fill.darken(lo)
}

/// The smallest shift of `bg` that reaches `min` WCAG contrast against `bg`
/// itself: lightened toward white when `lighter`, otherwise darkened (scaled
/// toward black, which keeps the hue). Unlike [`push_to_contrast`], whose
/// fixed steps overshoot, the shift is found by bisection, so a *soft* band
/// lands on its target (T0104). Falls back to white or black when even the
/// full shift stays below `min`.
pub fn shift_to_contrast(bg: ThemeRgb, min: f64, lighter: bool) -> ThemeRgb {
    let rgb = |c: ThemeRgb| (c.r, c.g, c.b);
    let at = |f: f32| {
        if lighter {
            bg.lighten(f)
        } else {
            bg.darken(1.0 - f)
        }
    };
    let reaches = |f: f32| wcag_contrast(rgb(at(f)), rgb(bg)) >= min;
    if !reaches(1.0) {
        return at(1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if reaches(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    at(hi)
}

/// WCAG 2 relative luminance of an sRGB color, from 0.0 (black) to 1.0
/// (white).
pub fn wcag_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let ch = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

/// WCAG 2 contrast ratio between two colors, from 1.0 (same luminance) to
/// 21.0 (black on white). Symmetric in its arguments.
pub fn wcag_contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let (la, lb) = (wcag_luminance(a), wcag_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Theme backgrounds for contrast tests: every built-in syntax theme plus a
/// sweep of grays and tinted colors, standing in for custom themes (T0097;
/// shared with the panels since T0104).
#[cfg(test)]
pub(crate) fn theme_test_backgrounds() -> Vec<(String, (u8, u8, u8))> {
    use crate::app::domain::settings::SyntaxTheme;
    let mut bgs: Vec<(String, (u8, u8, u8))> = SyntaxTheme::all()
        .iter()
        .map(|t| (format!("{t:?}"), t.background()))
        .collect();
    for v in (0..=255u8).step_by(15) {
        bgs.push((format!("gray {v}"), (v, v, v)));
        bgs.push((format!("blue-ish {v}"), (v / 2, v / 2, v)));
        bgs.push((format!("warm {v}"), (v, v.saturating_sub(20), v / 2)));
    }
    bgs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0098: FLTK packs RGB as 0xRRGGBB00 and reads 0x00000000 as palette
    /// index 0, `FL_FOREGROUND_COLOR`, which the dark theme sets light: pure
    /// black must never become that.
    #[test]
    fn fltk_rgb_black_is_not_the_foreground_index() {
        let black = fltk_rgb(0, 0, 0);
        assert_ne!(
            black.bits(),
            0,
            "black packed as palette index 0 (foreground)"
        );
        assert_eq!(black, Color::Black);
        assert_eq!(ThemeRgb::new(0, 0, 0).to_fltk(), Color::Black);
        // Every other color keeps its plain RGB encoding.
        assert_eq!(fltk_rgb(0, 0, 1), Color::from_rgb(0, 0, 1));
        assert_eq!(fltk_rgb(255, 255, 255), Color::from_rgb(255, 255, 255));
        assert_eq!(fltk_rgb(43, 48, 59).to_rgb(), (43, 48, 59));
    }

    /// Every RGB → FLTK color conversion goes through [`fltk_rgb`]: a direct
    /// `Color::from_rgb` anywhere else could encode black as the foreground.
    #[test]
    fn no_direct_color_from_rgb_outside_fltk_rgb() {
        fn walk(dir: &std::path::Path, hits: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, hits);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("ui/color.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for (n, line) in text.lines().enumerate() {
                        if line.contains("Color::from_rgb(") {
                            hits.push(format!("{}:{}", path.display(), n + 1));
                        }
                    }
                }
            }
        }
        let mut hits = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut hits,
        );
        assert!(
            hits.is_empty(),
            "use ui::color::fltk_rgb:\n{}",
            hits.join("\n")
        );
    }

    #[test]
    fn wcag_contrast_extremes_and_symmetry() {
        let (black, white) = ((0, 0, 0), (255, 255, 255));
        assert!((wcag_contrast(black, white) - 21.0).abs() < 1e-9);
        assert!((wcag_contrast(white, black) - 21.0).abs() < 1e-9);
        assert!((wcag_contrast((10, 20, 30), (10, 20, 30)) - 1.0).abs() < 1e-9);
        assert_eq!(wcag_luminance(black), 0.0);
        assert!((wcag_luminance(white) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn shift_to_contrast_lands_on_its_target() {
        for (bg, lighter) in [
            (ThemeRgb::new(43, 48, 59), true),
            (ThemeRgb::new(0, 0, 0), true),
            (ThemeRgb::new(239, 241, 245), false),
            (ThemeRgb::WHITE, false),
        ] {
            let c = shift_to_contrast(bg, 1.5, lighter);
            let ratio = wcag_contrast((c.r, c.g, c.b), (bg.r, bg.g, bg.b));
            assert!((1.5..1.53).contains(&ratio), "{bg:?} -> {c:?} = {ratio:.3}");
            assert_eq!(lighter, c.brightness() > bg.brightness(), "{bg:?} -> {c:?}");
        }
        // Out of reach: white cannot get lighter, so the full shift is returned.
        assert_eq!(
            shift_to_contrast(ThemeRgb::WHITE, 1.5, true),
            ThemeRgb::WHITE
        );
    }

    #[test]
    fn darken_scales_and_truncates_each_channel() {
        let c = ThemeRgb::new(200, 101, 0);
        assert_eq!(c.darken(0.5), ThemeRgb::new(100, 50, 0));
        assert_eq!(c.darken(1.0), c);
        assert_eq!(c.darken(0.0), ThemeRgb::new(0, 0, 0));
    }

    #[test]
    fn lighten_moves_toward_white_without_overflow() {
        let c = ThemeRgb::new(55, 155, 255);
        assert_eq!(c.lighten(0.5), ThemeRgb::new(155, 205, 255));
        assert_eq!(c.lighten(1.0), ThemeRgb::WHITE);
        assert_eq!(c.lighten(0.0), c);
        // Out-of-range factors must not panic on u8 overflow.
        assert_eq!(c.lighten(2.0), ThemeRgb::WHITE);
    }

    #[test]
    fn blend_interpolates_in_both_directions() {
        let a = ThemeRgb::new(0, 100, 200);
        let b = ThemeRgb::new(100, 100, 0);
        assert_eq!(a.blend(&b, 0.5), ThemeRgb::new(50, 100, 100));
        assert_eq!(a.blend(&b, 0.0), a);
        assert_eq!(a.blend(&b, 1.0), b);
    }

    #[test]
    fn fltk_round_trip_and_brightness() {
        let c = ThemeRgb::new(12, 34, 56);
        assert_eq!(ThemeRgb::from_fltk(c.to_fltk()), c);
        assert_eq!(ThemeRgb::from_tuple(c.to_tuple()), c);
        assert_eq!(c.brightness(), 34);
    }

    /// T0181: `nearest_with_contrast` moves a color only as far as it must.
    /// For every 256-color sample it moves on the test backgrounds, the mix
    /// a little short of the result (2% of the way less) stays below the
    /// minimum, so the result is the nearest one, not merely one that reads.
    #[test]
    fn nearest_with_contrast_moves_no_further_than_needed() {
        const MIN: f64 = 4.5;
        // The 6x6x6 cube and the gray ramp, as the terminal's palette has them.
        let mut samples: Vec<ThemeRgb> = Vec::new();
        for i in 0..216u16 {
            let level = |v: u16| (v * 51) as u8;
            samples.push(ThemeRgb::new(level(i / 36), level(i / 6 % 6), level(i % 6)));
        }
        for i in 0..24u8 {
            let g = 8 + i * 10;
            samples.push(ThemeRgb::new(g, g, g));
        }
        let mut moved = 0;
        let mut failures = Vec::new();
        for (name, bg) in theme_test_backgrounds() {
            let bg_c = ThemeRgb::from_tuple(bg);
            for &base in &samples {
                let got = nearest_with_contrast(base, bg_c, MIN);
                if got == base {
                    continue;
                }
                // The direction it moved, and how far along it (from the
                // channel with the longest way to go, so rounding is small).
                let toward = if got.r >= base.r && got.g >= base.g && got.b >= base.b {
                    ThemeRgb::WHITE
                } else {
                    ThemeRgb::new(0, 0, 0)
                };
                let span = |b: u8, t: u8| t as f64 - b as f64;
                let pairs = [
                    (base.r, got.r, toward.r),
                    (base.g, got.g, toward.g),
                    (base.b, got.b, toward.b),
                ];
                let &(b0, g0, t0) = pairs
                    .iter()
                    .max_by(|x, y| span(x.0, x.2).abs().total_cmp(&span(y.0, y.2).abs()))
                    .unwrap();
                if span(b0, t0).abs() < 60.0 {
                    continue;
                }
                let t = (g0 as f64 - b0 as f64) / span(b0, t0);
                if t < 0.02 {
                    continue;
                }
                let short = t - 0.02;
                let ch = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * short).round() as u8;
                let less = ThemeRgb::new(
                    ch(base.r, toward.r),
                    ch(base.g, toward.g),
                    ch(base.b, toward.b),
                );
                moved += 1;
                let ratio = wcag_contrast(less.to_tuple(), bg);
                if ratio >= MIN {
                    failures.push(format!(
                        "{name}: {base:?} moved to {got:?}, but {less:?} already reads ({ratio:.2}:1)"
                    ));
                }
            }
        }
        assert!(moved > 1000, "only {moved} samples were moved");
        assert!(
            failures.is_empty(),
            "{} moved colors overshoot:\n{}",
            failures.len(),
            failures
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}
