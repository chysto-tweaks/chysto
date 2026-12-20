"""Turns a generated banner into the picture a set's card shows.

Usage: python -I scripts/preset-art.py <banner> <set id> [zoom] [vertical]

zoom above 1 cuts a smaller 2:1 window at the right edge, for an object that
would be too small in the card; vertical says where that window sits, from 0
(top) to 1 (bottom), 0.5 by default.

Keeps the original in brand/raw/preset-<id>.png and writes
src/assets/presets/<id>.webp: 2:1, 720 px wide, which covers a 180 px card
on a 250 % display with room to spare.
"""

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SIZE = (720, 360)


def main(source: Path, preset: str, zoom: float = 1.0, vertical: float = 0.5) -> None:
    image = Image.open(source).convert("RGB")
    raw = ROOT / "brand" / "raw" / f"preset-{preset}.png"
    image.save(raw, optimize=True)
    width, height = image.size
    # Cut to 2:1 around the middle row, keeping the right edge, where the object is.
    if width > height * 2:
        image = image.crop((width - height * 2, 0, width, height))
    elif width < height * 2:
        top = (height - width // 2) // 2
        image = image.crop((0, top, width, top + width // 2))
    if zoom > 1:
        width, height = image.size
        w, h = round(width / zoom), round(height / zoom)
        top = round((height - h) * vertical)
        image = image.crop((width - w, top, width, top + h))
    out = ROOT / "src" / "assets" / "presets"
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob(f"{preset}.*"):
        old.unlink()
    target = out / f"{preset}.webp"
    image = image.resize(SIZE, Image.LANCZOS)
    # A black object on black disappears at card size: lift the midtones a
    # little so its body reads, and leave pure black and the lime as they are.
    image = image.point([round(255 * (value / 255) ** 0.72) for value in range(256)] * 3)
    image.save(target, quality=84, method=6)
    print(f"{target.relative_to(ROOT)}  {target.stat().st_size / 1024:.1f} KB")


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2], *map(float, sys.argv[3:5]))