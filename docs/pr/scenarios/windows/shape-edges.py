#!/usr/bin/env python3
"""shape-edges.py SHOT.png: stray pixels around the tab bar's shapes (T0153).

Reads a screenshot of FerrisPad (winvm's `shot`, or shoot.sh's) and finds
the tab bar from its one orange group pill: the bar's rows are the rows
around the pill where the column just left of the pill keeps the bar's
background colour. Inside the bar, every rounded shape is a region of one
exact colour, wider than tall (a pill, a collapsed chip, a tab's body).
Its straight edges are the bounding box of that colour, since a straight
edge is drawn crisp, at full colour.

A pixel is stray when it lies one pixel outside that box (the row above
the top edge, the columns left and right of the side edges, and, for a
shape with a rounded bottom, the row below the bottom edge) and is not
the bar's background colour. A rounded corner drawn inside the box
adds none; one that sticks out past the straight edges adds them.

Prints one line per shape, then "stray: N" (the total). Exit 0 when N is
0, 1 when it is not, 2 when the bar cannot be found. Nothing is trusted:
the PNG must be 8-bit RGB or RGBA, non-interlaced, at most 8192 px a side.
"""
import struct
import sys
import zlib

MAX_SIDE = 8192
PILL_COLOURS = {(230, 150, 30), (190, 120, 25)}  # Orange, light and dark


def fail(why, code=2):
    print("shape-edges:", why, file=sys.stderr)
    sys.exit(code)


def read_png(path):
    with open(path, "rb") as f:
        data = f.read(64 * 1024 * 1024)
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        fail(f"{path}: not a PNG")
    i, idat, w = 8, bytearray(), None
    while i + 8 <= len(data):
        n, kind = struct.unpack(">I4s", data[i:i + 8])
        body = data[i + 8:i + 8 + n]
        if len(body) != n:
            fail(f"{path}: truncated chunk")
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype not in (2, 6) or interlace:
                fail(f"{path}: only 8-bit RGB/RGBA, non-interlaced")
            if not (1 <= w <= MAX_SIDE and 1 <= h <= MAX_SIDE):
                fail(f"{path}: size {w}x{h}")
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break
        i += 12 + n
    if w is None:
        fail(f"{path}: no IHDR")
    bpp = 3 if ctype == 2 else 4
    stride = w * bpp
    raw = zlib.decompressobj().decompress(bytes(idat), (stride + 1) * h + 1)
    if len(raw) < (stride + 1) * h:
        fail(f"{path}: {len(raw)} bytes of pixel data, {(stride + 1) * h} expected")
    rows, prev = [], bytearray(stride)
    for y in range(h):
        ftype = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if ftype == 1:
                line[x] = (line[x] + a) & 255
            elif ftype == 2:
                line[x] = (line[x] + b) & 255
            elif ftype == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif ftype == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
            elif ftype != 0:
                fail(f"{path}: filter {ftype}")
        rows.append([tuple(line[x * bpp:x * bpp + 3]) for x in range(w)])
        prev = line
    return w, h, rows


def components(px, x0, y0, x1, y1):
    """Regions of one exact colour inside [x0,x1) x [y0,y1), 4-connected."""
    seen = set()
    for y in range(y0, y1):
        for x in range(x0, x1):
            if (x, y) in seen:
                continue
            col = px[y][x]
            stack, pts = [(x, y)], []
            seen.add((x, y))
            while stack:
                cx, cy = stack.pop()
                pts.append((cx, cy))
                for nx, ny in ((cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)):
                    if x0 <= nx < x1 and y0 <= ny < y1 and (nx, ny) not in seen and px[ny][nx] == col:
                        seen.add((nx, ny))
                        stack.append((nx, ny))
            yield col, pts


def find_bar(w, h, px):
    """The tab bar around the orange group pill: (left, right, top, bottom, background)."""
    # The pill: the largest orange region at least 8 px tall.
    best = None
    for col, pts in components(px, 0, 0, w, h):
        if col not in PILL_COLOURS or len(pts) < 64:
            continue
        ys = [p[1] for p in pts]
        if max(ys) - min(ys) + 1 >= 8 and (best is None or len(pts) > len(best[1])):
            best = (col, pts)
    if best is None:
        fail("no orange group pill in the shot")
    pill_left = min(p[0] for p in best[1])
    pill_top = min(p[1] for p in best[1])
    pill_bottom = max(p[1] for p in best[1])
    probe = pill_left - 2
    if probe < 0:
        fail("the pill touches the shot's left edge")
    bar_bg = px[(pill_top + pill_bottom) // 2][probe]
    top = (pill_top + pill_bottom) // 2
    while top > 0 and px[top - 1][probe] == bar_bg:
        top -= 1
    bottom = (pill_top + pill_bottom) // 2
    while bottom + 1 < h and px[bottom + 1][probe] == bar_bg:
        bottom += 1
    # The bar's width: its top row is background from the probe column to
    # the window's right edge (the shapes start below it).
    left = right = probe
    while right + 1 < w and px[top][right + 1] == bar_bg:
        right += 1
    if bottom - top < 8 or right - left < 32:
        fail(f"no tab bar around the pill (rows {top}-{bottom}, x {left}-{right})")
    return left, right, top, bottom, bar_bg


def shapes(px, bar):
    """The bar's rounded rectangles: (colour, (x0, x1, y0, y1), rounded bottom)."""
    left, right, top, bottom, bar_bg = bar
    for col, pts in components(px, left, top, right + 1, bottom + 1):
        if col == bar_bg:
            continue
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        bx0, bx1, by0, by1 = min(xs), max(xs), min(ys), max(ys)
        bw, bh = bx1 - bx0 + 1, by1 - by0 + 1
        # The bar's rounded rectangles (pill, chip, tab) are all wider than
        # tall. A lone circle (the "+" button, the pill's dot) is one pie,
        # square, inside a ring or a pill: not one of the shapes checked.
        if bh < 8 or bw < 1.25 * bh:
            continue
        # A tab or chip is square at the bottom (a grouped tab has its
        # underline there); a pill is rounded.
        bottom_run = sum(1 for x in range(bx0, bx1 + 1) if px[by1][x] == col)
        yield col, (bx0, bx1, by0, by1), bottom_run < bw


def main():
    if len(sys.argv) != 2:
        fail("usage: shape-edges.py SHOT.png")
    w, h, px = read_png(sys.argv[1])
    bar = find_bar(w, h, px)
    left, right, top, bottom, bar_bg = bar
    print(f"bar: x {left}-{right}, y {top}-{bottom}, background #{'%02x%02x%02x' % bar_bg}")

    total = 0
    for col, (bx0, bx1, by0, by1), rounded_bottom in shapes(px, bar):
        bw, bh = bx1 - bx0 + 1, by1 - by0 + 1
        stray = []
        if by0 - 1 >= top:
            stray += [(x, by0 - 1) for x in range(bx0, bx1 + 1) if px[by0 - 1][x] != bar_bg]
        if bx0 - 1 >= left:
            stray += [(bx0 - 1, y) for y in range(by0, by1 + 1) if px[y][bx0 - 1] != bar_bg]
        if bx1 + 1 <= right:
            stray += [(bx1 + 1, y) for y in range(by0, by1 + 1) if px[y][bx1 + 1] != bar_bg]
        # The row below only for a shape with a rounded bottom (a pill).
        if rounded_bottom and by1 + 2 < bottom:
            stray += [(x, by1 + 1) for x in range(bx0, bx1 + 1) if px[by1 + 1][x] != bar_bg]
        total += len(stray)
        where = " ".join(f"({x},{y})#{'%02x%02x%02x' % px[y][x]}" for x, y in stray[:12])
        more = f" +{len(stray) - 12}" if len(stray) > 12 else ""
        print(f"shape #{'%02x%02x%02x' % col} box x {bx0}-{bx1} y {by0}-{by1} ({bw}x{bh}): "
              f"{len(stray)} stray {where}{more}")
    print(f"stray: {total}")
    sys.exit(0 if total == 0 else 1)


if __name__ == "__main__":
    main()
