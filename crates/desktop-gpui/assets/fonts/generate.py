"""Builds the VJump Sans and VJump Mono static TTFs checked in beside this script.

GPUI resolves fallback fonts only in the system collection on Windows, so an embedded
Kanit fallback would be skipped. Kanit's Thai glyphs are therefore merged into the Latin
families that the React UI loads.

Run after `pnpm -C ui install`, with `fonttools` and `brotli` installed:

    python crates/desktop-gpui/assets/fonts/generate.py
"""

import shutil
import tempfile
from pathlib import Path

from fontTools.merge import Merger, Options
from fontTools.subset import Options as SubsetOptions
from fontTools.subset import Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

OUT = Path(__file__).resolve().parent
MODULES = OUT.parents[3] / "ui" / "node_modules"

SANS_WEIGHTS = [(400, "Regular"), (500, "Medium"), (600, "SemiBold"), (700, "Bold")]
MONO_WEIGHTS = [(400, "Regular"), (500, "Medium")]

FAMILIES = [
    ("VJump Sans", "plus-jakarta-sans", ["latin", "latin-ext"], SANS_WEIGHTS),
    # symbols2 carries the box and block characters that progress bars print.
    ("VJump Mono", "geist-mono", ["latin", "latin-ext", "symbols2"], MONO_WEIGHTS),
]

LICENCES = [
    ("OFL-PlusJakartaSans.txt", "@fontsource-variable/plus-jakarta-sans/LICENSE"),
    ("OFL-GeistMono.txt", "@fontsource-variable/geist-mono/LICENSE"),
    ("OFL-Kanit.txt", "@fontsource/kanit/LICENSE"),
]


def rename(font, family, style, weight):
    """Gives DirectWrite one typographic family with distinct weights."""
    table = font["name"]
    table.names = []
    ribbi = style in ("Regular", "Bold")
    postscript = f"{family.replace(' ', '')}-{style}"
    entries = {
        1: family if ribbi else f"{family} {style}",
        2: style if ribbi else "Regular",
        3: postscript,
        4: f"{family} {style}",
        6: postscript,
        16: family,
        17: style,
    }
    for name_id, text in entries.items():
        table.setName(text, name_id, 3, 1, 0x409)
    os2 = font["OS/2"]
    os2.usWeightClass = weight
    # Keep USE_TYPO_METRICS and set exactly one of REGULAR or BOLD.
    os2.fsSelection = (os2.fsSelection & ~0b1100001) | (
        0b0100000 if style == "Bold" else 0b1000000
    )
    font["head"].macStyle = (font["head"].macStyle & ~0b11) | (
        0b01 if style == "Bold" else 0
    )


def copy_line_metrics(source, target):
    """Kanit's taller box must not move the Latin baseline away from the web layout."""
    for name in ("ascent", "descent", "lineGap"):
        setattr(target["hhea"], name, getattr(source["hhea"], name))
    for name in ("sTypoAscender", "sTypoDescender", "sTypoLineGap"):
        setattr(target["OS/2"], name, getattr(source["OS/2"], name))


def drop_known(font, known):
    """Keeps only the characters no earlier part has, as CSS picks fonts per character.

    The merger would otherwise substitute a later part's space into Latin text.
    """
    options = SubsetOptions()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    subsetter = Subsetter(options)
    subsetter.populate(unicodes=set(font.getBestCmap()) - known)
    subsetter.subset(font)


def build(family, package, subsets, weights, work):
    for weight, style in weights:
        parts = []
        known = set()
        for subset in subsets:
            source = (
                MODULES
                / "@fontsource-variable"
                / package
                / "files"
                / f"{package}-{subset}-wght-normal.woff2"
            )
            font = instancer.instantiateVariableFont(
                TTFont(source), {"wght": weight}
            )
            font.flavor = None
            for tag in ("STAT", "DSIG"):
                if tag in font:
                    del font[tag]
            drop_known(font, known)
            known |= set(font.getBestCmap())
            part = work / f"{package}-{subset}-{weight}.ttf"
            font.save(part)
            parts.append(part)
        kanit = TTFont(
            MODULES / "@fontsource" / "kanit" / "files" / f"kanit-thai-{weight}-normal.woff2"
        )
        kanit.flavor = None
        drop_known(kanit, known)
        part = work / f"kanit-thai-{weight}.ttf"
        kanit.save(part)
        parts.append(part)

        options = Options()
        options.drop_tables = [
            "vmtx",
            "vhea",
            "MATH",
            "meta",
            "gasp",
            "prep",
            "fpgm",
            "cvt ",
        ]
        merged = Merger(options=options).merge([str(part) for part in parts])
        primary = TTFont(parts[0])
        rename(merged, family, style, weight)
        copy_line_metrics(primary, merged)
        merged["head"].created = primary["head"].created
        merged["head"].modified = primary["head"].modified
        merged.recalcTimestamp = False

        target = OUT / f"{family.replace(' ', '')}-{style}.ttf"
        merged.save(target)

        check = TTFont(target)
        cmap = check.getBestCmap()
        missing = [c for c in (0x41, 0x0E01, 0x0E49, 0x2026) if c not in cmap]
        if missing:
            raise SystemExit(f"{target.name} is missing {missing}")
        print(f"{target.name}: {target.stat().st_size} bytes, {len(cmap)} code points")


def main():
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        for family, package, subsets, weights in FAMILIES:
            build(family, package, subsets, weights, work)
    for name, source in LICENCES:
        shutil.copyfile(MODULES / source, OUT / name)


if __name__ == "__main__":
    main()
