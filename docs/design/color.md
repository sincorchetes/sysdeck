# Color of the monitors

Decided 2026-12-14. What KDE (Night Color, color profiles per screen) and GNOME (Night Light, colord) give: the temperature of the screen follows a schedule, and a monitor may have an ICC profile whose curve corrects it. Read this before changing the area; the rules in `AGENTS.md` still apply.

## Decisions

- **It is applied by `sysdeck-wm`**, through the table of gamma (`GAMMA_LUT`) of each CRTC of the graphics card, one per monitor. Nothing else can do it for the session: night light is a feature of the compositor, not a client's (`compositor-protocols.md`). So **no `wlr-gamma-control`**: no program of the session may set the color of the screens.
- **First version: night light and the curve (`vcgt`) of an ICC profile.** Each channel of the table is the curve of the profile (if the monitor has one) multiplied by what the night light takes from it at that minute.
- **The logic is in `sysdeck-color`**: no screen, no socket, no dependency, `forbid(unsafe_code)`. Temperature to multipliers (`Kelvin`), the schedule with a gradual change at both ends (`NightLight`), the table (`Ramp`, 2 to 4096 entries) and the reader of `vcgt` (`icc::vcgt`). The compositor and the Display panel use it, so neither knows how the other works.
- **A profile is untrusted input.** The file is checked to be a regular file and at most 16 MiB (`MAX_PROFILE_BYTES`) before it is read; the tag count, offsets, sizes and entries are checked against the bytes there are before anything is allocated; what is malformed is an `IccError`, never a panic (a test cuts and breaks a profile at every byte).
- **The file is `~/.config/sysdeck/color`**, one `key = value` per line (`night`, `day`, `warm`, `from`, `to`, `transition`, and `profile <connector> = <absolute path>`), written by the Display panel and read by `sysdeck-wm` when the folder changes (the same inotify as the monitors). It is bounded: 64 KiB, 256 lines, 16 profiles; what makes no sense is left out and the rest is kept. A profile is a path the user chose, read as the user: it must be a regular file of at most 16 MiB.
- **How it is applied (`sysdeck-wm`, tty only):** at the start, when the monitors change, when the file changes, when the screen comes back from another console and every 30 seconds for the night light, each monitor gets its table through `set_gamma` of its CRTC, if it is not the one it has. A monitor that wants no change is never written. When the compositor ends, the tables it changed are put back as the identity (the card keeps the last one). While nested the screens are the host's and nothing is done.
- **Not decided yet, each with its own decision:** where profiles are looked for by the panel (`~/.local/share/icc`, `/usr/share/color/icc`), and sunrise and sunset (they need the place of the user: fixed hours only until then).

## What it does not do

- **Only the curve of the profile.** The `vcgt` tag corrects the gray balance of the monitor; the colors of the profile (matrix or tables) are for a color management of programs, which `smithay` does not have (`compositor.md`). Saying that a monitor "is calibrated" would be false.
- **No `colord`.** It is a daemon on the system bus that does what a file of the user does here; if it is ever wanted it is an exception to be decided and recorded.
- **No HDR.**

## Order of work

1. `sysdeck-color` (done 2026-12-14).
2. `sysdeck-wm` applies a table to a monitor on the tty backend and puts the identity back when it stops; a card with no table is left as it is (done 2026-12-14; **not tried on a real card yet**: the tests cover what is chosen, not what the kernel does).
3. The Display panel: schedule, temperature, profile per monitor, written to the `color` file.
4. Sunrise and sunset.
