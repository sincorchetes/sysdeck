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
- **No HDR.** (A matrix for panels wider than sRGB exists since 2026-12-14, asked for with `SYSDECK_WM_GAMUT=1`: see the end of this file.)

## Order of work

1. `sysdeck-color` (done 2026-12-14).
2. `sysdeck-wm` applies a table to a monitor on the tty backend and puts the identity back when it stops; a card with no table is left as it is (done 2026-12-14; **not tried on a real card yet**: the tests cover what is chosen, not what the kernel does).
3. The Display panel: schedule, temperature, profile per monitor, written to the `color` file.
4. Sunrise and sunset.

## What the screens say (2026-12-14)

`sysdeck-wm --gpu-report` now ends with a list of the monitors that are plugged in (`gpu_report/connectors.rs`, which only reads, so it can be run while the compositor has the screen): what its EDID says (`sysdeck_color::parse_edid`: bits, gamma, primaries, and in the extension of CTA-861 the curves of HDR and how bright it gets) and what the driver gives its connector and its CRTC (`Colorspace`, `HDR_OUTPUT_METADATA`, `max bpc`, `vrr_capable`, the size of `GAMMA_LUT`, `DEGAMMA_LUT`, `CTM`). It says whether HDR could be shown on each screen: the monitor takes a curve of HDR, **and** the connector has `HDR_OUTPUT_METADATA`, **and** `Colorspace` offers BT.2020.

**The desktop of the user (RTX 4060 Ti, open modules, one monitor, DP-3):** the monitor says **no curve of HDR (SDR only)**, and no BT.2020; its panel is of 10 bits, gamma 2.2 and primaries a little wider than sRGB (red 0.664,0.325, green 0.308,0.628, blue 0.142,0.062). The driver offers all that HDR needs (`HDR_OUTPUT_METADATA`, `Colorspace` with `BT2020_RGB` and `BT2020_YCC`), a table of gamma of 1024 entries, a degamma table and a **matrix of color (`CTM`)**; it says nothing of `max bpc`, and the monitor is not capable of VRR. **So HDR output cannot be tried on this machine**: the missing part is a monitor. What can be done and checked on it is the color of programs in SDR: its panel is wider than sRGB, so the colors of what is meant for sRGB are a little too strong, and the matrix of the card can correct that at no cost of drawing.

**Not yet run on:** the laptop with Intel Arc (its panel may say something else), and any monitor or television that does HDR.

**What follows, in order** (decided 2026-12-14, with what the machines can say): (1) advertise `wp_color_management_v1` with what is known of each output, so that programs know what they draw for; the protocol is in `wayland-protocols` and `smithay` has nothing of it, so it is **written in the fork** (`AGENTS.md`, "Smithay"); (2) to set the `CTM` and the degamma of the CRTC from the primaries of the EDID, so that sRGB looks as it should on a wider panel; it needs the fork to let the compositor put properties of the CRTC in its own commit; (3) the output of HDR (`Colorspace` and `HDR_OUTPUT_METADATA` in the commit of the connector, fork too), to be tried when there is a monitor that takes it.

## `wp_color_management_v1` (built 2026-12-14, step 1)

- **Mechanism in the fork** (`smithay::wayland::color_management`, branch `sysdeck/color-management`): the global (version 2), the objects of output, surface, feedback and parametric creator, the description a client sets on a surface (double buffered, `ColorSurfaceCachedState`) and the events that say a description changed. Nothing in it transforms a color.
- **Policy in `sysdeck-wm`** (`color_management.rs`): the description of each screen comes from its EDID (`screen/tty/edid.rs`, then `sysdeck_color::parse_edid`): the primaries are the ones the monitor says, called by name (sRGB, Display P3, Adobe RGB, BT.2020) only if every corner is within 0.015 of the standard set; the curve is gamma 2.2 and the luminance the one of sRGB (80 cd/m²), because **the monitor says nothing more that is trusted** and a monitor with no EDID is sRGB. The preferred description of a surface is the one of the screen its window is on.
- **What is announced as supported is only what is shown right already:** sRGB primaries, gamma 2.2 and the sRGB curve, perceptual intent, parametric descriptions with named values. ICC profiles, custom primaries, power curves, luminances set by the client, mastering data and the Windows scRGB and BT.2100 descriptions are **not** announced, and a program that uses one gets the protocol error the specification defines. When the compositor transforms colors (step 2 and beyond), more is announced, not before.
- **Not done:** `image_description_changed` is not sent when a screen changes (a screen's description does not change while it is plugged in; a new monitor is a new output); a program on a wider panel is not corrected yet.

## Gamut correction (built 2026-12-14, step 2, **asked for, not on by default**)

- **What:** a panel with primaries wider than sRGB shows what is meant for sRGB too strong. The card corrects it on what it sends, at no cost of drawing: `DEGAMMA_LUT` (the sRGB curve, to linear light) → `CTM` (the matrix from the sRGB primaries to the panel's, white kept so each row adds to one) → `GAMMA_LUT` (the table of the night light and the profile, seen from linear light by `after_matrix`, so the levels are encoded again). With the sRGB curve on both sides the grays are shown as they were, only the colors change. The math is in `sysdeck-color` (`gamut.rs`, tested: rows add to one, sRGB panels are left alone, a panel that says what cannot be is left alone, the grays survive the round trip, the night light still dims).
- **How it is applied** (`screen/tty/gamut.rs`): an atomic commit with only those two properties of the controller (no modeset), in `tint()`, so it is told again after a console switch. Taken off when the compositor ends (the card keeps them). A card that refuses it, has no table of gamma, or fails writing the table afterwards is left with none of it.
- **Why it is asked for (`SYSDECK_WM_GAMUT=1`):** written without a monitor to see it on and without knowing what each driver does with these properties. **The user's monitor (Dell P3425WE, in its Standard mode) is the first to try it on.** It is right only when the monitor is in its native mode: one set to sRGB clamps itself and would be corrected twice. When it is seen to be right on real hardware, the default is to be changed (a decision for then, with the result).
- **Not done:** per-monitor choice (all or none, by the variable); wide-gamut programs (`wp_color_management_v1` still announces sRGB only, so there are none to show right); the curve of the panel is not corrected, only its primaries.
