"""rfb-check.py SOCKET OUT.ppm [TEXT]: a VNC client with no GUI.

Connects to a VNC server on a Unix socket, does the RFB 3.8 handshake with
security type None, prints the ServerInit (size and name), reads one full
framebuffer in Raw encoding and writes it as a binary PPM. With TEXT, it
first types TEXT through RFB KeyEvents (keysyms = Latin-1 code points),
waits, then reads the frame. Nothing is shown anywhere.
"""
import socket
import struct
import sys
import time


def recv_exact(s, n):
    buf = bytearray()
    while len(buf) < n:
        chunk = s.recv(n - len(buf))
        if not chunk:
            raise SystemExit(f"rfb: connection closed after {len(buf)}/{n} bytes")
        buf += chunk
    return bytes(buf)


def main():
    sock_path, out = sys.argv[1], sys.argv[2]
    text = sys.argv[3] if len(sys.argv) > 3 else ""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(20)
    s.connect(sock_path)
    version = recv_exact(s, 12)
    print("server version:", version.decode().strip())
    s.sendall(b"RFB 003.008\n")
    n = recv_exact(s, 1)[0]
    if n == 0:
        reason_len = struct.unpack(">I", recv_exact(s, 4))[0]
        raise SystemExit("rfb: refused: " + recv_exact(s, reason_len).decode())
    types = list(recv_exact(s, n))
    print("security types:", types)
    if 1 not in types:
        raise SystemExit("rfb: no None security type")
    s.sendall(b"\x01")
    result = struct.unpack(">I", recv_exact(s, 4))[0]
    print("security result:", result)
    if result != 0:
        raise SystemExit("rfb: security failed")
    s.sendall(b"\x01")  # ClientInit, shared
    w, h = struct.unpack(">HH", recv_exact(s, 4))
    recv_exact(s, 16)  # the server's pixel format
    name_len = struct.unpack(">I", recv_exact(s, 4))[0]
    name = recv_exact(s, name_len).decode(errors="replace")
    print(f"server init: {w}x{h} name={name!r}")
    # 32 bpp, depth 24, little endian, true colour, 8 bits per channel.
    pf = struct.pack(">BBBBHHHBBB3x", 32, 24, 0, 1, 255, 255, 255, 16, 8, 0)
    s.sendall(struct.pack(">B3x", 0) + pf)  # SetPixelFormat
    s.sendall(struct.pack(">BxHi", 2, 1, 0))  # SetEncodings: Raw only
    for ch in text:
        keysym = 0xFF0D if ch == "\n" else ord(ch)
        s.sendall(struct.pack(">BBxxI", 4, 1, keysym))
        time.sleep(0.05)
        s.sendall(struct.pack(">BBxxI", 4, 0, keysym))
        time.sleep(0.05)
    if text:
        print("typed:", repr(text))
        time.sleep(2)
    s.sendall(struct.pack(">BBHHHH", 3, 0, 0, 0, w, h))  # full update request
    pixels = bytearray(w * h * 3)
    covered = 0
    while covered < w * h:
        msg = recv_exact(s, 1)[0]
        if msg == 0:  # FramebufferUpdate
            recv_exact(s, 1)
            nrects = struct.unpack(">H", recv_exact(s, 2))[0]
            for _ in range(nrects):
                x, y, rw, rh, enc = struct.unpack(">HHHHi", recv_exact(s, 12))
                if enc != 0:
                    raise SystemExit(f"rfb: unexpected encoding {enc}")
                data = recv_exact(s, rw * rh * 4)
                for row in range(rh):
                    for col in range(rw):
                        i = (row * rw + col) * 4
                        b, g, r = data[i], data[i + 1], data[i + 2]
                        o = ((y + row) * w + x + col) * 3
                        pixels[o:o + 3] = bytes((r, g, b))
                covered += rw * rh
        elif msg == 2:  # Bell
            continue
        elif msg == 3:  # ServerCutText
            recv_exact(s, 3)
            recv_exact(s, struct.unpack(">I", recv_exact(s, 4))[0])
        else:
            raise SystemExit(f"rfb: unexpected server message {msg}")
    s.close()
    with open(out, "wb") as f:
        f.write(f"P6\n{w} {h}\n255\n".encode() + bytes(pixels))
    print(f"frame: {w}x{h} written to {out}")


main()
