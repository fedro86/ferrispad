#!/usr/bin/env python3
"""corner-coverage.py SHOT.png [--size N] [--scale S]: how round the tab bar's corners are (T0157).

Reads a screenshot of FerrisPad (winvm's `shot`, or shoot.sh's) with the
bar of the tab-bar-shapes scenarios: an orange group pill, a blue collapsed
chip, tabs. It finds the bar and its rounded shapes as shape-edges.py does
(next to this file): each is a region of one exact colour, wider than
tall, whose bounding box is its straight edges.

At each rounded corner it reads the square of pixels the arc can cross,
ceil(r) a side, r the corner's radius. A pixel's coverage is how far its colour went from the bar's
background towards the shape's: (pixel - background) / (shape -
background), on the colour channel where the two differ most.

Each pixel is compared with the exact coverage of a quarter disc of the
shape's radius: the share of the pixel inside the circle. The radius is
the tab bar's at text size N (default 13), as `src/ui/tab_bar.rs` scales
it: a tab 2, a chip 4, a pill 8 at size 11, times N / 11, rounded; then
times the display scale S (default 1). A corner passes when every pixel
of its square is within 10 percentage points of it. Linux's corners (Cairo) are within
a few points: at radius 2, Linux draws 28/89/89 %, the exact value is
32/91/91 %.

Prints one line per corner: the corner pixel, the one beside it along
the top (or bottom) edge and the one beside it along the side edge, as
percentages, then the worst pixel of the square. Then "off: N", the corners that miss. Exit 0
when N is 0, 1 when it is not, 2 when the bar cannot be found or the
arguments are wrong.
"""
import importlib.util
import math
import os
import sys

TOLERANCE = 0.10
BASE_FONT_SIZE = 11
CHIP_COLOURS = {(60, 120, 220), (50, 100, 180)}  # Blue, light and dark

sys.dont_write_bytecode = True  # no __pycache__ next to the scenarios
_here = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("shape_edges", os.path.join(_here, "shape-edges.py"))
shape_edges = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(shape_edges)


def fail(why):
    print("corner-coverage:", why, file=sys.stderr)
    sys.exit(2)


def scaled(px, size):
    return (px * size + BASE_FONT_SIZE // 2) // BASE_FONT_SIZE


def quarter_area(r, u, v):
    """Area of {0 <= x <= u, 0 <= y <= v, x^2 + y^2 <= r^2}."""
    u, v = min(max(u, 0.0), r), min(max(v, 0.0), r)
    if u * u + v * v <= r * r:
        return u * v

    def g(t):
        return (t * math.sqrt(max(r * r - t * t, 0.0)) + r * r * math.asin(min(t / r, 1.0))) / 2

    uc = math.sqrt(max(r * r - v * v, 0.0))
    return uc * v + g(u) - g(uc)


def coverage(r, i, j):
    """The share of corner pixel (i, j), counted from the shape's outer
    edges, that a quarter disc of radius r centred at (r, r) covers."""
    u0, u1 = max(r - i - 1, 0.0), max(r - i, 0.0)
    v0, v1 = max(r - j - 1, 0.0), max(r - j, 0.0)
    quad = (u1 - u0) * (v1 - v0)
    inside = (quarter_area(r, u1, v1) - quarter_area(r, u0, v1)
              - quarter_area(r, u1, v0) + quarter_area(r, u0, v0))
    return 1.0 - (quad - inside)


def measured(pixel, under, col):
    k = max(range(3), key=lambda c: abs(col[c] - under[c]))
    if col[k] == under[k]:
        return float("nan")
    return (pixel[k] - under[k]) / (col[k] - under[k])


def main():
    args = sys.argv[1:]
    size, scale, path = 13, 1.0, None
    try:
        while args:
            a = args.pop(0)
            if a == "--size":
                size = int(args.pop(0))
            elif a == "--scale":
                scale = float(args.pop(0))
            elif path is None:
                path = a
            else:
                raise ValueError(a)
    except (IndexError, ValueError):
        fail("usage: corner-coverage.py SHOT.png [--size N] [--scale S]")
    if path is None or not 4 <= size <= 72 or not 0.5 <= scale <= 4:
        fail("usage: corner-coverage.py SHOT.png [--size N] [--scale S]")

    w, h, px = shape_edges.read_png(path)
    bar = shape_edges.find_bar(w, h, px)
    left, right, top, bottom, under = bar
    print(f"bar: x {left}-{right}, y {top}-{bottom}, background #{'%02x%02x%02x' % under}; "
          f"text size {size}, scale {scale:g}")

    off = 0
    for col, (x0, x1, y0, y1), rounded_bottom in shape_edges.shapes(px, bar):
        if col in shape_edges.PILL_COLOURS:
            kind, base = "pill", 8
        elif col in CHIP_COLOURS:
            kind, base = "chip", 4
        else:
            kind, base = "tab", 2
        bw, bh = x1 - x0 + 1, y1 - y0 + 1
        limit = min(bw // 2, bh // 2 if rounded_bottom else bh)
        r = min(scaled(base, size) * scale, limit)
        k = math.ceil(r)
        want = [[coverage(r, i, j) for i in range(k)] for j in range(k)]
        # (name, corner x, y, step along the top/bottom edge, step along the side)
        corners = [("top-left", x0, y0, 1, 1), ("top-right", x1, y0, -1, 1)]
        if rounded_bottom:
            corners += [("bottom-left", x0, y1, 1, -1), ("bottom-right", x1, y1, -1, -1)]
        for name, cx, cy, dx, dy in corners:
            got = [[measured(px[cy + j * dy][cx + i * dx], under, col) for i in range(k)]
                   for j in range(k)]
            worst, wi, wj = max((abs(got[j][i] - want[j][i]), i, j)
                                for j in range(k) for i in range(k))
            bad = not worst <= TOLERANCE
            off += bad
            three = [(0, 0), (1, 0), (0, 1)] if k > 1 else [(0, 0)]
            pct = "/".join(f"{round(100 * got[j][i])}" for i, j in three)
            exp = "/".join(f"{round(100 * want[j][i])}" for i, j in three)
            print(f"{kind} #{'%02x%02x%02x' % col} x {x0}-{x1} y {y0}-{y1}, r {r:g}, {name}: "
                  f"{pct} % (exact {exp} %), worst of {k}x{k} {round(100 * worst)} pts "
                  f"at ({wi},{wj}){'  OFF' if bad else ''}")
    print(f"off: {off}")
    sys.exit(0 if off == 0 else 1)


main()
