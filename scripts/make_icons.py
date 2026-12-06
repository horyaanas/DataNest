#!/usr/bin/env python3
"""Generate DataNest app icons (PNG/ICO/ICNS) without external dependencies.

Design: deep-violet rounded square, three stacked data rows (light bars)
with a white accent cell — matching the DataNest logo direction.
"""
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"


def render(size: int) -> bytes:
    """Return PNG bytes for a size x size icon."""
    def px(x: int, y: int):
        u, v = x / size, y / size
        # rounded rect mask
        r = 0.22
        dx = max(r - u, u - (1 - r), 0.0)
        dy = max(r - v, v - (1 - r), 0.0)
        if u < r and v < r:
            inside = (u - r) ** 2 + (v - r) ** 2 <= r * r
        elif u > 1 - r and v < r:
            inside = (u - (1 - r)) ** 2 + (v - r) ** 2 <= r * r
        elif u < r and v > 1 - r:
            inside = (u - r) ** 2 + (v - (1 - r)) ** 2 <= r * r
        elif u > 1 - r and v > 1 - r:
            inside = (u - (1 - r)) ** 2 + (v - (1 - r)) ** 2 <= r * r
        else:
            inside = not (dx > 0 and dy > 0) and r <= u <= 1 - r or r <= v <= 1 - r or (
                r <= u <= 1 - r and r <= v <= 1 - r
            )
        if not inside:
            return (0, 0, 0, 0)
        # vertical gradient #7B68F0 -> #5440D6
        t = v
        red = int(0x7B + (0x54 - 0x7B) * t)
        grn = int(0x68 + (0x40 - 0x68) * t)
        blu = int(0xF0 + (0xD6 - 0xF0) * t)
        # three data rows
        rows = [(0.30, 0.44), (0.48, 0.62), (0.66, 0.80)]
        for i, (y0, y1) in enumerate(rows):
            if y0 <= v <= y1 and 0.24 <= u <= 0.62:
                return (255, 255, 255, 235) if i == 1 else (214, 208, 255, 230)
            if y0 <= v <= y1 and 0.68 <= u <= 0.78:
                return (255, 255, 255, 255)
        return (red, grn, blu, 255)

    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            raw.extend(px(x, y))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    return png


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    sizes = {32: "32x32.png", 128: "128x128.png", 256: "128x128@2x.png"}
    rendered = {}
    for size, name in sizes.items():
        data = render(size)
        rendered[size] = data
        (OUT / name).write_bytes(data)
        print("wrote", OUT / name)
    (OUT / "icon.png").write_bytes(rendered[256])

    # ICO with PNG-compressed 256 entry (valid since Windows Vista).
    png256 = rendered[256]
    ico = struct.pack("<HHH", 0, 1, 1)
    ico += struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(png256), 6 + 16)
    ico += png256
    (OUT / "icon.ico").write_bytes(ico)
    print("wrote", OUT / "icon.ico")

    # ICNS with PNG payloads.
    entries = b""
    for ostype, size in [(b"icp4", 16), (b"icp5", 32), (b"ic09", 128), (b"ic10", 256)]:
        data = rendered.get(size) or render(size)
        entries += ostype + struct.pack(">I", len(data) + 8) + data
    icns = b"icns" + struct.pack(">I", len(entries) + 8) + entries
    (OUT / "icon.icns").write_bytes(icns)
    print("wrote", OUT / "icon.icns")


if __name__ == "__main__":
    main()
