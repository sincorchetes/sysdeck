"""The few shapes the icons are drawn with, on a grid of 100 by 100 units.

A drawing is a list of contours, each `(points, is_hole)`. Overlapping fills add up, and a hole
only takes away from its own fill, so a hole must not overlap another hole.
"""

import math


def circle_points(cx, cy, r, steps=48):
    return [
        (cx + r * math.cos(2 * math.pi * k / steps), cy + r * math.sin(2 * math.pi * k / steps))
        for k in range(steps)
    ]


def arc_points(cx, cy, r, start, end, steps=24):
    """Points on a circle from `start` to `end` degrees, either way."""
    return [
        (
            cx + r * math.cos(math.radians(start + (end - start) * k / steps)),
            cy + r * math.sin(math.radians(start + (end - start) * k / steps)),
        )
        for k in range(steps + 1)
    ]


def poly(points, hole=False):
    return [(list(points), hole)]


def rect(x0, y0, x1, y1, hole=False):
    return poly([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], hole)


def circle(cx, cy, r, hole=False):
    return poly(circle_points(cx, cy, r), hole)


def ellipse(cx, cy, rx, ry, hole=False):
    points = [(cx + rx * x, cy + ry * y) for x, y in circle_points(0, 0, 1)]
    return poly(points, hole)


def ring(cx, cy, outer, inner):
    return circle(cx, cy, outer) + circle(cx, cy, inner, hole=True)


def ellipse_ring(cx, cy, rx, ry, thickness):
    return ellipse(cx, cy, rx, ry) + ellipse(cx, cy, rx - thickness, ry - thickness, hole=True)


def frame(x0, y0, x1, y1, thickness):
    return rect(x0, y0, x1, y1) + rect(x0 + thickness, y0 + thickness, x1 - thickness, y1 - thickness, hole=True)


def line(a, b, width):
    (x0, y0), (x1, y1) = a, b
    length = math.hypot(x1 - x0, y1 - y0)
    nx, ny = -(y1 - y0) / length * width / 2, (x1 - x0) / length * width / 2
    return poly([(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)])


def stroke(points, width):
    """A line through the points, round at every joint and end."""
    shapes = []
    for a, b in zip(points, points[1:]):
        shapes += line(a, b, width)
    for x, y in points:
        shapes += circle(x, y, width / 2)
    return shapes


def arc(cx, cy, r, start, end, width):
    return stroke(arc_points(cx, cy, r, start, end), width)


def polar(cx, cy, r, degrees):
    return cx + r * math.cos(math.radians(degrees)), cy + r * math.sin(math.radians(degrees))
