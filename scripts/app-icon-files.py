"""Turns the icons downloaded into brand/app-icons/raw into what the app ships.

Usage: python -I scripts/app-icon-files.py brand/app-icons/raw src/assets/app-icons

A raster icon (png, webp, ico) becomes a PNG of at most 72 px, which is enough
for a 28 px tile on a 250 % display. An SVG is copied as it is after a check
that it cannot run or load anything; the app shows these files through <img>,
where an SVG is inert anyway. The file name is the program's winget id.
"""

import re
import sys
from pathlib import Path

from PIL import Image

SIZE = 72
UNSAFE = re.compile(r"<script|<foreignObject|<iframe|\son\w+\s*=|javascript:|(?:href|src)=\"(?!#|data:image/)", re.I)


def main(raw: Path, out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    for old in out.iterdir():
        old.unlink()
    total = 0
    for source in sorted(raw.iterdir()):
        if source.suffix.lower() == ".svg":
            text = source.read_text(encoding="utf-8")
            if UNSAFE.search(text):
                print(f"REFUSED {source.name}: it can load or run something")
                continue
            target = out / source.name
            target.write_text(text, encoding="utf-8", newline="\n")
        else:
            image = Image.open(source)
            if source.suffix.lower() == ".ico":
                # An .ico holds several sizes; take the largest one.
                image = image.ico.getimage(max(image.ico.sizes()))
            image = image.convert("RGBA")
            box = image.getbbox()
            if box:
                image = image.crop(box)
            image.thumbnail((SIZE, SIZE), Image.LANCZOS)
            target = out / (source.stem + ".png")
            image.save(target, optimize=True)
        total += target.stat().st_size
        print(f"{target.name}  {target.stat().st_size / 1024:.1f} KB")
    print(f"total {total / 1024:.0f} KB")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))