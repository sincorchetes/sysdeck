"""Icons of the Volumes panel and of the SSH keys panel: a database for the disks, bars for LVM,
and a key."""

from shapes import ellipse, line, rect, ring, stroke

# A stack of three flat cylinders: the disks.
database = sum(
    (rect(12, y, 88, y + 14) + ellipse(50, y + 14, 38, 9) + ellipse(50, y, 38, 9) for y in (14, 42, 70)),
    [],
)

# Three bars: the extents a volume group is cut into.
bars = rect(12, 70, 88, 84) + rect(12, 43, 88, 57) + rect(12, 16, 88, 30)

# A ring for the head, a shaft and two teeth.
key = (
    ring(30, 62, 24, 11)
    + stroke([(46, 46), (90, 8)], 11)
    + line((70, 28), (80, 40), 8)
    + line((82, 18), (92, 30), 8)
)

ICONS = {
    0xF084: key,
    0xF0C9: bars,
    0xF1C0: database,
}
