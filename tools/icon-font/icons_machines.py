"""Icons of the virtual machines."""

from shapes import frame, rect

# A window inside a window: a machine inside the machine, with the title bar of the guest.
window_restore = frame(6, 14, 94, 90, 7) + frame(24, 28, 76, 70, 6) + rect(24, 58, 76, 70)

ICONS = {
    0xF2D2: window_restore,
}
