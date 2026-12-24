"""Builds ../earrust.ico from the drawings in this folder.

    uv run --with resvg-py --with pillow make_icon.py

The small sizes have drawings of their own, with fewer and wider bars:

    app-icon-16.svg   16 px
    app-icon-24.svg   20 and 24 px
    app-icon-32.svg   32 px
    app-icon.svg      48 and 256 px, and the logo in the README

`mono.svg` and `tray-16.svg` are the mark in one colour. Nothing uses them yet.

The result is committed, so a build needs neither Python nor this script.
"""

import io
import struct
from pathlib import Path

import resvg_py
from PIL import Image

HERE = Path(__file__).parent
DRAWINGS = {16: "app-icon-16.svg", 20: "app-icon-24.svg", 24: "app-icon-24.svg", 32: "app-icon-32.svg", 48: "app-icon.svg", 256: "app-icon.svg"}


def render(drawing: str, size: int) -> Image.Image:
    svg = (HERE / drawing).read_text(encoding="utf-8")
    png = resvg_py.svg_to_bytes(svg_string=svg, width=size, height=size)
    return Image.open(io.BytesIO(bytes(png))).convert("RGBA")


def bitmap(image: Image.Image) -> bytes:
    """A 32-bit bitmap the way an icon holds it: rows from the bottom up, then an empty mask."""
    size = image.width
    # The height counts the mask as well.
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = image.load()
    rows = bytearray()
    for y in reversed(range(size)):
        for x in range(size):
            red, green, blue, alpha = pixels[x, y]
            rows += bytes((blue, green, red, alpha))
    # One bit per pixel in rows of whole 32 bits. Alpha says what is transparent.
    mask = bytes(((size + 31) // 32) * 4) * size
    return header + bytes(rows) + mask


def png(image: Image.Image) -> bytes:
    out = io.BytesIO()
    image.save(out, format="PNG", optimize=True)
    return out.getvalue()


def main() -> None:
    # Windows wants 256 px as PNG and reads bitmaps fastest for the rest.
    images = [(size, render(drawing, size)) for size, drawing in sorted(DRAWINGS.items())]
    entries = [(size, png(image) if size == 256 else bitmap(image)) for size, image in images]
    offset = 6 + 16 * len(entries)
    directory = struct.pack("<HHH", 0, 1, len(entries))
    for size, data in entries:
        # A width of 0 stands for 256.
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    target = HERE.parent / "earrust.ico"
    target.write_bytes(directory + b"".join(data for _, data in entries))
    print(f"{target.name}: {', '.join(str(size) for size, _ in entries)} px, {target.stat().st_size} bytes")


if __name__ == "__main__":
    main()
