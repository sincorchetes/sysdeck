# What `xdg-desktop-portal` does to the backend of sysdeck, from a connection that holds its name:
# the backend answers nobody else (`nix/tests/wm-capture.nix`). With `--stranger` the name is not
# taken, as any other program of the session would call. The answer is printed in words that the
# test reads: `response <code>`, a line for each stream, and the address of a picture.
#
#   create REQUEST SESSION | select REQUEST SESSION [types=N] [multiple=true]
#   start REQUEST SESSION  | shot REQUEST | close SESSION
import sys

import dbus

FRONTEND = "org.freedesktop.portal.Desktop"
BACKEND = "org.freedesktop.impl.portal.desktop.sysdeck"
DESKTOP = "/org/freedesktop/portal/desktop"
PORTAL = "org.freedesktop.impl.portal."

words = [word for word in sys.argv[1:] if word != "--stranger"]
bus = dbus.SessionBus()
if len(words) == len(sys.argv) - 1:
    got = bus.request_name(FRONTEND, dbus.bus.NAME_FLAG_DO_NOT_QUEUE)
    if got != dbus.bus.REQUEST_NAME_REPLY_PRIMARY_OWNER:
        sys.exit(f"the name of the frontend is taken: {got}")


def at(path, interface):
    return dbus.Interface(bus.get_object(BACKEND, path, introspect=False), PORTAL + interface)


def options(pairs):
    chosen = dbus.Dictionary({}, signature="sv")
    for pair in pairs:
        key, value = pair.split("=")
        chosen[key] = dbus.Boolean(value == "true") if key == "multiple" else dbus.UInt32(int(value))
    return chosen


what, rest = words[0], words[1:]
cast = at(DESKTOP, "ScreenCast")
if what == "create":
    answer = cast.CreateSession(
        rest[0], rest[1], "test.app", options([]), signature="oosa{sv}", timeout=30
    )
elif what == "select":
    answer = cast.SelectSources(
        rest[0], rest[1], "test.app", options(rest[2:]), signature="oosa{sv}", timeout=30
    )
elif what == "start":
    answer = cast.Start(
        rest[0], rest[1], "test.app", "", options([]), signature="oossa{sv}", timeout=120
    )
elif what == "shot":
    answer = at(DESKTOP, "Screenshot").Screenshot(
        rest[0], "test.app", "", options([]), signature="ossa{sv}", timeout=120
    )
elif what == "close":
    at(rest[0], "Session").Close(signature="", timeout=30)
    print("closed")
    sys.exit(0)
else:
    sys.exit(f"not a call: {what}")

code, results = answer
print("response", int(code))
for _node, about in results.get("streams", []):
    print("stream of source_type", int(about.get("source_type", 0)))
if "uri" in results:
    print("uri", str(results["uri"]))
