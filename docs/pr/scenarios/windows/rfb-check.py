#!/usr/bin/env python3
"""rfb-check.py SOCKET OUT.ppm [TEXT]: a VNC client with no GUI (T0152).

Connects to a VNC server on a Unix socket, does the RFB 3.8 handshake with
security type None, prints the ServerInit (size and name), reads one full
framebuffer in Raw encoding and writes it as a binary PPM. With TEXT, it
first types TEXT through RFB KeyEvents (keysyms = Latin-1 code points),
waits, then reads the frame. Nothing is shown anywhere.

The server is not trusted: the size and every length it sends are capped
before anything is allocated, a rectangle must lie inside the frame, the
frame counts as read only when every pixel was covered, and the whole run
has one deadline and a cap on the number of server messages. Any breach
ends it with exit 1 and a reason.
"""
import socket
import struct
import sys
import time

DEADLINE_S = 30          # the whole run, not each read: a trickle can't stretch it
MAX_SIDE = 4096          # frame width and height
MAX_LEN = 64 * 1024      # name, refusal reason, cut text
MAX_MESSAGES = 10_000    # server messages while reading the frame
MAX_RECTS = 100_000      # rectangles in all updates together


def fail(why):
    print("rfb:", why, file=sys.stderr)
    sys.exit(1)


class Peer:
    def __init__(self, path):
        self.end = time.monotonic() + DEADLINE_S
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.settimeout(self.left())
        try:
            self.s.connect(path)
        except OSError as e:
            fail(f"cannot connect to {path}: {e}")

    def left(self):
        left = self.end - time.monotonic()
        if left <= 0:
            fail(f"not done within {DEADLINE_S} s")
        return left

    def recv(self, n):
        buf = bytearray()
        while len(buf) < n:
            self.s.settimeout(self.left())
            try:
                chunk = self.s.recv(min(n - len(buf), 1 << 20))
            except socket.timeout:
                fail(f"not done within {DEADLINE_S} s")
            except OSError as e:
                fail(f"connection lost after {len(buf)}/{n} bytes: {e}")
            if not chunk:
                fail(f"connection closed after {len(buf)}/{n} bytes")
            buf += chunk
        return bytes(buf)

    def u8(self):
        return self.recv(1)[0]

    def u32(self):
        return struct.unpack(">I", self.recv(4))[0]

    def text(self, what):
        n = self.u32()
        if n > MAX_LEN:
            fail(f"{what} of {n} bytes (cap {MAX_LEN})")
        return self.recv(n).decode(errors="replace")

    def send(self, data):
        self.s.settimeout(self.left())
        try:
            self.s.sendall(data)
        except socket.timeout:
            fail(f"not done within {DEADLINE_S} s")
        except OSError as e:
            fail(f"connection lost while sending: {e}")


def main():
    if len(sys.argv) not in (3, 4):
        fail("usage: rfb-check.py SOCKET OUT.ppm [TEXT]")
    sock_path, out = sys.argv[1], sys.argv[2]
    text = sys.argv[3] if len(sys.argv) > 3 else ""
    p = Peer(sock_path)
    version = p.recv(12)
    print("server version:", version.decode(errors="replace").strip())
    if not version.startswith(b"RFB 003."):
        fail("not an RFB 3.x server")
    p.send(b"RFB 003.008\n")
    n = p.u8()
    if n == 0:
        fail("refused: " + p.text("refusal reason"))
    types = list(p.recv(n))
    print("security types:", types)
    if 1 not in types:
        fail("no None security type")
    p.send(b"\x01")
    result = p.u32()
    print("security result:", result)
    if result != 0:
        fail("security failed")
    p.send(b"\x01")  # ClientInit, shared
    w, h = struct.unpack(">HH", p.recv(4))
    if not (1 <= w <= MAX_SIDE and 1 <= h <= MAX_SIDE):
        fail(f"frame {w}x{h} outside 1..{MAX_SIDE}")
    p.recv(16)  # the server's pixel format
    name = p.text("desktop name")
    print(f"server init: {w}x{h} name={name!r}")
    # 32 bpp, depth 24, little endian, true colour, 8 bits per channel.
    pf = struct.pack(">BBBBHHHBBB3x", 32, 24, 0, 1, 255, 255, 255, 16, 8, 0)
    p.send(struct.pack(">B3x", 0) + pf)  # SetPixelFormat
    p.send(struct.pack(">BxHi", 2, 1, 0))  # SetEncodings: Raw only
    for ch in text:
        keysym = 0xFF0D if ch == "\n" else ord(ch)
        p.send(struct.pack(">BBxxI", 4, 1, keysym))
        time.sleep(0.05)
        p.send(struct.pack(">BBxxI", 4, 0, keysym))
        time.sleep(0.05)
    if text:
        print("typed:", repr(text))
        time.sleep(2)
    p.send(struct.pack(">BBHHHH", 3, 0, 0, 0, w, h))  # full update request
    pixels = bytearray(w * h * 3)
    seen = bytearray(w * h)  # 1 where a rectangle has covered the pixel
    covered = messages = rects = 0
    while covered < w * h:
        messages += 1
        if messages > MAX_MESSAGES:
            fail(f"more than {MAX_MESSAGES} server messages without a full frame")
        msg = p.u8()
        if msg == 0:  # FramebufferUpdate
            p.recv(1)
            nrects = struct.unpack(">H", p.recv(2))[0]
            for _ in range(nrects):
                rects += 1
                if rects > MAX_RECTS:
                    fail(f"more than {MAX_RECTS} rectangles without a full frame")
                x, y, rw, rh, enc = struct.unpack(">HHHHi", p.recv(12))
                if enc != 0:
                    fail(f"unexpected encoding {enc}")
                if rw == 0 or rh == 0 or x + rw > w or y + rh > h:
                    fail(f"rectangle {rw}x{rh} at ({x},{y}) is empty or leaves the {w}x{h} frame")
                data = p.recv(rw * rh * 4)
                for row in range(rh):
                    src = data[row * rw * 4:(row + 1) * rw * 4]
                    o = (y + row) * w + x
                    line = bytearray(rw * 3)
                    line[0::3] = src[2::4]  # R
                    line[1::3] = src[1::4]  # G
                    line[2::3] = src[0::4]  # B
                    pixels[o * 3:(o + rw) * 3] = line
                    covered += seen[o:o + rw].count(0)
                    seen[o:o + rw] = b"\x01" * rw
        elif msg == 2:  # Bell
            continue
        elif msg == 3:  # ServerCutText
            p.recv(3)
            p.text("cut text")
        else:
            fail(f"unexpected server message {msg}")
    p.s.close()
    with open(out, "wb") as f:
        f.write(f"P6\n{w} {h}\n255\n".encode() + bytes(pixels))
    print(f"frame: {w}x{h} written to {out}")


main()
