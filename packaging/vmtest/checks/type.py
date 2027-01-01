#!/usr/bin/python3
# For the checks of packaging/vmtest: types its argument on a keyboard of its own (uinput), as a person
# at the machine would, so that a check can log in through the screen. Plugs the keyboard in, waits for
# the compositor to see it, types and unplugs it. `\n` is Return. Only what a US keymap has without
# AltGr: letters, digits, `-` and Return.
#
#   python3 type.py 'alice\n'
import fcntl
import os
import struct
import sys
import time

EV_SYN, EV_KEY = 0, 1
UI_SET_EVBIT, UI_SET_KEYBIT = 0x40045564, 0x40045565
UI_DEV_SETUP, UI_DEV_CREATE, UI_DEV_DESTROY = 0x405C5503, 0x5501, 0x5502
SHIFT, RETURN, MINUS = 42, 28, 12

LETTERS = dict(zip("qwertyuiop", range(16, 26)))
LETTERS.update(zip("asdfghjkl", range(30, 39)))
LETTERS.update(zip("zxcvbnm", range(44, 51)))
DIGITS = dict(zip("1234567890", range(2, 12)))


def keys_of(char):
    """The key of a character, and whether Shift is held for it."""
    if char == "\n":
        return RETURN, False
    if char == "-":
        return MINUS, False
    if char in DIGITS:
        return DIGITS[char], False
    if char.lower() in LETTERS:
        return LETTERS[char.lower()], char.isupper()
    raise SystemExit(f"type.py: no key for {char!r}")


def event(device, kind, code, value):
    os.write(device, struct.pack("llHHi", 0, 0, kind, code, value))


def press(device, code, down):
    event(device, EV_KEY, code, 1 if down else 0)
    event(device, EV_SYN, 0, 0)
    time.sleep(0.03)


def main():
    text = sys.argv[1].replace("\\n", "\n")
    plan = [keys_of(char) for char in text]
    device = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    fcntl.ioctl(device, UI_SET_EVBIT, EV_KEY)
    for code in range(1, 128):
        fcntl.ioctl(device, UI_SET_KEYBIT, code)
    name = b"vmtest keyboard"
    fcntl.ioctl(device, UI_DEV_SETUP, struct.pack("HHHH80sI", 3, 1, 1, 1, name, 0))
    fcntl.ioctl(device, UI_DEV_CREATE)
    time.sleep(2)
    for code, shifted in plan:
        if shifted:
            press(device, SHIFT, True)
        press(device, code, True)
        press(device, code, False)
        if shifted:
            press(device, SHIFT, False)
    time.sleep(0.5)
    fcntl.ioctl(device, UI_DEV_DESTROY)
    os.close(device)


main()
