#!/usr/bin/env python3
"""ppm-tools.py png IN.ppm OUT.png | diff A.ppm B.ppm"""
import struct, sys, zlib

def read_ppm(p):
    data = open(p, "rb").read()
    parts, i = [], 0
    while len(parts) < 4:
        while data[i:i+1].isspace(): i += 1
        j = i
        while not data[j:j+1].isspace(): j += 1
        parts.append(data[i:j]); i = j
    i += 1
    assert parts[0] == b"P6" and parts[3] == b"255", parts
    w, h = int(parts[1]), int(parts[2])
    return w, h, data[i:i + w * h * 3]

if sys.argv[1] == "png":
    w, h, px = read_ppm(sys.argv[2])
    raw = b"".join(b"\0" + px[y*w*3:(y+1)*w*3] for y in range(h))
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(sys.argv[3], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                                  + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))
else:
    wa, ha, a = read_ppm(sys.argv[2]); wb, hb, b = read_ppm(sys.argv[3])
    if (wa, ha) != (wb, hb): sys.exit(f"sizes differ: {wa}x{ha} vs {wb}x{hb}")
    same = sum(1 for k in range(0, len(a), 3) if a[k:k+3] == b[k:k+3])
    print(f"{wa}x{ha}: {same}/{wa*ha} pixels identical ({100*same/(wa*ha):.3f} %)")
