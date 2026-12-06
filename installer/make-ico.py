#!/usr/bin/env python3
"""Makes installer/uulan.ico from the Mac app icon (client/macos/AppIcon.icns).

16-48 px as 32-bit BMP entries (what every part of Windows and NSIS reads), 256 px as PNG.
Needs macOS (iconutil) and Pillow. Run again when the app icon changes:

    python3 installer/make-ico.py
"""
import io
import pathlib
import struct
import subprocess
import tempfile

from PIL import Image

root = pathlib.Path(__file__).resolve().parent.parent
with tempfile.TemporaryDirectory() as tmp:
    iconset = pathlib.Path(tmp) / "a.iconset"
    subprocess.run(["iconutil", "-c", "iconset", "-o", iconset, root / "client/macos/AppIcon.icns"], check=True)
    big = Image.open(iconset / "icon_512x512@2x.png").convert("RGBA")
    big.load()


def bmp(im):
    w, h = im.size
    px = im.tobytes("raw", "BGRA")
    rows = [px[y * w * 4:(y + 1) * w * 4] for y in range(h)][::-1]  # bottom-up
    mask_row = b"\0" * (((w + 31) // 32) * 4)
    return (struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, w * h * 4, 0, 0, 0, 0)
            + b"".join(rows) + mask_row * h)


def png(im):
    b = io.BytesIO()
    im.save(b, "PNG", optimize=True)
    return b.getvalue()


entries = []
for size in (16, 24, 32, 48, 64, 256):
    im = big.resize((size, size), Image.LANCZOS)
    entries.append((size, png(im) if size >= 256 else bmp(im)))

out = bytearray(struct.pack("<HHH", 0, 1, len(entries)))
offset = 6 + 16 * len(entries)
for size, data in entries:
    out += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
for _, data in entries:
    out += data
(root / "installer/uulan.ico").write_bytes(out)
print(f"installer/uulan.ico: {len(out)} bytes, sizes {[s for s, _ in entries]}")
