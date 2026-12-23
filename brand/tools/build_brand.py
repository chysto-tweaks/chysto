"""Builds the CHYSTO mark from hand-cleaned polygons.

The vertices come from tracing brand/raw/chysto_logo_v4_2048.png (see trace.py)
and then replacing every rounded corner with the intersection of its two edges.
Run from the repo root:  python brand/tools/build_brand.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

LIME = "#C6F432"
INK = "#0D0D0D"
WARN = "#FFC53D"

# Coordinates in the 2048 px source image.
UPPER = [(1635, 512), (717, 512), (410, 1508), (785, 1183), (903, 801), (809, 749), (1243, 749), (1205, 886)]
LOWER = [(1462, 1161), (1173, 1161), (1132, 1297), (808, 1297), (883, 1171), (464, 1535), (1032, 1535)]

BOX = 1280  # square viewBox the mark is centred in
xs = [x for x, _ in UPPER + LOWER]
ys = [y for _, y in UPPER + LOWER]
DX = (BOX - (max(xs) - min(xs))) / 2 - min(xs)
DY = (BOX - (max(ys) - min(ys))) / 2 - min(ys)


def placed(poly):
    return [(x + DX, y + DY) for x, y in poly]


def points(poly):
    return " ".join(f"{x:g},{y:g}" for x, y in placed(poly))


def mark_svg(fill=LIME):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {BOX} {BOX}">'
        f'<polygon fill="{fill}" points="{points(UPPER)}"/>'
        f'<polygon fill="{fill}" points="{points(LOWER)}"/></svg>\n'
    )


def icon_svg(pad=0.16, radius=0.22):
    size = 1024
    s = size * (1 - 2 * pad) / BOX
    o = size * pad
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}">'
        f'<rect width="{size}" height="{size}" rx="{size * radius:g}" fill="{INK}"/>'
        f'<g transform="translate({o:g} {o:g}) scale({s:g})">'
        f'<polygon fill="{LIME}" points="{points(UPPER)}"/>'
        f'<polygon fill="{LIME}" points="{points(LOWER)}"/></g></svg>\n'
    )


def render(size, pad, radius=0.22, tile=True, fill=LIME):
    """Rasterise at 8x and downsample, so small sizes stay crisp."""
    k = 8
    big = size * k
    im = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    if tile:
        d.rounded_rectangle([0, 0, big - 1, big - 1], radius=big * radius, fill=INK)
    s = big * (1 - 2 * pad) / BOX
    o = big * pad
    for poly in (UPPER, LOWER):
        d.polygon([(o + x * s, o + y * s) for x, y in placed(poly)], fill=fill)
    return im.resize((size, size), Image.LANCZOS)


def tray():
    """The notification area icon, and the one shown when memory is short."""
    render(32, 0.08).save("src-tauri/icons/tray.png")
    render(32, 0.08, fill=WARN).save("src-tauri/icons/tray-warn.png")


def main():
    tray()
    out = Path("brand/final")
    out.mkdir(parents=True, exist_ok=True)
    (out / "chysto-mark.svg").write_text(mark_svg(), encoding="utf-8")
    (out / "chysto-icon.svg").write_text(icon_svg(), encoding="utf-8")
    Path("src/assets").mkdir(parents=True, exist_ok=True)
    Path("src/assets/mark.svg").write_text(mark_svg(), encoding="utf-8")

    render(1024, 0.16).save(out / "chysto-icon-1024.png")
    render(1024, 0.04, tile=False).save(out / "chysto-mark-1024.png")

    # Small sizes get less padding so the mark fills the tile.
    sizes = [16, 24, 32, 48, 64, 128, 256]
    frames = [render(n, 0.08 if n <= 32 else 0.14) for n in sizes]
    frames[-1].save(out / "chysto.ico", sizes=[(n, n) for n in sizes], append_images=frames[:-1])

    sheet = Image.new("RGBA", (sum(sizes) + 16 * (len(sizes) + 1), 288), "#2A2A2A")
    x = 16
    for f in frames:
        sheet.alpha_composite(f, (x, 16))
        x += f.width + 16
    sheet.save(out / "icon-sizes-preview.png")


if __name__ == "__main__":
    main()
