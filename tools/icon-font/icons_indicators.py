"""Icons of the indicators of the bar: the dot of recording, the microphone, the muted speaker, the drive
of the backups and the pause of the player."""

from shapes import arc, circle, frame, line, poly, polar, rect, ring

dot = circle(50, 50, 36)

microphone = (
    circle(50, 76, 14)
    + rect(36, 52, 64, 76)
    + circle(50, 52, 14)
    + arc(50, 52, 26, 180, 360, 7)
    + rect(46, 10, 54, 26)
    + rect(30, 6, 70, 12)
)

microphone_off = microphone + line((12, 92), (88, 8), 8)

volume_off = (
    poly([(8, 38), (26, 38), (46, 20), (46, 80), (26, 62), (8, 62)])
    + line((60, 36), (92, 64), 7)
    + line((60, 64), (92, 36), 7)
)

pause = rect(22, 14, 42, 86) + rect(58, 14, 78, 86)

# The profile of power: a leaf to save, a ring to balance (the bolt of the Power panel is the
# third one).
leaf = poly([(12, 88), (14, 54), (34, 24), (66, 10), (90, 10), (90, 36), (76, 66), (46, 84)]) + line(
    (12, 88), (52, 48), 7
)
balance = ring(50, 50, 40, 26)

clipboard = (
    frame(16, 6, 84, 84, 8)
    + rect(34, 76, 66, 96)
    + rect(30, 52, 70, 59)
    + rect(30, 36, 70, 43)
    + rect(30, 20, 54, 27)
)

# The printer: its body as an outline, the sheet that waits above and the one that comes out.
printer = (
    frame(6, 30, 94, 66, 9)
    + rect(22, 66, 78, 94)
    + rect(22, 6, 78, 36)
    + rect(74, 46, 84, 54)
)

# The system backups: a drive, and under it the arrow that goes round, a copy that comes back. It is
# also the icon of the Backups panel.
_BACK = 330
_tip = polar(50, 28, 22, _BACK)
_ahead = polar(0, 0, 14, _BACK + 90)
_side = polar(0, 0, 10, _BACK)
backup = (
    frame(8, 58, 92, 94, 8)
    + circle(26, 76, 6)
    + rect(42, 73, 74, 79)
    + arc(50, 28, 22, 40, _BACK, 8)
    + poly(
        [
            (_tip[0] + _ahead[0], _tip[1] + _ahead[1]),
            (_tip[0] + _side[0], _tip[1] + _side[1]),
            (_tip[0] - _side[0], _tip[1] - _side[1]),
        ]
    )
)

ICONS = {
    0xF187: backup,
    0xF02F: printer,
    0xF328: clipboard,
    0xF06C: leaf,
    0xF10C: balance,
    0xF026: volume_off,
    0xF04C: pause,
    0xF111: dot,
    0xF130: microphone,
    0xF131: microphone_off,
}
