"""Icons of the indicators of the bar: the dot of recording, the microphone, the muted speaker
and the pause of the player."""

from shapes import arc, circle, line, poly, rect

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

ICONS = {
    0xF026: volume_off,
    0xF04C: pause,
    0xF111: dot,
    0xF130: microphone,
    0xF131: microphone_off,
}
