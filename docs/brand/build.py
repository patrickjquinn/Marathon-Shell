#!/usr/bin/env python3
"""Generate every brand asset in docs/brand/assets from the master mark.

The master is assets/svg/marathon-mark.svg: its disc and its M path are read
here, never retyped. The wordmark is Source Sans 3 Semibold outlines from
marathon-fonts/. Needs python3 (Pillow, fontTools), rsvg-convert and magick.

    docs/brand/build.py            # writes docs/brand/assets
    docs/brand/build.py --verify   # also measures the copies in the code
"""

import os
import re
import subprocess
import sys
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("MARATHON_ROOT", HERE.parent.parent))
ASSETS = HERE / "assets"
MASTER = ASSETS / "svg" / "marathon-mark.svg"
FONT = HERE.parent.parent / "marathon-fonts" / "source-sans-3" / "SourceSans3-Semibold.ttf"

TEAL_TOP, TEAL_BOTTOM = "#1de9b6", "#00bfa5"
INK, PAPER, BLACK = "#040404", "#f5f5f5", "#000000"

# Wordmark: caps, 0.32 em tracking (the Marathon Flash header), the face's
# own kerning pairs.
TRACKING = 0.32
WORD = "MARATHON"
# Proposed; see the guide's "Story".
TAGLINE = "Mainline Linux, built for the long run."


# ── The master ──────────────────────────────────────────────────────────

def read_master():
    svg = MASTER.read_text()
    circle = re.search(r'<circle id="disc" cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"', svg)
    d = re.search(r'<path id="m"[^>]*\bd="([^"]+)"', svg, re.S).group(1)
    return tuple(map(float, circle.groups())), d, path_points(d)


def path_points(d):
    """Absolute points of a path of straight segments (M L H V l h v z)."""
    pts, x, y = [], 0.0, 0.0
    for op, args in re.findall(r"([MLHVlhvZz])([^MLHVlhvZz]*)", d):
        nums = [float(n) for n in re.findall(r"-?[\d.]+", args)]
        if op in "Zz":
            continue
        step = 1 if op in "HVhv" else 2
        for i in range(0, len(nums), step):
            if op in "ML":
                x, y = nums[i], nums[i + 1]
            elif op == "l":
                x, y = x + nums[i], y + nums[i + 1]
            elif op == "H":
                x = nums[i]
            elif op == "h":
                x += nums[i]
            elif op == "V":
                y = nums[i]
            elif op == "v":
                y += nums[i]
            pts.append((x, y))
    return pts


def fmt(v):
    return f"{v:.3f}".rstrip("0").rstrip(".")


def poly_d(pts, dx=0.0, dy=0.0, k=1.0):
    return "M" + "L".join(f"{fmt(dx + x * k)} {fmt(dy + y * k)}" for x, y in pts) + "Z"


def circle_d(cx, cy, r):
    return (f"M{fmt(cx)} {fmt(cy - r)}A{fmt(r)} {fmt(r)} 0 1 1 {fmt(cx)} {fmt(cy + r)}"
            f"A{fmt(r)} {fmt(r)} 0 1 1 {fmt(cx)} {fmt(cy - r)}Z")


# ── The small cut ──────────────────────────────────────────────────────

def m_cut(cx, cy, w, h, stem, outer, inner, joint):
    """An M of the master's construction: stems `stem` wide, the outer V's
    point `outer` and the inner V's `inner` below the top, the inner edge
    meeting the stems `joint` below the top. Fractions of h."""
    x0, x1, y0, y1 = cx - w / 2, cx + w / 2, cy - h / 2, cy + h / 2
    return [(x0, y1), (x0, y0), (x0 + stem, y0), (cx, y0 + outer * h), (x1 - stem, y0),
            (x1, y0), (x1, y1), (x1 - stem, y1), (x1 - stem, y0 + joint * h),
            (cx, y0 + inner * h), (x0 + stem, y0 + joint * h), (x0 + stem, y1)]


# For 16-20 px: a bigger, heavier M on the 16 px pixel grid (6 units a
# pixel): 8 px wide, 6 px tall, 2 px stems, so the V still shows.
SMALL = m_cut(48, 48, 48, 36, 12, 0.55, 0.92, 0.30)


def small_d():
    return path_d(SMALL)


def path_d(pts):
    """The SVG path the code copies: absolute, on the 96 grid."""
    return "M" + " ".join(f"{fmt(x)} {fmt(y)}" for x, y in pts) + "z"


# ── Marks ──────────────────────────────────────────────────────────────

def svg_doc(w, h, body, defs=""):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{fmt(w)}" height="{fmt(h)}" '
            f'viewBox="0 0 {fmt(w)} {fmt(h)}">' + (f"<defs>{defs}</defs>" if defs else "")
            + body + "</svg>\n")


GRADIENT = (f'<linearGradient id="teal" x1="0" y1="0" x2="0" y2="1">'
            f'<stop offset="0" stop-color="{TEAL_TOP}"/><stop offset="1" stop-color="{TEAL_BOTTOM}"/>'
            f'</linearGradient>')


def mark_body(variant, disc, m, dx=0.0, dy=0.0, k=1.0):
    """The mark's elements, the disc at (dx, dy) scaled by k."""
    cx, cy, r = disc
    c = circle_d(dx + cx * k, dy + cy * k, r * k)
    md = poly_d(m, dx, dy, k)
    if variant == "colour":
        return f'<path d="{c}" fill="url(#teal)"/><path d="{md}" fill="{BLACK}"/>'
    if variant == "flat":
        return f'<path d="{c}" fill="{TEAL_TOP}"/><path d="{md}" fill="{BLACK}"/>'
    if variant == "epaper":
        return (f'<path d="{c}" fill="{BLACK}" shape-rendering="crispEdges"/>'
                f'<path d="{md}" fill="#ffffff" shape-rendering="crispEdges"/>')
    fill = {"ink": INK, "paper": PAPER, "glyph": "currentColor"}[variant]
    return f'<path d="{c}{md}" fill="{fill}" fill-rule="evenodd"/>'


def mark_svg(variant, disc, m):
    return svg_doc(96, 96, mark_body(variant, disc, m), GRADIENT if variant == "colour" else "")


# ── Wordmark ───────────────────────────────────────────────────────────

def kerning(font):
    pairs = {}
    gpos = font["GPOS"].table
    want = set(zip(WORD, WORD[1:]))
    for lookup in gpos.LookupList.Lookup:
        for st in lookup.SubTable:
            if lookup.LookupType == 9:
                st = st.ExtSubTable
            if getattr(st, "LookupType", lookup.LookupType) != 2:
                continue
            cov = st.Coverage.glyphs
            for a, b in want:
                if a not in cov or (a, b) in pairs:
                    continue
                if st.Format == 1:
                    for pv in st.PairSet[cov.index(a)].PairValueRecord:
                        if pv.SecondGlyph == b and pv.Value1:
                            pairs[(a, b)] = getattr(pv.Value1, "XAdvance", 0)
                else:
                    c1 = st.ClassDef1.classDefs.get(a, 0)
                    c2 = st.ClassDef2.classDefs.get(b, 0)
                    v = st.Class1Record[c1].Class2Record[c2].Value1
                    if v and getattr(v, "XAdvance", 0):
                        pairs[(a, b)] = v.XAdvance
    return pairs


def wordmark(cap):
    """(path d, width) of MARATHON with its cap height `cap`, baseline y=cap.
    The width runs from the M's left ink to the N's right ink: no trailing
    tracking, so a centred wordmark is centred."""
    font = TTFont(FONT)
    gs, cmap = font.getGlyphSet(), font.getBestCmap()
    upm, caph = font["head"].unitsPerEm, font["OS/2"].sCapHeight
    k = cap / caph
    kern = kerning(font)
    pen = SVGPathPen(gs, ntos=fmt)
    x, left, right = 0.0, None, 0.0
    for i, ch in enumerate(WORD):
        g = cmap[ord(ch)]
        glyph = gs[g]
        bounds = font["glyf"][g]
        if left is None:
            left = bounds.xMin
        glyph.draw(TransformPen(pen, (k, 0, 0, -k, (x - left) * k, cap)))
        right = x + bounds.xMax
        x += glyph.width + TRACKING * upm
        if i + 1 < len(WORD):
            x += kern.get((ch, WORD[i + 1]), 0)
    return pen.getCommands(), (right - left) * k


def line_of_text(text, size, face="Light"):
    """(path d, width) of a line of Source Sans 3 at `size` px, baseline y=0."""
    font = TTFont(HERE.parent.parent / "marathon-fonts" / "source-sans-3" / f"SourceSans3-{face}.ttf")
    gs, cmap = font.getGlyphSet(), font.getBestCmap()
    k = size / font["head"].unitsPerEm
    pen = SVGPathPen(gs, ntos=fmt)
    x = 0.0
    for ch in text:
        glyph = gs[cmap[ord(ch)]]
        glyph.draw(TransformPen(pen, (k, 0, 0, -k, x * k, 0)))
        x += glyph.width
    return pen.getCommands(), x * k


# ── Lockups ────────────────────────────────────────────────────────────
# Horizontal: the caps stand on the M's baseline at the M's height, a
# quarter of the disc (the clear space) after it. Stacked (the boot
# splash): cap height D/8, half the disc below it, centred.

def m_line(m):
    ys = [y for _, y in m]
    return min(ys), max(ys)


def lockup_horizontal(variant, disc, m, word_fill, k=1.0, dx=0.0, dy=0.0):
    top, base = m_line(m)
    d, w = wordmark((base - top) * k)
    body = (mark_body(variant, disc, m, dx, dy, k)
            + f'<path transform="translate({fmt(dx + 120 * k)} {fmt(dy + top * k)})" d="{d}" fill="{word_fill}"/>')
    return body, 120 * k + w


def lockup_horizontal_svg(variant, disc, m, word_fill):
    body, w = lockup_horizontal(variant, disc, m, word_fill)
    return svg_doc(w, 96, body, GRADIENT if variant == "colour" else "")


def lockup_stacked(variant, disc, m, word_fill):
    d, w = wordmark(12)
    width = max(96, w)
    body = (mark_body(variant, disc, m, (width - 96) / 2, 0)
            + f'<path transform="translate({fmt((width - w) / 2)} 144)" d="{d}" fill="{word_fill}"/>')
    return svg_doc(width, 156, body, GRADIENT if variant == "colour" else "")


# ── Rendering ──────────────────────────────────────────────────────────

def rsvg(svg_text, out, width=None, height=None, background=None):
    cmd = ["rsvg-convert"]
    if width:
        cmd += ["-w", str(width)]
    if height:
        cmd += ["-h", str(height)]
    if background:
        cmd += ["-b", background]
    png = subprocess.run(cmd, input=svg_text.encode(), capture_output=True, check=True).stdout
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(png)


def optimise(path):
    im = Image.open(path)
    im.save(path, optimize=True)


def one_bit(size, disc, m, scale_to=None, canvas=None, centre=None, word=None):
    """A true 1-bit render: no antialiasing, nothing an e-paper panel shows
    as grey speckle. Ink disc, paper M, on paper."""
    w, h = canvas or (size, size)
    im = Image.new("1", (w, h), 1)
    draw = ImageDraw.Draw(im)
    k = (scale_to or size) / 96
    ox, oy = centre if centre else (w / 2, h / 2)
    ox, oy = ox - 48 * k, oy - 48 * k
    cx, cy, r = disc
    draw.ellipse([ox + (cx - r) * k, oy + (cy - r) * k, ox + (cx + r) * k - 1, oy + (cy + r) * k - 1], fill=0)
    draw.polygon([(ox + x * k, oy + y * k) for x, y in m], fill=1)
    return im


def boot_svg(w, h, scale, disc, m, epaper=False):
    """The boot splash as Plymouth draws it: the 96 px disc at the device
    scale, 24 px above centre, the stacked lockup's wordmark under it."""
    D = 96 * scale
    cx, cy = w / 2, h / 2 - 24 * scale
    k = D / 96
    word_d, word_w = wordmark(12 * scale)
    bg = "#ffffff" if epaper else BLACK
    body = f'<rect width="{w}" height="{h}" fill="{bg}"/>'
    defs = GRADIENT
    if not epaper:
        r0, r1 = (48 - 4) * scale, (48 + 22) * scale
        defs += (f'<radialGradient id="halo" cx="{fmt(cx)}" cy="{fmt(cy)}" r="{fmt(r1)}" gradientUnits="userSpaceOnUse">'
                 f'<stop offset="{fmt(r0 / r1)}" stop-color="#1ce8b5" stop-opacity="0.55"/>'
                 f'<stop offset="{fmt((r0 + r1) / 2 / r1)}" stop-color="#1ce8b5" stop-opacity="0.18"/>'
                 f'<stop offset="1" stop-color="#1ce8b5" stop-opacity="0"/></radialGradient>')
        body += f'<circle cx="{fmt(cx)}" cy="{fmt(cy)}" r="{fmt(r1)}" fill="url(#halo)"/>'
    body += mark_body("epaper" if epaper else "colour", disc, m, cx - D / 2, cy - D / 2, k)
    body += (f'<path transform="translate({fmt(cx - word_w / 2)} {fmt(cy + D / 2 + 48 * scale)})" '
             f'd="{word_d}" fill="{BLACK if epaper else "#ffffff"}"/>')
    return svg_doc(w, h, body, defs)


# Panel and the splash's layout scale (marathon.script, shell/main.cpp
# plymouthDeviceScale): 2 upright from 1200 lines up. Plymouth itself runs at
# scale 1.
DEVICES = [
    ("oneplus-enchilada", 1080, 2280, 2, False),
    ("jolla-jp2601", 1032, 2272, 2, False),
    ("zinwa-q25", 720, 720, 1, False),
    ("hackberrypi-cm5", 720, 720, 1, False),
    ("purism-librem5", 720, 1440, 2, False),
    ("pine64-pinephone", 720, 1440, 2, False),
    ("raspberry-pi5-hdmi", 1920, 1080, 1, False),
    ("minimal-mp01", 600, 800, 1, True),
]


def social_svg(disc, m):
    k = 1.5
    _, w = lockup_horizontal("colour", disc, m, PAPER, k)
    lock, _ = lockup_horizontal("colour", disc, m, PAPER, k, (1280 - w) / 2, 282 - 48 * k)
    tag, tw = line_of_text(TAGLINE, 30)
    body = (f'<rect width="1280" height="640" fill="{INK}"/>' + lock
            + f'<path transform="translate({fmt((1280 - tw) / 2)} 432)" d="{tag}" fill="#9a9a9a"/>')
    return svg_doc(1280, 640, body, GRADIENT)


def build():
    disc, d, m = read_master()
    svg_dir, png_dir = ASSETS / "svg", ASSETS / "png"
    out = {}
    for v in ("colour", "flat", "ink", "paper", "epaper", "glyph"):
        name = "marathon-mark" if v == "colour" else f"marathon-mark-{v}"
        out[name] = mark_svg(v, disc, m)
    _, ww = wordmark(48)
    out["marathon-wordmark"] = svg_doc(ww, 48, f'<path d="{wordmark(48)[0]}" fill="{PAPER}"/>')
    out["marathon-wordmark-ink"] = svg_doc(ww, 48, f'<path d="{wordmark(48)[0]}" fill="{INK}"/>')
    out["marathon-lockup-horizontal"] = lockup_horizontal_svg("colour", disc, m, PAPER)
    out["marathon-lockup-horizontal-ink"] = lockup_horizontal_svg("ink", disc, m, INK)
    out["marathon-lockup-stacked"] = lockup_stacked("colour", disc, m, PAPER)
    out["marathon-lockup-stacked-ink"] = lockup_stacked("ink", disc, m, INK)
    for name, text in out.items():
        if name != "marathon-mark":  # the master is hand-kept
            (svg_dir / f"{name}.svg").write_text(text)

    out["marathon-mark-small"] = mark_svg("colour", disc, SMALL)
    out["marathon-mark-small-glyph"] = mark_svg("glyph", disc, SMALL)
    out["marathon-mark-small-epaper"] = mark_svg("epaper", disc, SMALL)
    for name in ("marathon-mark-small", "marathon-mark-small-glyph", "marathon-mark-small-epaper"):
        (svg_dir / f"{name}.svg").write_text(out[name])

    # Marathon Flash's desktop icon: the mark on an ink tile.
    app = ASSETS / "app"
    app.mkdir(exist_ok=True)
    flash = svg_doc(96, 96, f'<rect x="1" y="1" width="94" height="94" rx="21" fill="{INK}" stroke="#2a2a2b" stroke-width="1"/>'
                    + mark_body("colour", disc, m, 14, 14, 68 / 96), GRADIENT)
    (app / "marathon-flash-icon.svg").write_text(flash)
    for s in (32, 48, 128, 256, 512, 1024):
        rsvg(flash, app / f"marathon-flash-icon-{s}.png", s, s)
    subprocess.run(["magick"] + [str(app / f"marathon-flash-icon-{s}.png") for s in (32, 48, 256)]
                   + [str(app / "marathon-flash-icon.ico")], check=True)

    master = MASTER.read_text()
    # Marks at the launcher and app sizes.
    # 16 and 20 px take the small cut.
    sized = lambda s, v: out[("marathon-mark-small" if s <= 20 else "marathon-mark") + v]
    for s in (16, 20, 24, 32, 48, 64, 96, 128, 256, 512, 1024):
        rsvg(sized(s, ""), png_dir / f"marathon-mark-{s}.png", s, s)
    for s in (16, 20, 24, 32, 48):
        rsvg(sized(s, "-glyph").replace("currentColor", "#ffffff"),
             png_dir / f"marathon-mark-glyph-white-{s}.png", s, s)
        rsvg(sized(s, "-glyph").replace("currentColor", INK),
             png_dir / f"marathon-mark-glyph-ink-{s}.png", s, s)
    for name in ("marathon-lockup-horizontal", "marathon-lockup-horizontal-ink"):
        rsvg(out[name], png_dir / f"{name}-1200.png", 1200)
    for name in ("marathon-lockup-stacked", "marathon-lockup-stacked-ink"):
        rsvg(out[name], png_dir / f"{name}-600.png", None, 600)

    # Web: favicons, touch and manifest icons.
    web = ASSETS / "web"
    web.mkdir(exist_ok=True)
    (web / "favicon.svg").write_text(master)
    for s in (16, 32, 48, 192, 512):
        rsvg(sized(s, ""), web / f"favicon-{s}.png", s, s)
    subprocess.run(["magick"] + [str(web / f"favicon-{s}.png") for s in (16, 32, 48)]
                   + [str(web / "favicon.ico")], check=True)
    tile = lambda pad: svg_doc(96, 96, f'<rect width="96" height="96" fill="{INK}"/>'
                               + mark_body("colour", disc, m, pad, pad, (96 - 2 * pad) / 96), GRADIENT)
    rsvg(tile(14), web / "apple-touch-icon-180.png", 180, 180)
    rsvg(tile(19.2), web / "icon-maskable-512.png", 512, 512)

    # Social preview.
    rsvg(social_svg(disc, m), ASSETS / "social" / "github-social-preview-1280x640.png", 1280, 640)

    # Boot splash references, one per panel.
    for name, w, h, scale, epaper in DEVICES:
        path = ASSETS / "boot" / f"boot-{name}-{w}x{h}.png"
        rsvg(boot_svg(w, h, scale, disc, m, epaper), path, w, h)
        if epaper:
            Image.open(path).convert("L").point(lambda p: 255 if p > 127 else 0).convert("1").save(path)

    # E-paper: true 1-bit marks.
    ep = ASSETS / "epaper"
    ep.mkdir(exist_ok=True)
    for s in (32, 48, 64, 96, 128):
        one_bit(s, disc, m).save(ep / f"marathon-mark-1bit-{s}.png")

    for p in ASSETS.rglob("*.png"):
        optimise(p)
    return disc, m


# ── Verification: the copies in the code against the master ────────────

JSX_M = re.compile(r'"(M10 43V13[^"]*)"')
QML_PATH = re.compile(r'"(M[\d.]+ [\d.]+[^"]*z)"')
WORDMARK_CAP = 30  # the M's height on the 96 grid: MarathonWordmark.qml's units


def verify(disc, m):
    ok = True

    def check(rel, same, what=""):
        nonlocal ok
        ok &= same
        print(f"  {'same' if same else 'DIFFERS'}  {rel}{what}")

    def read(rel):
        p = ROOT / rel
        if not p.exists():
            print(f"  skip {rel} (not checked out)")
            return None
        return p.read_text()

    want, small = m, SMALL
    pts = lambda d: [(round(x, 3), round(y, 3)) for x, y in path_points(d)]
    rnd = lambda ps: [(round(x, 3), round(y, 3)) for x, y in ps]

    qml = read("marathon-silica/Marathon/Silica/MarathonMark.qml")
    if qml is not None:
        found = [pts(d) for d in QML_PATH.findall(qml)]
        check("MarathonMark.qml", rnd(want) in found and rnd(small) in found, " (mark, small cut)")
    word = read("marathon-silica/Marathon/Silica/MarathonWordmark.qml")
    if word is not None:
        check("MarathonWordmark.qml", f'"{wordmark(WORDMARK_CAP)[0]}"' in word, " (outlines)")
    rs = read("crates/marathon-flash-gui/src/ui.rs")
    if rs is not None:
        table = re.search(r"const M: \[\(f32, f32\); 12\] = \[(.*?)\];", rs, re.S)
        got = [(float(a), float(b)) for a, b in re.findall(r"\((\d+)\., (\d+)\.\)", table.group(1) if table else "")]
        check("ui.rs", rnd(got) == rnd(want), " (M points)")
        check("ui.rs", f'"{wordmark(WORDMARK_CAP)[0]}"' in rs, " (wordmark outlines)")
    for rel in ("docs/redesign/marathonos/project/design-system/ds-foundations.jsx",
                "docs/redesign/marathonos/project/screens-shell.jsx",
                "docs/redesign/marathonos/project/site/Marathon OS - Website.html"):
        text = read(rel)
        if text is not None:
            found = JSX_M.findall(text)
            check(rel, bool(found) and all(rnd([(x + 20, y + 20) for x, y in pts(d)]) == rnd(want) for d in found))
    # Plymouth's PNGs, made by build-marathon-logo.py from the master: the
    # M's ink box against the master's.
    theme = ROOT / "packaging/packages/marathon-plymouth-theme"
    for name, k in (("marathon-logo.png", 1), ("marathon-logo@2x.png", 2)):
        if (theme / name).exists():
            got, exp = m_box(Image.open(theme / name)), master_box(disc, m, 96 * k, 200 * k)
            check(f"plymouth {name}", all(abs(g - e) <= 0.5 for g, e in zip(got, exp)), f" M box {got} vs {exp}")
    return ok


def m_box(im):
    im = im.convert("RGBA")
    px = im.load()
    xs, ys = [], []
    for y in range(im.height):
        for x in range(im.width):
            r, g, b, a = px[x, y]
            if a > 200 and r + g + b < 120:
                xs.append(x)
                ys.append(y)
    return min(xs), min(ys), max(xs) + 1, max(ys) + 1


def master_box(disc, m, d_px, canvas):
    k = d_px / 96
    o = (canvas - d_px) / 2
    xs = [o + x * k for x, _ in m]
    ys = [o + y * k for _, y in m]
    return tuple(round(v, 2) for v in (min(xs), min(ys), max(xs), max(ys)))


if __name__ == "__main__":
    disc, m = build()
    if "--verify" in sys.argv:
        print("verify:")
        sys.exit(0 if verify(disc, m) else 1)
