"""Icons of actions and things: search, lock, play, folder, files..."""

from shapes import (
    arc, circle, ellipse_ring, frame, line, polar, poly, rect, ring, stroke,
)


def cog(cx, cy, radius, hub, teeth=8):
    shapes = ring(cx, cy, radius, hub)
    for k in range(teeth):
        angle = 360 * k / teeth
        shapes += line(polar(cx, cy, radius * 0.8, angle), polar(cx, cy, radius * 1.28, angle), radius * 0.46)
    return shapes


def cube(cx, cy, radius, thickness):
    corners = [polar(cx, cy, radius, 90 + 60 * k) for k in range(6)]
    inner = [polar(cx, cy, radius - thickness, 90 + 60 * k) for k in range(6)]
    shapes = poly(corners) + poly(inner, hole=True)
    for k in (1, 3, 5):
        shapes += line((cx, cy), corners[k], thickness * 0.9)
    return shapes


def page(holes):
    outline = [(18, 6), (82, 6), (82, 60), (48, 94), (18, 94)]
    return poly(outline) + holes


search = ring(42, 58, 28, 18) + stroke([(64, 36), (86, 14)], 11)

lock = (
    rect(20, 10, 80, 52)
    + circle(50, 34, 7, hole=True)
    + arc(50, 52, 20, 0, 180, 10)
)

volume = (
    poly([(8, 38), (26, 38), (46, 20), (46, 80), (26, 62), (8, 62)])
    + arc(46, 50, 18, -42, 42, 6)
    + arc(46, 50, 30, -46, 46, 6)
)

check_square = frame(10, 10, 90, 90, 9) + stroke([(28, 50), (44, 32), (74, 72)], 10)

play = poly([(26, 12), (26, 88), (84, 50)])

info = circle(50, 50, 44) + circle(50, 72, 6, hole=True) + rect(44, 24, 56, 58, hole=True)

folder = rect(8, 14, 92, 70) + rect(8, 70, 40, 80)

download = (
    rect(42, 44, 58, 90)
    + poly([(22, 50), (78, 50), (50, 20)])
    + rect(12, 6, 88, 16)
)

cogs = cog(34, 62, 18, 7) + cog(68, 32, 15, 5)

file_outline = page(
    poly([(26, 14), (74, 14), (74, 56), (44, 56), (44, 86), (26, 86)], hole=True)
)

# The file of the types of files (the MIME panel): a page with the badge of its type.
file_type = page(circle(46, 46, 16, hole=True))

file_text = page(
    rect(28, 22, 72, 28, hole=True)
    + rect(28, 36, 72, 42, hole=True)
    + rect(28, 50, 72, 56, hole=True)
    + rect(28, 64, 52, 70, hole=True)
)

sun = circle(50, 50, 18) + sum(
    (line(polar(50, 50, 28, 45 * k), polar(50, 50, 44, 45 * k), 8) for k in range(8)), []
)

cube_one = cube(50, 50, 44, 7)

cubes = cube(50, 76, 22, 5) + cube(28, 34, 22, 5) + cube(72, 34, 22, 5)

sliders = (
    rect(17, 8, 23, 92) + rect(47, 8, 53, 92) + rect(77, 8, 83, 92)
    + circle(20, 66, 11) + circle(50, 34, 11) + circle(80, 56, 11)
)

globe = (
    ring(50, 50, 42, 34)
    + ellipse_ring(50, 50, 18, 42, 6)
    + rect(10, 47, 90, 53)
    + rect(22, 29, 78, 34)
    + rect(22, 66, 78, 71)
)

rocket = (
    poly([(50, 96), (66, 70), (66, 28), (34, 28), (34, 70)])
    + poly([(34, 50), (16, 22), (34, 28)])
    + poly([(66, 50), (84, 22), (66, 28)])
    + poly([(42, 28), (58, 28), (50, 6)])
    + circle(50, 62, 7, hole=True)
)

terminal = (
    frame(6, 14, 94, 86, 8)
    + stroke([(24, 66), (42, 50), (24, 34)], 7)
    + rect(48, 32, 72, 38)
)

# A calculator: its display at the top and three rows of three keys under it.
calculator = (
    rect(18, 6, 82, 94)
    + rect(28, 68, 72, 84, hole=True)
    + [
        hole
        for y in (46, 30, 14)
        for x in (28, 44, 60)
        for hole in rect(x, y, x + 12, y + 10, hole=True)
    ]
)

ICONS = {
    0xF002: search, 0xF013: cog(50, 50, 28, 11), 0xF019: download, 0xF023: lock,
    0xF028: volume, 0xF046: check_square, 0xF04B: play, 0xF05A: info,
    0xF07B: folder, 0xF085: cogs, 0xF0AC: globe, 0xF0F6: file_outline,
    0xF135: rocket, 0xF15B: file_type, 0xF15C: file_text, 0xF185: sun, 0xF1B2: cube_one,
    0xF1B3: cubes, 0xF1DE: sliders, 0xF1EC: calculator, 0xF489: terminal,
}
