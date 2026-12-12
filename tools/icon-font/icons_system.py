"""Icons of the machine: signals, hardware, people, networks."""

import math

from shapes import (
    arc, arc_points, circle, frame, line, poly, rect, stroke,
)

signal = rect(10, 10, 22, 30) + rect(32, 10, 44, 50) + rect(54, 10, 66, 70) + rect(76, 10, 88, 90)

users = (
    circle(36, 70, 13)
    + poly(arc_points(36, 20, 28, 0, 180) + [(8, 8), (64, 8)])
    + circle(72, 66, 10)
    + poly(arc_points(72, 22, 20, 0, 180) + [(52, 8), (92, 8)])
)

tachometer = (
    arc(50, 36, 38, -20, 200, 9)
    + line((50, 36), (72, 64), 7)
    + circle(50, 36, 10)
)

bolt = poly([(58, 94), (22, 46), (44, 46), (36, 6), (80, 56), (56, 56)])

sitemap = (
    rect(38, 66, 62, 90) + rect(6, 10, 30, 34) + rect(38, 10, 62, 34) + rect(70, 10, 94, 34)
    + rect(47, 34, 53, 66) + rect(18, 46, 82, 52) + rect(15, 34, 21, 52) + rect(79, 34, 85, 52)
)

desktop = frame(6, 30, 94, 90, 7) + rect(44, 18, 56, 30) + rect(28, 10, 72, 18)

shield = (
    poly([(14, 88), (50, 96), (86, 88), (86, 50), (70, 22), (50, 6), (30, 22), (14, 50)])
    + poly([(24, 80), (50, 87), (76, 80), (76, 52), (64, 30), (50, 18), (36, 30), (24, 52)], hole=True)
)

hdd = (
    frame(8, 22, 92, 78, 7)
    + rect(8, 47, 92, 53)
    + circle(76, 36, 5)
    + rect(18, 34, 40, 38)
)

wifi = circle(50, 24, 7) + sum(
    (arc(50, 24, radius, 38, 142, 9) for radius in (22, 40, 58)), []
)

secret = (
    rect(14, 66, 86, 74)
    + poly([(30, 74), (34, 92), (66, 92), (70, 74)])
    + circle(50, 50, 19)
    + rect(36, 50, 48, 56, hole=True)
    + rect(52, 50, 64, 56, hole=True)
    + poly([(14, 6), (86, 6), (80, 26), (60, 32), (50, 28), (40, 32), (20, 26)])
)

server = sum(
    (
        rect(10, y, 90, y + 22)
        + circle(24, y + 11, 4.5, hole=True)
        + rect(44, y + 9, 80, y + 13, hole=True)
        for y in (6, 38, 70)
    ),
    [],
)

usb = (
    rect(47, 14, 53, 80)
    + circle(50, 10, 8)
    + poly([(40, 80), (60, 80), (50, 96)])
    + stroke([(50, 40), (24, 54), (24, 66)], 6)
    + rect(17, 66, 31, 80)
    + stroke([(50, 30), (76, 44), (76, 60)], 6)
    + circle(76, 66, 8)
)

bluetooth = stroke([(26, 70), (74, 30), (50, 8), (50, 92), (74, 70), (26, 30)], 7)


def thermometer():
    neck = math.degrees(math.acos(5 / 14))
    inside = (
        [(45, 80), (55, 80)]
        + arc_points(50, 26, 14, neck, -(180 + neck), 30)
    )
    return (
        rect(40, 26, 60, 84) + circle(50, 84, 10) + circle(50, 26, 22)
        + poly(inside, hole=True)
        + circle(50, 26, 10) + rect(47, 26, 53, 56)
    )


chip = frame(24, 24, 76, 76, 10) + rect(40, 40, 60, 60) + sum(
    (
        rect(10, y, 24, y + 7) + rect(76, y, 90, y + 7) + rect(y, 10, y + 7, 24) + rect(y, 76, y + 7, 90)
        for y in (33, 47, 61)
    ),
    [],
)

network = (
    rect(38, 62, 62, 88) + rect(47, 48, 53, 62) + rect(14, 44, 86, 50)
    + rect(14, 28, 20, 50) + rect(47, 28, 53, 50) + rect(80, 28, 86, 50)
    + circle(17, 18, 11) + circle(50, 18, 11) + circle(83, 18, 11)
)

ICONS = {
    0xF012: signal, 0xF0A0: hdd, 0xF0C0: users, 0xF0E4: tachometer, 0xF0E7: bolt,
    0xF0E8: sitemap, 0xF108: desktop, 0xF132: shield, 0xF1EB: wifi, 0xF21B: secret,
    0xF233: server, 0xF287: usb, 0xF293: bluetooth, 0xF2C9: thermometer(),
    0xF2DB: chip, 0xF6FF: network,
}
