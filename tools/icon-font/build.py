"""Builds `data/fonts/sysdeck-icons.ttf` from the drawings in `icons_*.py`.

Run it with fonttools available: `python3 tools/icon-font/build.py [output.ttf]`.
"""

import sys
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

from icons_indicators import ICONS as INDICATOR_ICONS
from icons_keyring import ICONS as KEYRING_ICONS
from icons_machines import ICONS as MACHINE_ICONS
from icons_session import ICONS as SESSION_ICONS
from icons_system import ICONS as SYSTEM_ICONS
from icons_ui import ICONS as UI_ICONS
from icons_volumes import ICONS as VOLUME_ICONS

FAMILY = "Sysdeck Icons"
UNITS_PER_EM = 1000
ADVANCE = 1000
ASCENT, DESCENT = 800, -200
CELL, MARGIN = 8, 100  # one grid unit is 8 font units; the drawing is centered in the advance

LICENSE = "SIL Open Font License, Version 1.1"
COPYRIGHT = "Copyright (c) 2026 The sysdeck authors"


def signed_area(points):
    return sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in zip(points, points[1:] + points[:1])) / 2


def draw_glyph(contours):
    pen = TTGlyphPen(None)
    for points, hole in contours:
        scaled = [(round(MARGIN + CELL * x), round(CELL * y)) for x, y in points]
        # TrueType fills clockwise; a hole runs the other way.
        clockwise = signed_area(scaled) < 0
        if clockwise == hole:
            scaled.reverse()
        pen.moveTo(scaled[0])
        for point in scaled[1:]:
            pen.lineTo(point)
        pen.closePath()
    return pen.glyph()


def build(icons):
    names = {code: f"uni{code:04X}" for code in icons}
    order = [".notdef"] + [names[code] for code in sorted(icons)]
    builder = FontBuilder(UNITS_PER_EM, isTTF=True)
    builder.setupGlyphOrder(order)
    builder.setupCharacterMap({code: names[code] for code in icons})
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    glyphs.update({names[code]: draw_glyph(icons[code]) for code in icons})
    builder.setupGlyf(glyphs)
    builder.setupHorizontalMetrics({name: (ADVANCE, 0) for name in order})
    builder.setupHorizontalHeader(ascent=ASCENT, descent=DESCENT)
    builder.setupNameTable(
        {
            "familyName": FAMILY,
            "styleName": "Regular",
            "uniqueFontIdentifier": f"{FAMILY} Regular",
            "fullName": f"{FAMILY} Regular",
            "psName": "SysdeckIcons-Regular",
            "version": "Version 1.000",
            "copyright": COPYRIGHT,
            "licenseDescription": LICENSE,
            "licenseInfoURL": "https://openfontlicense.org",
        }
    )
    builder.setupOS2(
        sTypoAscender=ASCENT, sTypoDescender=DESCENT, sTypoLineGap=0,
        usWinAscent=ASCENT, usWinDescent=-DESCENT, fsType=0,
    )
    builder.setupPost(isFixedPitch=1)
    return builder.font


def main():
    icons = {**UI_ICONS, **SYSTEM_ICONS, **SESSION_ICONS, **INDICATOR_ICONS, **VOLUME_ICONS, **KEYRING_ICONS,
             **MACHINE_ICONS}
    default = Path(__file__).resolve().parents[2] / "data" / "fonts" / "sysdeck-icons.ttf"
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else default
    target.parent.mkdir(parents=True, exist_ok=True)
    build(icons).save(target)
    print(f"{len(icons)} icons written to {target}")


if __name__ == "__main__":
    main()
