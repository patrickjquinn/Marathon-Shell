#!/usr/bin/env python3
# The splash's images, from the brand master (docs/brand/assets/svg/
# marathon-mark.svg) and docs/brand/build.py's wordmark. Needs Pillow,
# fontTools and rsvg-convert.
#
#   ./build-marathon-logo.py            the colour theme: logo, wordmark, PIN dot, @2x
#   ./build-marathon-logo.py --epaper   the e-paper theme, 1-bit
#
# @2x files are the same images at twice the pixels, for panels the script
# lays out at scale 2 (marathon.script, ui).

import io
import random
import subprocess
import sys
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "docs" / "brand"))
import build as brand  # noqa: E402

CANVAS = 200  # the logo image; the disc is 96 across at its centre
CAP = 12      # the wordmark's cap height: the stacked lockup's D / 8


def png(svg, width, height):
    out = subprocess.run(["rsvg-convert", "-w", str(width), "-h", str(height)],
                         input=svg.encode(), capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(out)).convert("RGBA")


def logo_svg(disc, m):
    pad = (CANVAS - 96) / 2
    r0, r1 = 48 - 4, 48 + 22
    c = CANVAS / 2
    halo = (f'<radialGradient id="halo" cx="{c}" cy="{c}" r="{r1}" gradientUnits="userSpaceOnUse">'
            f'<stop offset="{r0 / r1}" stop-color="#1ce8b5" stop-opacity="0.55"/>'
            f'<stop offset="{(r0 + r1) / 2 / r1}" stop-color="#1ce8b5" stop-opacity="0.18"/>'
            f'<stop offset="1" stop-color="#1ce8b5" stop-opacity="0"/></radialGradient>')
    body = (f'<circle cx="{c}" cy="{c}" r="{r1}" fill="url(#halo)"/>'
            + brand.mark_body("colour", disc, m, pad, pad))
    return brand.svg_doc(CANVAS, CANVAS, body, brand.GRADIENT + halo)


def dither(im):
    # The HyperPixel's 18-bit bus bands the gradient and Plymouth cannot
    # dither: ±2 LSB of fixed noise, invisible at 8 bits.
    px = im.load()
    rand = random.Random(42)
    for y in range(im.height):
        for x in range(im.width):
            r, g, b, a = px[x, y]
            if a:
                px[x, y] = tuple(max(0, min(255, v + rand.randint(-2, 2))) for v in (r, g, b)) + (a,)
    return im


def wordmark_svg(k, fill):
    """The wordmark at cap CAP * k with a pixel to spare all round (the O
    overshoots), on a canvas whose 1x width is whole, so @2x is exactly
    twice the 1x image."""
    d, w = brand.wordmark(CAP * k)
    width = (int(w / k) + 2) * k
    return brand.svg_doc(width, (CAP + 2) * k, f'<path transform="translate({k} {k})" d="{d}" fill="{fill}"/>'), width


def dot_svg(k, fill):
    return brand.svg_doc(12 * k, 12 * k, f'<circle cx="{6 * k}" cy="{6 * k}" r="{6 * k}" fill="{fill}"/>')


def one_bit(im):
    """Ink where the image is more than half covered: no grey edges, which
    an e-paper panel shows as speckle."""
    grey = Image.new("L", im.size, 255)
    grey.paste(im.convert("L"), mask=im.getchannel("A"))
    return grey.point(lambda p: 0 if p < 128 else 255).convert("1")


def render():
    disc, _, m = brand.read_master()
    for k, suffix in ((1, ""), (2, "@2x")):
        dither(png(logo_svg(disc, m), CANVAS * k, CANVAS * k)).save(HERE / f"marathon-logo{suffix}.png", optimize=True)
        svg, w = wordmark_svg(k, "#ffffff")
        png(svg, w, (CAP + 2) * k).save(HERE / f"marathon-wordmark{suffix}.png", optimize=True)
        png(dot_svg(k, brand.TEAL_BOTTOM), 12 * k, 12 * k).save(HERE / f"pin-dot{suffix}.png", optimize=True)
    print("wrote marathon-logo, marathon-wordmark and pin-dot, 1x and @2x")


def render_epaper():
    disc, _, m = brand.read_master()
    save = lambda im, name: im.convert("1").save(HERE / name, optimize=True)
    save(brand.one_bit(CANVAS, disc, m, scale_to=96), "epaper-logo.png")
    svg, w = wordmark_svg(1, "#000000")
    save(one_bit(png(svg, w, CAP + 2)), "epaper-wordmark.png")
    save(one_bit(png(dot_svg(1, "#000000"), 12, 12)), "epaper-pin-dot.png")
    save(Image.new("1", (4, 4), 0), "epaper-black.png")
    print("wrote epaper-logo, epaper-wordmark, epaper-pin-dot and epaper-black, 1-bit")


if __name__ == "__main__":
    if sys.argv[1:] == ["--epaper"]:
        render_epaper()
    else:
        render()
