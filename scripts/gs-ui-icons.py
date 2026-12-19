#!/usr/bin/env python3
"""Builds Gradespace PDF's UI icons (crates/ui-egui/icons/*.svg) in one style: soft duotone.

Adapted from Gradespace Write's and Gradespace Sheets' scripts/gs-ui-icons.py, so the apps draw one icon family.
Most icons are Phosphor Icons duotone (MIT, https://phosphoricons.com), adapted: the outline takes the interface
ink (currentColor), and Phosphor's fill layer (raised to 30 %) becomes the `accent` part, which the app tints with
the theme's accent. Small control glyphs (chevrons, check, close, plus, minus) use Phosphor's regular weight, which
is the duotone outline without its fill: at 10 px a filled triangle or a tinted square behind a check reads as
noise. Where Phosphor has nothing that fits, the icon is drawn here on the same 256 grid: 16-unit strokes with
round caps and joins, turned into filled outlines as Phosphor's are, and the same 30 % accent fill. A few icons
get a badge (plus, check, cross, arrow) in the bottom-right corner, cut out of the base icon.

The file names are the names the app and the shared framework's catalogue ask for (Lucide-style names such as
`file-text`, and catalogue names such as `zoom_in`); `crates/ui-egui/src/icons.rs` maps them to these files.
No sparkle, magic wand or four-point star icon is used anywhere (BANNED below); AI uses the robot.

    uv run --with skia-pathops --with fonttools scripts/gs-ui-icons.py PHOSPHOR_CORE_DIR

where PHOSPHOR_CORE_DIR is the core package's folder that holds `assets/` (phosphor-icons/core 2.1.1). Writes the
icons, `crates/ui-egui/icons/MAPPING.md` and the `crates/ui-egui/icons/*.svg` entries of ATTRIBUTION.toml (then
run `cargo xtask assets --write` to regenerate ATTRIBUTION.md).
"""

import hashlib
import re
import sys
from pathlib import Path

import pathops
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.svgLib.path import parse_path

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "crates/ui-egui/icons"
SOFT = "0.3"  # our fill opacity (Phosphor draws 0.2; 0.3 reads in dark mode)
BANNED = {"sparkle", "magic-wand", "star-four", "lightning-a", "shooting-star"}

# ---------------------------------------------------------------------------------------------------------------
# Paths


def path_of(d, dx=0.0, dy=0.0, scale=1.0, mirror=False):
    path = pathops.Path()
    pen = path.getPen()
    if mirror:
        pen = TransformPen(pen, (-1, 0, 0, 1, 256, 0))
    if dx or dy or scale != 1.0:
        pen = TransformPen(pen, (scale, 0, 0, scale, dx, dy))
    parse_path(d, pen)
    path.fillType = pathops.FillType.WINDING
    return pathops.simplify(path, fix_winding=True) if mirror else path


def d_of(path):
    pen = SVGPathPen(None, ntos=lambda v: ("%.2f" % v).rstrip("0").rstrip("."))
    path.draw(pen)
    return pen.getCommands()


def stroked(d, width=16.0):
    path = path_of(d)
    path.stroke(width, pathops.LineCap.ROUND_CAP, pathops.LineJoin.ROUND_JOIN, 4)
    path.convertConicsToQuads()
    return pathops.simplify(path, fix_winding=True)


def union(paths):
    out = pathops.Path()
    for p in paths:
        out = pathops.op(out, p, pathops.PathOp.UNION, fix_winding=True)
    return out


def minus(a, b):
    return pathops.op(a, b, pathops.PathOp.DIFFERENCE, fix_winding=True)


def rect(x, y, w, h, r=8):
    if r == 0:
        return f"M{x} {y} H{x + w} V{y + h} H{x} Z"
    return (f"M{x + r} {y} H{x + w - r} A{r} {r} 0 0 1 {x + w} {y + r} V{y + h - r} A{r} {r} 0 0 1 {x + w - r} {y + h} "
            f"H{x + r} A{r} {r} 0 0 1 {x} {y + h - r} V{y + r} A{r} {r} 0 0 1 {x + r} {y} Z")


def circle(cx, cy, r):
    return f"M{cx - r} {cy} A{r} {r} 0 1 0 {cx + r} {cy} A{r} {r} 0 1 0 {cx - r} {cy} Z"


# An icon is a list of parts: (kind, path, colour, opacity); kind is "accent", "ink" or "fixed".


def phosphor(name, weight="duotone", mirror=False):
    assert name not in BANNED, name
    text = (PHOSPHOR / weight / (f"{name}-duotone.svg" if weight == "duotone" else f"{name}.svg")).read_text()
    parts = []
    for attrs in re.findall(r"<path ([^>]*)/>", text):
        d = re.search(r'\bd="([^"]*)"', attrs).group(1)
        kind = "accent" if 'opacity="0.2"' in attrs else "ink"
        parts.append([kind, path_of(d, mirror=mirror), None, SOFT if kind == "accent" else None])
    return parts


def drawn(strokes, fills=(), fixed=()):
    """Strokes in the ink, fills in the soft accent, fixed (d, colour, stroke?) parts."""
    parts = [["accent", union([path_of(f) for f in fills]), None, SOFT]] if fills else []
    parts.append(["ink", union([stroked(s) for s in strokes]), None, None])
    for d, colour, is_stroke in fixed:
        parts.append(["fixed", stroked(d) if is_stroke else path_of(d), colour, None])
    return parts


def dots(points, r=10):
    return [["ink", union([path_of(circle(x, y, r)) for x, y in points]), None, None]]


BADGE = (192, 192)
BADGE_GLYPHS = {
    "plus": ["M192 164 V220", "M164 192 H220"],
    "minus": ["M164 192 H220"],
    "check": ["M166 194 L184 212 L218 174"],
    "x": ["M170 170 L214 214", "M214 170 L170 214"],
    "right": ["M164 192 H218", "M196 170 L218 192 L196 214"],
    "left": ["M220 192 H166", "M188 170 L166 192 L188 214"],
    "up": ["M192 220 V166", "M170 188 L192 166 L214 188"],
    "down": ["M192 164 V218", "M170 196 L192 218 L214 196"],
}


def badge(parts, glyph, colour=None):
    """`parts` with a round hole in the bottom-right corner and `glyph` drawn in it, in the ink or `colour`."""
    hole = path_of(circle(*BADGE, 60))
    out = [[k, minus(p, hole), c, o] for k, p, c, o in parts]
    mark = union([stroked(s) for s in BADGE_GLYPHS[glyph]])
    out.append(["fixed" if colour else "ink", mark, colour, None])
    return out


# ---------------------------------------------------------------------------------------------------------------
# Our own drawings, on the 256 grid


def scan_corners():
    return ["M40 80 V48 A8 8 0 0 1 48 40 H80", "M176 40 H208 A8 8 0 0 1 216 48 V80", "M216 176 V208 A8 8 0 0 1 208 216 H176",
            "M80 216 H48 A8 8 0 0 1 40 208 V176"]


def file_outline(x0=76, y0=68, w=104, h=120, fold=32):
    """A page with a folded top-right corner (outline, and its body as a fill)."""
    x1, y1 = x0 + w, y0 + h
    outline = f"M{x1 - fold} {y0} H{x0 + 8} A8 8 0 0 0 {x0} {y0 + 8} V{y1 - 8} A8 8 0 0 0 {x0 + 8} {y1} H{x1 - 8} A8 8 0 0 0 {x1} {y1 - 8} V{y0 + fold} Z"
    corner = f"M{x1 - fold} {y0} V{y0 + fold} H{x1}"
    return outline, corner


def scan_page():
    """Enhance scanned file: a page inside scan corners."""
    page, corner = file_outline()
    return drawn(scan_corners() + [page, corner], [page])


def scan_text():
    """Recognise text (OCR): text lines inside scan corners."""
    return drawn(scan_corners() + ["M84 96 H172", "M84 128 H172", "M84 160 H136"], [rect(72, 80, 112, 96, 8)])


def text_select():
    """Select text / correct recognised text: text lines inside a dashed selection."""
    dashed = ["M40 64 V48 A8 8 0 0 1 48 40 H64", "M104 40 H152", "M192 40 H208 A8 8 0 0 1 216 48 V64", "M216 104 V152",
              "M216 192 V208 A8 8 0 0 1 208 216 H192", "M152 216 H104", "M64 216 H48 A8 8 0 0 1 40 208 V192", "M40 152 V104"]
    return drawn(dashed + ["M84 96 H172", "M84 128 H172", "M84 160 H140"], [rect(40, 40, 176, 176, 8)])


def columns3():
    box = rect(32, 40, 192, 176, 12)
    return drawn([box, "M96 40 V216", "M160 40 V216"], [rect(96, 40, 64, 176, 0)])


def rows3():
    box = rect(32, 40, 192, 176, 12)
    return drawn([box, "M32 99 H224", "M32 157 H224"], [rect(32, 99, 192, 58, 0)])


def thickness():
    """Line thickness: three lines, thin to thick; the thickest is a soft-filled bar."""
    return drawn(["M40 60 H216", rect(40, 152, 176, 56, 16)], [rect(40, 152, 176, 56, 16)]) + [
        ["ink", stroked("M40 108 H216", 24), None, None]]


DRAWN = {
    "file-scan": scan_page,
    "scan-text": scan_text,
    "text-select": text_select,
    "columns-3": columns3,
    "rows-3": rows3,
    "adjustments": thickness,
}


# ---------------------------------------------------------------------------------------------------------------
# Every icon: a Phosphor name, or a function building its parts. MAPPING.md is written from this table. The key
# is the file name.


def P(name, how=None):
    return ("phosphor", name, how)


def M(name):
    """Phosphor duotone mirrored left to right."""
    return ("mirror", name, None)


def R(name):
    """Phosphor's regular weight: the outline alone, for small control glyphs."""
    return ("regular", name, None)


def B(base, glyph, colour=None):
    return ("badge", base, (glyph, colour))


def D(note=""):
    return ("drawn", None, note)


MAP = {
    # The app's own names (Lucide names it shipped before; assets/icons/)
    "a-large-small": P("text-aa"), "accessibility": P("person-arms-spread"), "arrow-up-right": P("arrow-up-right"),
    "badge-check": P("seal-check"), "bell": P("bell"), "book-open": P("book-open"), "bookmark-plus": B("bookmark-simple", "plus"),
    "braces": P("brackets-curly"), "compass": P("compass"), "monitor": P("monitor"), "camera": P("camera"), "check-circle-2": P("check-circle"), "chevrons-down": R("caret-double-down"),
    "chevrons-up": R("caret-double-up"), "circle-check": P("check-circle"), "circle-help": P("question"), "circle-x": P("x-circle"),
    "clipboard-paste": P("clipboard"), "clock-3": P("clock"), "cloud-upload": P("cloud-arrow-up"), "code-xml": P("code"),
    "columns-2": P("square-split-horizontal"), "columns-3": D("a box in three columns"), "copy-plus": B("copy", "plus"),
    "ellipsis-vertical": P("dots-three-circle-vertical"), "file-check": B("file", "check"), "file-code": P("file-code"),
    "file-down": P("file-arrow-down"), "file-input": B("file", "left"), "file-lock-2": P("file-lock"), "file-minus": P("file-minus"),
    "file-output": B("file", "right"), "file-pen-line": P("note-pencil"), "file-plus-2": P("file-plus"),
    "file-scan": D("a page inside scan corners"), "file-search": P("file-magnifying-glass"), "file-spreadsheet": P("file-xls"),
    "file-symlink": P("file-html"), "file-text": P("file-text"), "file-x": P("file-x"), "files": P("files"), "film": P("film-strip"),
    "filter": P("funnel"), "flip-horizontal-2": P("flip-vertical"), "flip-vertical-2": P("flip-horizontal"), "folder-plus": P("folder-plus"),
    "freehand-highlighter": P("marker-circle"), "git-compare": P("git-diff"), "hash": P("hash"), "heading": P("text-h"),
    "highlighter": P("highlighter"), "image-plus": B("image", "plus"), "languages": P("translate"), "list-checks": P("list-checks"),
    "maximize": P("corners-out"), "message-circle-reply": B("chat-circle", "left"), "message-square-plus": B("chat-centered", "plus"),
    "message-square-quote": P("chat-teardrop-text"), "message-square-text": P("chat-centered-text"), "messages-square": P("chats"),
    "mic": P("microphone"), "minimize": P("corners-in"), "minimize-2": P("arrows-in-simple"), "move-horizontal": P("arrows-horizontal"),
    "move-right": P("arrow-right"), "panel-left": P("sidebar-simple"), "panel-right": M("sidebar-simple"), "paperclip": P("paperclip"),
    "pen-line": P("pencil-line"), "pin-off": P("push-pin-slash"), "presentation": P("presentation"), "printer": P("printer"),
    "replace": P("swap"), "reply": P("arrow-bend-up-left"), "rows-3": D("a box in three rows"), "scan-text": D("text lines inside scan corners"),
    "send": P("paper-plane-tilt"), "settings-2": P("sliders-horizontal"), "share-2": P("share-network"), "shield-check": P("shield-check"),
    "signature": P("signature"), "square-dashed-mouse-pointer": P("bounding-box"), "square-terminal": P("terminal-window"),
    "squares-subtract": P("subtract-square"), "sticky-note": P("note"), "tag": P("tag"), "text-cursor-input": P("textbox"),
    "text-select": D("text lines inside a dashed selection"), "trash-2": P("trash"), "triangle-alert": P("warning"), "type": P("text-t"),
    "user-round": P("user"), "wrench": P("wrench"),
    # The shared framework's catalogue names
    "adjustments": D("line thickness: thin, medium and thick lines"), "arrow-left": P("arrow-left"), "bandage": P("bandaids"),
    "blend": P("drop-half"), "bookmark": P("bookmark-simple"), "brush_cleaning": P("broom"), "check": R("check"),
    "chevron_down": R("caret-down"), "chevron_left": R("caret-left"), "chevron_right": R("caret-right"), "chevron_up": R("caret-up"),
    "chevrons_left": R("caret-double-left"), "chevrons_right": R("caret-double-right"), "circle": P("circle"), "clock": P("clock"),
    "close": R("x"), "cloud": P("cloud"), "copy": P("copy"), "crop": P("crop"), "ellipse_dashed": P("circle-dashed"), "eraser": P("eraser"),
    "eye": P("eye"), "eye_off": P("eye-slash"), "folder": P("folder"), "folder_open": P("folder-open"), "funnel": P("funnel"),
    "gauge": P("gauge"), "grid": P("grid-four"), "hand": P("hand"), "image": P("image"), "info": P("info"), "layers": P("stack"),
    "layout_grid": P("squares-four"), "link": P("link"), "list": P("list"), "list_numbered": P("list-numbers"), "lock": P("lock"),
    "lock_open": P("lock-open"), "maximize_2": P("arrows-out-simple"), "minus": R("minus"), "moon": P("moon"), "more": P("dots-three-circle"),
    "mouse_pointer_2": P("cursor"), "new_file": P("file-plus"), "note": P("note"), "open": P("folder-open"), "palette": P("palette"),
    "panel_left": P("sidebar-simple"), "panel_right": M("sidebar-simple"), "pencil": P("pencil-simple"), "pentagon": P("pentagon"),
    "pin": P("push-pin"), "plus": R("plus"), "pointer": P("cursor"), "rectangle": P("rectangle"), "redo": P("arrow-u-up-right"),
    "rotate_ccw": P("arrow-counter-clockwise"), "rotate_cw": P("arrow-clockwise"), "ruler": P("ruler"), "save": P("floppy-disk"),
    "scan": P("scan"), "scissors": P("scissors"), "search": P("magnifying-glass"), "settings": P("gear"), "spline": P("wave-sine"),
    "square": P("square"), "stamp": P("stamp"), "sun": P("sun"), "swap_horizontal": P("arrows-left-right"),
    "swap_vertical": P("arrows-down-up"), "target": P("target"), "text_strikethrough": P("text-strikethrough"),
    "text_underline": P("text-underline"), "undo": P("arrow-u-up-left"), "warning": P("warning"),
    "zoom_in": P("magnifying-glass-plus"), "zoom_out": P("magnifying-glass-minus"),
    # Settings and AI
    "appearance": P("circle-half"), "robot": P("robot"),
}

# Mappings that are a judgement call; MAPPING.md lists them for review.
UNCERTAIN = {
    "file-input": "Import (create from file, import comments or form data): Phosphor has no file-import, so a file with a left (inward) arrow badge.",
    "file-output": "Export (measurements, comments, form data): Phosphor has no file-export, so a file with a right (outward) arrow badge.",
    "file-pen-line": "Phosphor has no file with a pen; `note-pencil` (a page with a pencil) is the closest.",
    "file-spreadsheet": "`file-xls` carries the letters XLS, which may be busy at 16 px; `file-csv` or a table would also work.",
    "file-symlink": "Used for Export to HTML, so drawn by meaning (`file-html`, with the letters HTML) rather than as Lucide's linked file.",
    "message-square-quote": "Callout annotation: Phosphor has no quote bubble; the teardrop bubble with text keeps it apart from `message-square-text`.",
    "message-circle-reply": "A round bubble with a left-arrow badge; Lucide draws the reply arrow inside the bubble.",
    "square-dashed-mouse-pointer": "Set page boxes: `bounding-box` (a frame with handles) by meaning, not Lucide's dashed square with a pointer.",
    "freehand-highlighter": "`marker-circle` (a marker drawing a loop) to tell it apart from `highlighter`.",
    "spline": "Used for both Squiggly underline and Polyline; `wave-sine` suits the squiggle better than the polyline.",
    "adjustments": "Only used for Line thickness, so drawn as lines of growing thickness rather than generic sliders.",
    "target": "Used for the Fill & Sign 'Dot' item; Phosphor `target` has an arrow in it, `dot-outline` might read better as a dot.",
    "bandage": "Repaired-file notice: Phosphor `bandaids` (two crossed plasters).",
    "rectangle": "Used for Redact; a plain rectangle, as the catalogue name says (a filled black box would say redaction more clearly).",
    "triangle-alert": "Kept in the ink and accent like every icon; if the code tints notices by tone that still works, but there is no fixed warning colour.",
    "columns-2": "Used for Two-page view and Split; `square-split-horizontal` (a box split into two side by side).",
    "file-scan": "Drawn: Phosphor has no scanned-file icon.",
    "more": "`dots-three-circle`: plain `dots-three` has a pill-shaped fill that reads as a button; the circle reads as a control.",
    "ellipsis-vertical": "`dots-three-circle-vertical`, for the same reason as `more`.",
    "maximize_2": "`arrows-out-simple`: its fill is the whole square, heavier than most of the set.",
    "minimize-2": "`arrows-in-simple`: its fill is the whole square, heavier than most of the set.",
}


def build(name):
    kind, base, how = MAP[name]
    if kind == "phosphor":
        return phosphor(base)
    if kind == "mirror":
        return phosphor(base, mirror=True)
    if kind == "regular":
        return phosphor(base, weight="regular")
    if kind == "badge":
        return badge(phosphor(base), *how)
    return DRAWN[name]()


def svg(parts):
    rows = []
    for kind, path, colour, opacity in parts:
        d = d_of(path)
        if not d:
            continue
        cls = {"accent": ' class="accent"', "fixed": ' class="fixed"', "ink": ""}[kind]
        fill = colour or ("#1E6FD9" if kind == "accent" else "currentColor")
        op = f' opacity="{opacity}"' if opacity else ""
        rows.append(f'  <path d="{d}" fill="{fill}"{cls}{op}/>')
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="20" height="20">\n' + "\n".join(rows) + "\n</svg>\n"


def main():
    global PHOSPHOR
    PHOSPHOR = Path(sys.argv[1]) / "assets"
    for name, (kind, base, _) in MAP.items():
        assert base not in BANNED, name
        assert not any(b in name for b in ("sparkle", "magic", "wand", "star-four")), name
    ICONS.mkdir(exist_ok=True)
    for old in ICONS.glob("*.svg"):
        if old.stem not in MAP:
            old.unlink()
    names = sorted(MAP)
    for name in names:
        (ICONS / f"{name}.svg").write_text(svg(build(name)))
    write_mapping(names)
    write_attribution(names)


def source_of(name):
    kind, base, how = MAP[name]
    if kind == "drawn":
        return "drawn" + (f" ({how})" if how else ""), "Gradespace Ltd, original"
    if kind == "badge":
        glyph, colour = how
        return f"`{base}` with a {glyph} badge" + (" in a fixed colour" if colour else ""), "Phosphor Icons (MIT), adapted"
    if kind == "regular":
        return f"`{base}` (regular weight, no accent)", "Phosphor Icons (MIT), adapted"
    if kind == "mirror":
        return f"`{base}`, mirrored", "Phosphor Icons (MIT), adapted"
    return f"`{base}`", "Phosphor Icons (MIT), adapted"


def source_file(name):
    kind, base, _ = MAP[name]
    return f"assets/regular/{base}.svg" if kind == "regular" else f"assets/duotone/{base}-duotone.svg"


def write_mapping(names):
    rows = ["# Icon mapping", "",
            "Each UI icon file, and where its drawing comes from. Built by `scripts/gs-ui-icons.py` (soft duotone: Phosphor Icons",
            "duotone 2.1.1, MIT, adapted; our own drawings on the same 256 grid). Licence: `LICENSE-phosphor.txt`.", "",
            "The file names are the names the app asks for: the Lucide names it shipped in `assets/icons/`, and the",
            "shared framework's catalogue names (snake_case). Small control glyphs use Phosphor's regular weight with no",
            "accent part, as in Gradespace Sheets.", "",
            "| Icon | Phosphor | Source |", "| --- | --- | --- |"]
    for name in names:
        how, who = source_of(name)
        rows.append(f"| `{name}` | {how} | {who} |")
    rows += ["", "## Uncertain mappings", "",
             "Mappings that are a judgement call, for review. Change the entry in `MAP` in `scripts/gs-ui-icons.py` and rerun it.", "",
             "| Icon | Why |", "| --- | --- |"]
    rows += [f"| `{k}` | {v} |" for k, v in sorted(UNCERTAIN.items())]
    (ICONS / "MAPPING.md").write_text("\n".join(rows) + "\n")


def entry(name):
    rel = f"crates/ui-egui/icons/{name}.svg"
    sha = hashlib.sha256((ROOT / rel).read_bytes()).hexdigest()
    kind, base, _ = MAP[name]
    if kind == "drawn":
        title = f"Gradespace PDF UI icon \"{name}\" (soft duotone, original)"
        author, source = "Gradespace Ltd", "Original for Gradespace PDF, drawn in scripts/gs-ui-icons.py"
        licence, licence_file = "MIT OR Apache-2.0", "LICENSE-MIT"
    else:
        how, _ = source_of(name)
        title = f"Phosphor icon \"{base}\" (adapted to soft duotone as \"{name}\")"
        author = "Phosphor Icons (Helena Zhang, Tobias Fried)"
        source = (f"https://github.com/phosphor-icons/core (2.1.1, {source_file(name)}), adapted by Gradespace Ltd in "
                  f"scripts/gs-ui-icons.py: {how.replace('`', '')}")
        licence, licence_file = "MIT", "crates/ui-egui/icons/LICENSE-phosphor.txt"
    return "\n".join(["[[asset]]", f'path = "{rel}"', f"title = {toml_str(title)}", f"author = {toml_str(author)}",
                      f"source = {toml_str(source)}", f'licence = "{licence}"', f'licence_file = "{licence_file}"', 'kind = "icon"',
                      'usage = "UI icon, embedded via crates/ui-egui/src/icons.rs"', f'sha256 = "{sha}"'])


def toml_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def write_attribution(names):
    """Replace the crates/ui-egui/icons/*.svg entries of ATTRIBUTION.toml, placed after the last assets/icons/ entry."""
    path = ROOT / "ATTRIBUTION.toml"
    text = path.read_text()
    blocks = re.split(r"\n(?=\[\[)", text)
    blocks = [b for b in blocks if 'path = "crates/ui-egui/icons/' not in b]
    last = max(i for i, b in enumerate(blocks) if 'path = "assets/icons/' in b)
    ours = [entry(n) + "\n" for n in names]
    if not blocks[last].endswith("\n"):
        blocks[last] += "\n"
    blocks[last + 1:last + 1] = ours
    path.write_text("\n".join(blocks))


if __name__ == "__main__":
    main()
