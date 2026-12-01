//! Rounded boxes whose corners are drawn pixel by pixel (T0157).
//!
//! A rounded box is crisp rectangles for its straight parts and a quarter
//! disc at each corner. Cairo (Linux) and Quartz (macOS) fill FLTK's pies
//! on the same pixels as `draw_rectf`, anti-aliased, so there the corners
//! are pies. FLTK's Windows driver fills a pie with GDI+ on a box one device
//! pixel wider and taller than the one it is given
//! (`Fl_Scalable_Graphics_Driver::pie`), with pixel centres on integers:
//! the circle is too large and half a pixel off. T0153 clipped it to the
//! shape's box, but what is left inside is the flat part of that larger
//! circle, so the corners look nearly square. FLTK takes whole pixels, and
//! no whole-pixel box fixes it: a circle of the right size is always half a
//! pixel off, one in the right place half a pixel too small.
//!
//! So on Windows each corner pixel gets the colour its coverage calls for:
//! the share of the pixel inside the quarter disc (`corner_coverage`),
//! blended from the colour under the shape to the shape's. The box is
//! drawn in device pixels, so the corners are as smooth at 150 % as at
//! 100 %.

use fltk::{draw, enums::Color};

use super::color::fltk_rgb;

/// Whether FLTK's pies overhang their box on this platform: true on
/// Windows (GDI+), false with Cairo and Quartz.
const PIE_OVERHANGS: bool = cfg!(target_os = "windows");

/// Coverage at or above this draws the shape's own colour.
const FULL: f64 = 1.0 - 1.0 / 512.0;
/// Coverage below this draws nothing: the colour under the shape stays.
const EMPTY: f64 = 1.0 / 512.0;

/// The share of the corner pixel `(i, j)` that a quarter disc of radius
/// `radius` covers. `i` counts columns and `j` rows from the box's outer
/// edges, both from 0. The disc's centre is `radius` px in from each edge.
pub fn corner_coverage(radius: f64, i: u32, j: u32) -> f64 {
    if radius <= 0.0 {
        return 1.0;
    }
    // Distances from the centre, towards the outer edges.
    let (i, j) = (f64::from(i), f64::from(j));
    let u0 = (radius - i - 1.0).max(0.0);
    let u1 = (radius - i).max(0.0);
    let v0 = (radius - j - 1.0).max(0.0);
    let v1 = (radius - j).max(0.0);
    // The part of the pixel beyond the centre in both directions, and how
    // much of that part the disc covers. The rest of the pixel is inside
    // the shape's straight parts.
    let quadrant = (u1 - u0) * (v1 - v0);
    let inside = quarter_disc_area(radius, u1, v1)
        - quarter_disc_area(radius, u0, v1)
        - quarter_disc_area(radius, u1, v0)
        + quarter_disc_area(radius, u0, v0);
    (1.0 - (quadrant - inside)).clamp(0.0, 1.0)
}

/// The area of `{0 <= u <= a, 0 <= v <= b, u² + v² <= r²}`.
fn quarter_disc_area(r: f64, a: f64, b: f64) -> f64 {
    let (a, b) = (a.clamp(0.0, r), b.clamp(0.0, r));
    if a * a + b * b <= r * r {
        return a * b;
    }
    // ∫₀ᵗ √(r² − u²) du
    let under_arc = |t: f64| (t * (r * r - t * t).max(0.0).sqrt() + r * r * (t / r).asin()) / 2.0;
    // Where the arc is `b` high: up to there the region is a rectangle.
    let ab = (r * r - b * b).max(0.0).sqrt();
    ab * b + under_arc(a) - under_arc(ab)
}

/// One filled rectangle of a rounded box, relative to the box's top-left
/// corner, with the share of the shape's colour it gets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub coverage: f64,
}

/// The rectangles that paint a `w` × `h` box with corners of `radius`: the
/// two top corners, or all four with `round_bottom`. The radius is cut to
/// what the box can hold. Every fill lies inside the box, and no two
/// overlap. Pixels the shape does not reach get no fill.
pub fn rounded_box_fills(w: i32, h: i32, radius: f64, round_bottom: bool) -> Vec<Fill> {
    let mut fills = Vec::new();
    if w <= 0 || h <= 0 {
        return fills;
    }
    let rows_for_corners = if round_bottom { h / 2 } else { h };
    let r = radius
        .min(f64::from(w / 2))
        .min(f64::from(rows_for_corners));
    if r.is_nan() || r <= 0.0 {
        fills.push(Fill {
            x: 0,
            y: 0,
            w,
            h,
            coverage: 1.0,
        });
        return fills;
    }
    // The corner squares are `k` px a side; 2k <= w, and 2k <= h (k <= h
    // for a box with square bottom corners).
    let k = r.ceil() as i32;
    let mut push = |x: i32, y: i32, fw: i32, fh: i32, coverage: f64| {
        if fw > 0 && fh > 0 {
            fills.push(Fill {
                x,
                y,
                w: fw,
                h: fh,
                coverage,
            });
        }
    };

    // The straight parts: the bands between the corner squares, and the
    // middle at full width.
    push(k, 0, w - 2 * k, k, 1.0);
    if round_bottom {
        push(0, k, w, h - 2 * k, 1.0);
        push(k, h - k, w - 2 * k, k, 1.0);
    } else {
        push(0, k, w, h - k, 1.0);
    }

    // The corners, row by row from the outer edge: the partly covered
    // pixels one by one, then the fully covered rest of the row as one
    // rectangle (coverage grows towards the centre).
    for j in 0..k {
        let mut full_from = k;
        for i in 0..k {
            let c = corner_coverage(r, i as u32, j as u32);
            if c >= FULL {
                full_from = i;
                break;
            }
            if c >= EMPTY {
                push(i, j, 1, 1, c);
                push(w - 1 - i, j, 1, 1, c);
                if round_bottom {
                    push(i, h - 1 - j, 1, 1, c);
                    push(w - 1 - i, h - 1 - j, 1, 1, c);
                }
            }
        }
        let run = k - full_from;
        push(full_from, j, run, 1, 1.0);
        push(w - k, j, run, 1, 1.0);
        if round_bottom {
            push(full_from, h - 1 - j, run, 1, 1.0);
            push(w - k, h - 1 - j, run, 1, 1.0);
        }
    }
    fills
}

/// `under` moved towards `over` by `coverage` (0 → `under`, 1 → `over`).
pub fn blend(under: (u8, u8, u8), over: (u8, u8, u8), coverage: f64) -> (u8, u8, u8) {
    let c = coverage.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * c).round() as u8;
    (
        mix(under.0, over.0),
        mix(under.1, over.1),
        mix(under.2, over.2),
    )
}

/// A coordinate in device pixels at `scale`, as FLTK maps it
/// (`Fl_Scalable_Graphics_Driver::floor`), so a box drawn in device pixels
/// lands where FLTK puts the same box drawn at `scale`.
pub fn device_px(v: i32, scale: f32) -> i32 {
    if scale == 1.0 {
        return v;
    }
    let d = (v.unsigned_abs() as f32 * scale + 0.001) as i32;
    if v >= 0 { d } else { -d }
}

/// Run `draw` with drawing clipped to the box `x, y, w, h` (T0153), so no
/// pixel of a shape falls outside its box, on any platform.
fn clipped_to(x: i32, y: i32, w: i32, h: i32, draw: impl FnOnce()) {
    draw::push_clip(x, y, w, h);
    draw();
    draw::pop_clip();
}

/// A rounded box in FLTK's coordinates: its corners have radius `r`, the
/// two top ones, or all four with `round_bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundedBox {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub r: i32,
    pub round_bottom: bool,
}

/// Fill `b` in `color`. `under` is the colour beneath the box, which the
/// corners blend from where they draw pixel by pixel.
pub fn draw_rounded_box(b: RoundedBox, color: Color, under: Color) {
    clipped_to(b.x, b.y, b.w, b.h, || {
        if PIE_OVERHANGS {
            draw_with_coverage(b, color, under);
        } else {
            draw_with_pies(b, color);
        }
    });
}

/// Cairo and Quartz: rectangles and anti-aliased pies, which fit their box.
fn draw_with_pies(b: RoundedBox, color: Color) {
    let RoundedBox {
        x,
        y,
        w,
        h,
        r,
        round_bottom,
    } = b;
    draw::set_draw_color(color);
    if round_bottom {
        draw::draw_rectf(x + r, y, w - 2 * r, h);
        draw::draw_rectf(x, y + r, r, h - 2 * r);
        draw::draw_rectf(x + w - r, y + r, r, h - 2 * r);
        draw::draw_pie(x, y + h - 2 * r, 2 * r, 2 * r, 180.0, 270.0);
        draw::draw_pie(x + w - 2 * r, y + h - 2 * r, 2 * r, 2 * r, 270.0, 360.0);
    } else {
        draw::draw_rectf(x, y + r, w, h - r);
        draw::draw_rectf(x + r, y, w - 2 * r, r);
    }
    draw::draw_pie(x, y, 2 * r, 2 * r, 90.0, 180.0);
    draw::draw_pie(x + w - 2 * r, y, 2 * r, 2 * r, 0.0, 90.0);
}

/// Windows: `rounded_box_fills` in device pixels, each corner pixel in its
/// blended colour.
fn draw_with_coverage(b: RoundedBox, color: Color, under: Color) {
    let scale = draw::override_scale();
    let (dx, dy) = (device_px(b.x, scale), device_px(b.y, scale));
    let dw = device_px(b.x + b.w, scale) - dx;
    let dh = device_px(b.y + b.h, scale) - dy;
    let radius = f64::from(b.r) * f64::from(scale);
    let (over, beneath) = (color.to_rgb(), under.to_rgb());
    for f in rounded_box_fills(dw, dh, radius, b.round_bottom) {
        if f.coverage >= FULL {
            draw::set_draw_color(color);
        } else {
            let (r, g, b) = blend(beneath, over, f.coverage);
            draw::set_draw_color(fltk_rgb(r, g, b));
        }
        draw::draw_rectf(dx + f.x, dy + f.y, f.w, f.h);
    }
    draw::restore_scale(scale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const RADII: [f64; 12] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 7.5, 9.0, 15.0, 22.5];

    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    /// The tabs' radius at the default text size: the pixels the ticket
    /// measured on Linux, 28/89/89 %, within 10 points; exactly, 31.5 % and
    /// 91.3 % (the integrals worked by hand).
    #[test]
    fn corner_coverage_at_radius_2_matches_linux() {
        let corner = corner_coverage(2.0, 0, 0);
        let beside = corner_coverage(2.0, 1, 0);
        let below = corner_coverage(2.0, 0, 1);
        assert!(close(corner, 0.3156, 0.001), "corner {corner}");
        assert!(close(beside, 0.9132, 0.001), "beside {beside}");
        assert!(close(beside, below, 1e-12), "{beside} vs {below}");
        assert_eq!(corner_coverage(2.0, 1, 1), 1.0);
        for (got, linux) in [(corner, 0.28), (beside, 0.89), (below, 0.89)] {
            assert!(close(got, linux, 0.10), "{got} vs Linux's {linux}");
        }
    }

    /// Over a corner's square the coverage adds up to the square less what
    /// the disc leaves out: r² (1 − π/4).
    #[test]
    fn corner_coverage_adds_up_to_a_quarter_disc() {
        for r in RADII {
            let k = r.ceil() as u32;
            let sum: f64 = (0..k)
                .flat_map(|j| (0..k).map(move |i| corner_coverage(r, i, j)))
                .sum();
            let want = f64::from(k * k) - r * r * (1.0 - PI / 4.0);
            assert!(close(sum, want, 1e-9), "r {r}: {sum} vs {want}");
        }
    }

    /// Every pixel's coverage is a share, the same either side of the
    /// diagonal, and grows towards the centre.
    #[test]
    fn corner_coverage_is_a_share_that_grows_inwards() {
        for r in RADII {
            let k = r.ceil() as u32;
            for j in 0..k {
                for i in 0..k {
                    let c = corner_coverage(r, i, j);
                    assert!((0.0..=1.0).contains(&c), "r {r} ({i},{j}): {c}");
                    assert!(close(c, corner_coverage(r, j, i), 1e-12));
                    if i + 1 < k {
                        assert!(corner_coverage(r, i + 1, j) >= c - 1e-12);
                    }
                }
            }
        }
        assert_eq!(corner_coverage(0.0, 0, 0), 1.0);
    }

    /// Paint the fills on a grid: each pixel's coverage, and how many fills
    /// touched it.
    fn paint(w: i32, h: i32, fills: &[Fill]) -> Vec<Vec<(f64, u32)>> {
        let mut grid = vec![vec![(0.0, 0); w as usize]; h as usize];
        for f in fills {
            assert!(
                f.x >= 0 && f.y >= 0 && f.x + f.w <= w && f.y + f.h <= h,
                "{f:?} outside {w}x{h}"
            );
            for y in f.y..f.y + f.h {
                for x in f.x..f.x + f.w {
                    let cell = &mut grid[y as usize][x as usize];
                    cell.0 = f.coverage;
                    cell.1 += 1;
                }
            }
        }
        grid
    }

    /// A box's fills stay inside it, never overlap, and cover the box less
    /// its corners' share: the T0153 guarantee (no pixel past the straight
    /// edges) and the exact area.
    #[test]
    fn corner_coverage_fills_stay_in_the_box_and_add_up() {
        for (w, h) in [(53, 29), (40, 25), (81, 34), (62, 38), (24, 21), (7, 9)] {
            for r in RADII {
                for round_bottom in [false, true] {
                    let fills = rounded_box_fills(w, h, r, round_bottom);
                    let grid = paint(w, h, &fills);
                    assert!(
                        grid.iter().flatten().all(|&(_, n)| n <= 1),
                        "{w}x{h} r {r}: overlapping fills"
                    );
                    let held = r.min(f64::from(w / 2)).min(f64::from(if round_bottom {
                        h / 2
                    } else {
                        h
                    }));
                    let corners = if round_bottom { 4.0 } else { 2.0 };
                    let want = f64::from(w * h) - corners * held * held * (1.0 - PI / 4.0);
                    let area: f64 = grid.iter().flatten().map(|&(c, _)| c).sum();
                    // Pixels under EMPTY are left out: at most 1/512 each.
                    let slack = corners * (held.ceil() * held.ceil()) / 512.0 + 1e-9;
                    assert!(
                        close(area, want, slack),
                        "{w}x{h} r {r} bottom {round_bottom}: {area} vs {want}"
                    );
                }
            }
        }
    }

    /// The straight edges are crisp: full colour from the end of one corner
    /// to the start of the next, and the rows below the corners full width.
    #[test]
    fn corner_coverage_keeps_the_straight_edges_full() {
        let (w, h, r) = (53, 29, 2.0);
        let grid = paint(w, h, &rounded_box_fills(w, h, r, false));
        let k = 2;
        assert!(grid[0][k..w as usize - k].iter().all(|&(c, _)| c == 1.0));
        for row in &grid[k..] {
            assert!(row.iter().all(|&(c, _)| c == 1.0));
        }
        // The corner pixels as `corner_coverage` gives them, mirrored.
        assert_eq!(grid[0][0].0, corner_coverage(r, 0, 0));
        assert_eq!(grid[0][w as usize - 1].0, corner_coverage(r, 0, 0));
        assert_eq!(grid[0][1].0, corner_coverage(r, 1, 0));
        assert_eq!(grid[1][0].0, corner_coverage(r, 0, 1));
    }

    #[test]
    fn corner_coverage_box_with_no_room_is_one_fill() {
        assert_eq!(
            rounded_box_fills(10, 6, 0.0, true),
            vec![Fill {
                x: 0,
                y: 0,
                w: 10,
                h: 6,
                coverage: 1.0
            }]
        );
        assert!(rounded_box_fills(0, 6, 2.0, true).is_empty());
        assert!(rounded_box_fills(10, -1, 2.0, true).is_empty());
        // A box one pixel wide holds no corner.
        assert_eq!(
            rounded_box_fills(1, 6, 2.0, false),
            vec![Fill {
                x: 0,
                y: 0,
                w: 1,
                h: 6,
                coverage: 1.0
            }]
        );
    }

    #[test]
    fn corner_coverage_blend_runs_from_under_to_over() {
        let (under, over) = ((0xcb, 0xcc, 0xd0), (0xef, 0xf1, 0xf5));
        assert_eq!(blend(under, over, 0.0), under);
        assert_eq!(blend(under, over, 1.0), over);
        assert_eq!(blend(under, over, 0.5), (0xdd, 0xdf, 0xe3));
        assert_eq!(blend((0, 0, 0), (255, 255, 255), 2.0), (255, 255, 255));
    }

    /// FLTK's mapping to device pixels: whole at 100 %, floored (with its
    /// small epsilon) at fractional scales.
    #[test]
    fn corner_coverage_device_px_follows_fltk() {
        assert_eq!(device_px(7, 1.0), 7);
        assert_eq!(device_px(-7, 1.0), -7);
        assert_eq!(device_px(3, 1.25), 3);
        assert_eq!(device_px(4, 1.25), 5);
        assert_eq!(device_px(3, 1.5), 4);
        assert_eq!(device_px(-3, 1.5), -4);
        assert_eq!(device_px(10, 2.0), 20);
        // 1.05 is just under itself in f32: 60 × 1.05 is 62.99999…, which
        // FLTK's 0.001 brings to 63 (62 without it).
        assert_eq!(device_px(60, 1.05), 63);
        assert_eq!(device_px(100, 1.05), 105);
    }
}
