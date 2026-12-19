//! The view zoom (T0219): a percentage on top of the saved font size.
//!
//! Notepad's steps: 10 % apart, between 10 % and 500 %. FLTK draws whole
//! font sizes, so a step is taken only when the zoomed size it gives is a
//! whole size in `FONT_SIZE_RANGE` (6 to 96) and differs from the current
//! one: a step that would draw the same size is skipped, a step past the
//! range is the limit. At the default 16 that is 40 % (6) to 500 % (80).
//! The zoom is not saved: the settings keep the font size the user chose.

use super::settings::FONT_SIZE_RANGE;

/// 100 %: the saved font size as it is.
pub const ZOOM_DEFAULT: u32 = 100;
/// The percent between two zoom steps.
pub const ZOOM_STEP: u32 = 10;
/// The smallest zoom, whatever the font size.
pub const ZOOM_MIN: u32 = 10;
/// The largest zoom, whatever the font size.
pub const ZOOM_MAX: u32 = 500;

/// The font size `base` at `percent`, rounded to the nearest whole size,
/// before it is clamped.
fn raw_size(base: i32, percent: u32) -> i64 {
    (i64::from(base) * i64::from(percent) + 50).div_euclid(100)
}

fn in_range(size: i64) -> bool {
    (i64::from(*FONT_SIZE_RANGE.start())..=i64::from(*FONT_SIZE_RANGE.end())).contains(&size)
}

/// The font size the editor draws: `base` at `percent`, rounded, and kept
/// in `FONT_SIZE_RANGE` (a base changed while zoomed can leave a percent
/// past the range; the size then stops at its end).
pub fn zoomed_size(base: i32, percent: u32) -> i32 {
    let lo = i64::from(*FONT_SIZE_RANGE.start());
    let hi = i64::from(*FONT_SIZE_RANGE.end());
    raw_size(base, percent).clamp(lo, hi) as i32
}

/// The next step from `percent` in the direction `up`, or `percent` itself
/// at the limit: the first 10 % step that draws a different whole size, in
/// range.
fn step(base: i32, percent: u32, up: bool) -> u32 {
    let current = zoomed_size(base, percent);
    let mut p = percent;
    loop {
        p = if up {
            p.saturating_add(ZOOM_STEP)
        } else {
            p.saturating_sub(ZOOM_STEP)
        };
        if !(ZOOM_MIN..=ZOOM_MAX).contains(&p) {
            return percent;
        }
        let size = raw_size(base, p);
        if !in_range(size) {
            // Past the range in the direction asked: the limit. Outside
            // it the other way (a base changed while zoomed): keep going.
            let past_the_end = if up {
                size > i64::from(*FONT_SIZE_RANGE.end())
            } else {
                size < i64::from(*FONT_SIZE_RANGE.start())
            };
            if past_the_end {
                return percent;
            }
            continue;
        }
        if size as i32 != current {
            return p;
        }
    }
}

/// Ctrl + wheel up, Ctrl+=: one step bigger, or `percent` at the limit.
pub fn zoom_in(base: i32, percent: u32) -> u32 {
    step(base, percent, true)
}

/// Ctrl + wheel down, Ctrl+-: one step smaller, or `percent` at the limit.
pub fn zoom_out(base: i32, percent: u32) -> u32 {
    step(base, percent, false)
}

/// A View → Zoom action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomStep {
    /// Ctrl + wheel up, Ctrl+=.
    In,
    /// Ctrl + wheel down, Ctrl+-.
    Out,
    /// Ctrl+0: back to 100 %.
    Reset,
}

impl ZoomStep {
    /// The zoom after this step from `percent`, at the font size `base`.
    pub fn apply(self, base: i32, percent: u32) -> u32 {
        match self {
            ZoomStep::In => zoom_in(base, percent),
            ZoomStep::Out => zoom_out(base, percent),
            ZoomStep::Reset => ZOOM_DEFAULT,
        }
    }
}

/// The status bar's text for `percent`: "100%".
pub fn zoom_label(percent: u32) -> String {
    format!("{percent}%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_default_is_the_saved_size() {
        for base in 6..=96 {
            assert_eq!(zoomed_size(base, ZOOM_DEFAULT), base);
        }
    }

    #[test]
    fn zoom_in_and_out_go_by_ten_percent_at_the_default_size() {
        assert_eq!(zoom_in(16, 100), 110);
        assert_eq!(zoomed_size(16, 110), 18);
        assert_eq!(zoom_out(16, 100), 90);
        assert_eq!(zoomed_size(16, 90), 14);
        assert_eq!(zoom_out(16, zoom_in(16, 100)), 100);
    }

    #[test]
    fn zoom_limits_at_the_default_size() {
        let mut p = 100;
        for _ in 0..100 {
            p = zoom_in(16, p);
        }
        assert_eq!(p, ZOOM_MAX);
        assert_eq!(zoomed_size(16, p), 80);
        assert_eq!(zoom_in(16, p), p, "past the limit stays");
        for _ in 0..100 {
            p = zoom_out(16, p);
        }
        assert_eq!(p, 40);
        assert_eq!(zoomed_size(16, p), 6);
        assert_eq!(zoom_out(16, p), p, "past the limit stays");
    }

    /// Every step changes the drawn size, and never leaves 6..=96.
    #[test]
    fn zoom_every_step_changes_the_size_in_range() {
        for base in 6..=96 {
            for up in [true, false] {
                let mut p = ZOOM_DEFAULT;
                loop {
                    let next = step(base, p, up);
                    if next == p {
                        break;
                    }
                    assert_ne!(zoomed_size(base, next), zoomed_size(base, p));
                    assert!(in_range(raw_size(base, next)), "{base} at {next}%");
                    assert!((ZOOM_MIN..=ZOOM_MAX).contains(&next));
                    assert_eq!(next % ZOOM_STEP, 0);
                    p = next;
                }
            }
        }
    }

    /// A small base skips the steps that draw the same size.
    #[test]
    fn zoom_skips_steps_with_the_same_size() {
        assert_eq!(zoomed_size(8, 120), 10);
        assert_eq!(zoomed_size(8, 130), 10);
        assert_eq!(zoom_in(8, 120), 140);
    }

    #[test]
    fn zoom_largest_and_smallest_bases() {
        assert_eq!(zoom_in(96, 100), 100, "96 cannot grow");
        assert_eq!(zoom_out(6, 100), 100, "6 cannot shrink");
        assert_eq!(zoom_out(96, 100), 90);
        assert_eq!(zoom_in(6, 100), 110);
    }

    /// The base changed while zoomed (Format → Font Size): the size stays
    /// in range, and zooming out comes back.
    #[test]
    fn zoom_after_the_base_grew_stays_in_range() {
        assert_eq!(zoomed_size(96, 500), 96);
        assert_eq!(zoom_in(96, 500), 500);
        assert!(zoom_out(96, 500) < 500);
    }

    #[test]
    fn zoom_reset_goes_back_to_100() {
        let p = ZoomStep::In.apply(16, ZoomStep::In.apply(16, 100));
        assert_eq!(p, 120);
        assert_eq!(ZoomStep::Reset.apply(16, p), ZOOM_DEFAULT);
        assert_eq!(ZoomStep::Out.apply(16, p), 110);
    }

    #[test]
    fn zoom_label_is_a_percent() {
        assert_eq!(zoom_label(100), "100%");
        assert_eq!(zoom_label(40), "40%");
        assert_eq!(zoom_label(500), "500%");
    }
}
