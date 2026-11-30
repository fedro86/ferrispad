#!/usr/bin/env python3
"""ppm-tools.py png IN.ppm OUT.png | diff A.ppm B.ppm (T0152).

Reads binary PPMs (P6, maxval 255) as written by rfb-check.py and QEMU's
screendump. A file is not trusted: the header must end before the data,
the size is capped, and the pixel data must be exactly width*height*3
bytes. Anything else ends with exit 1 and a reason.
"""
import struct
import sys
import zlib

MAX_SIDE = 4096


def fail(why):
    print("ppm:", why, file=sys.stderr)
    sys.exit(1)


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read(MAX_SIDE * MAX_SIDE * 3 + 64)
    parts, i = [], 0
    while len(parts) < 4:
        while i < len(data) and data[i:i + 1].isspace():
            i += 1
        j = i
        while j < len(data) and not data[j:j + 1].isspace():
            j += 1
        if j == i or j == len(data):
            fail(f"{path}: the header ends early (no whitespace after field {len(parts) + 1})")
        parts.append(data[i:j])
        i = j
    i += 1  # the single whitespace byte after maxval
    if parts[0] != b"P6" or parts[3] != b"255":
        fail(f"{path}: not a P6 PPM with maxval 255")
    try:
        w, h = int(parts[1]), int(parts[2])
    except ValueError:
        fail(f"{path}: width or height is not a number")
    if not (1 <= w <= MAX_SIDE and 1 <= h <= MAX_SIDE):
        fail(f"{path}: size {w}x{h} outside 1..{MAX_SIDE}")
    px = data[i:]
    if len(px) != w * h * 3:
        fail(f"{path}: {len(px)} bytes of pixels, {w * h * 3} expected for {w}x{h}")
    return w, h, px


def to_png(src, dst):
    w, h, px = read_ppm(src)
    raw = b"".join(b"\0" + px[y * w * 3:(y + 1) * w * 3] for y in range(h))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    with open(dst, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))


def diff(a_path, b_path):
    wa, ha, a = read_ppm(a_path)
    wb, hb, b = read_ppm(b_path)
    if (wa, ha) != (wb, hb):
        fail(f"sizes differ: {wa}x{ha} vs {wb}x{hb}")
    same = sum(1 for k in range(0, len(a), 3) if a[k:k + 3] == b[k:k + 3])
    print(f"{wa}x{ha}: {same}/{wa * ha} pixels identical ({100 * same / (wa * ha):.3f} %)")


if len(sys.argv) == 4 and sys.argv[1] == "png":
    to_png(sys.argv[2], sys.argv[3])
elif len(sys.argv) == 4 and sys.argv[1] == "diff":
    diff(sys.argv[2], sys.argv[3])
else:
    fail("usage: ppm-tools.py png IN.ppm OUT.png | diff A.ppm B.ppm")
