"""The icon of the Keyring panel: a safe, a box with a dial and a handle."""

from shapes import circle, frame, line, rect, ring

# The door of a safe: a thick frame, a ring for the dial with its hub, and a handle on the side.
safe = (
    frame(10, 14, 90, 86, 9)
    + ring(46, 50, 20, 12)
    + circle(46, 50, 5)
    + line((72, 38), (72, 62), 7)
    + rect(20, 86, 32, 94)
    + rect(68, 86, 80, 94)
)

ICONS = {
    0xF2C1: safe,
}
