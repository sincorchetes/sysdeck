"""Draws every icon of the font on a sheet, to look at them: `python3 preview.py font.ttf out.png`."""

import sys

from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont

SIZE, COLUMNS, PAD = 96, 8, 24


def main():
    path, target = sys.argv[1], sys.argv[2]
    codes = sorted(TTFont(path).getBestCmap())
    font = ImageFont.truetype(path, SIZE)
    small = ImageFont.load_default()
    rows = (len(codes) + COLUMNS - 1) // COLUMNS
    cell = SIZE + PAD * 2
    sheet = Image.new("RGB", (cell * COLUMNS, cell * rows), "#1a1b26")
    draw = ImageDraw.Draw(sheet)
    for number, code in enumerate(codes):
        x, y = (number % COLUMNS) * cell, (number // COLUMNS) * cell
        draw.text((x + PAD, y + PAD // 2), chr(code), font=font, fill="#c0caf5")
        draw.text((x + PAD, y + cell - PAD), f"{code:04X}", font=small, fill="#7aa2f7")
    sheet.save(target)


if __name__ == "__main__":
    main()
