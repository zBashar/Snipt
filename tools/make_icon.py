"""Draws res/snipt.ico: the site's active tile, orange with ink corner brackets. Every edge sits on a whole pixel.
Also docs/icon.png, large and without the ink edge, for places that cut pictures round."""
import os, struct, zlib

INK, ORANGE = (13, 13, 13, 255), (217, 119, 87, 255)

def png(size, framed=True):
    px = [[ORANGE] * size for _ in range(size)]
    def rect(x0, y0, x1, y1, c):
        for y in range(y0, y1):
            for x in range(x0, x1):
                px[y][x] = c
    edge = max(1, round(size / 32)) if framed else 0
    rect(0, 0, size, edge, INK); rect(0, size - edge, size, size, INK)
    rect(0, 0, edge, size, INK); rect(size - edge, 0, size, size, INK)
    inset, thick, arm = round(size * 0.22), max(2, round(size * 0.1)), max(4, round(size * 0.22))
    a, b = inset, size - inset
    for x0, x1, tx in ((a, a + arm, a), (b - arm, b, b - thick)):
        rect(x0, a, x1, a + thick, INK); rect(x0, b - thick, x1, b, INK)
        rect(tx, a, tx + thick, a + arm, INK); rect(tx, b - arm, tx + thick, b, INK)
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in px)
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

sizes = [16, 20, 24, 32, 40, 48, 64, 256]
images = [png(s) for s in sizes]
out, offset = struct.pack("<HHH", 0, 1, len(sizes)), 6 + 16 * len(sizes)
for s, data in zip(sizes, images):
    out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
here = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(here, "..", "docs", "icon.png"), "wb") as f:
    f.write(png(512, framed=False))
path = os.path.join(here, "..", "res", "snipt.ico")
with open(path, "wb") as f:
    f.write(out + b"".join(images))
print("wrote", os.path.normpath(path), len(out) + sum(map(len, images)), "bytes")
