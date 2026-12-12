"""Icons of the session menu: power, log out, suspend, hibernate, reboot."""

import math

from shapes import arc, polar, poly, rect, stroke

power = arc(50, 46, 34, 130, 410, 10) + stroke([(50, 52), (50, 90)], 10)

log_out = (
    rect(10, 10, 20, 90) + rect(10, 10, 50, 20) + rect(10, 80, 50, 90)
    + stroke([(34, 50), (74, 50)], 10)
    + poly([(68, 28), (68, 72), (94, 50)])
)


def inside(point, centre, radius):
    return math.hypot(point[0] - centre[0], point[1] - centre[1]) < radius


def crescent():
    """A disc with a bite out of it, as one outline."""
    disc, bite = ((50, 50), 40), ((70, 60), 33)
    steps = 180
    rim = [polar(*disc[0], disc[1], 360 * k / steps) for k in range(steps)]
    cut = [polar(*bite[0], bite[1], 360 * k / steps) for k in range(steps)]
    # Both are runs that may wrap around the start of the circle: put the first of each run first.
    outer = rotate_to_run(rim, lambda p: not inside(p, *bite))
    inner = rotate_to_run(cut, lambda p: inside(p, *disc))
    if math.dist(outer[-1], inner[0]) > math.dist(outer[-1], inner[-1]):
        inner.reverse()
    return poly(outer + inner)


def rotate_to_run(points, wanted):
    """The points that are `wanted`, from the one that starts the run to the one that ends it."""
    count = len(points)
    start = next(k for k in range(count) if wanted(points[k]) and not wanted(points[k - 1]))
    return [points[(start + k) % count] for k in range(count) if wanted(points[(start + k) % count])]


moon = crescent()


def snowflake():
    shapes = []
    for k in range(6):
        angle = 60 * k
        shapes += stroke([(50, 50), polar(50, 50, 44, angle)], 7)
        fork = polar(50, 50, 28, angle)
        for side in (-45, 45):
            shapes += stroke([fork, polar(*fork, 15, angle + side)], 6)
    return shapes


snow = snowflake()


def refresh():
    end = polar(50, 50, 32, 300)
    tangent = (-math.sin(math.radians(300)), math.cos(math.radians(300)))
    normal = (math.cos(math.radians(300)), math.sin(math.radians(300)))
    tip = (end[0] + tangent[0] * 20, end[1] + tangent[1] * 20)
    left = (end[0] - tangent[0] * 2 + normal[0] * 17, end[1] - tangent[1] * 2 + normal[1] * 17)
    right = (end[0] - tangent[0] * 2 - normal[0] * 17, end[1] - tangent[1] * 2 - normal[1] * 17)
    return arc(50, 50, 32, 30, 300, 10) + poly([tip, left, right])


ICONS = {0xF011: power, 0xF08B: log_out, 0xF186: moon, 0xF2DC: snow, 0xF021: refresh()}
