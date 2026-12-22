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

## HDR in the renderer: what the fork has and the plan for `sysdeck-wm` (decided 2026-12-22)

**Status: stage 2 is built (2026-12-22); stages 3 and 4 are not.** Step 3 above (the output of HDR) was split in two, and the first half was built **in the fork** (`sysdeck-compositor`, a separate repository; the library is still called `smithay`) and moved into this repository by the pin of `98b116a7`:

- **In the fork, merged and tested there** (#127 to #133): the HDR capabilities of a display and the HDR metadata of a connector (#127), their setting in the atomic commit (#128); the math of colors, `backend::renderer::colorspace` (#129): the transfer functions linear, sRGB, gamma 2.2 and PQ (the black of PQ is exactly 0), the primaries sRGB, BT.2020 and Display P3, and `Conversion::apply`, with the luminance of the white of SDR as a parameter (HLG is left out on purpose: its OOTF depends on the luminance of the screen); the **texture shader** in GLSL ES 1.00 (#130, `GlesRenderer::compile_color_transform_shader` and `color_transform_uniforms`), tested by rendering one pixel into a half-float texture and comparing it with `Conversion::apply` for every pair of transfer functions, with and without alpha, outside the gamut and at the black of PQ (9 tests with a real GL context, which pass on the development machine); the luminance that each transfer function implies (#131); `ImageDescription::color_space` and `conversion_to(output)` (#132); and `ColorManagementState::set_supported`, with six tests of the wire with a client that offers HDR10 (#133).
- **In `sysdeck-wm` today:** `color_management.rs` announces sRGB only (`Supported::default()`), describes each screen from its EDID and **calls nothing of the above**: no color is transformed by drawing. The fork says it too: "sysdeck-wm decides which description each surface and output has and which shader to draw with".

### What the shader cannot do for the hardware that there is

`ImageDescription::color_space` only gives a color space to the **named** primaries (sRGB, BT.2020, Display P3) with the transfer functions of the list; anything else (custom chromaticities, HLG, BT.1886, DCI-P3, ICC) is `None`, so that the compositor never gets a conversion that the renderer would do wrong. **The user's monitor (Dell P3425WE) has primaries of its own, a little wider than sRGB and with no name**: it gets no conversion from the shader, and its correction is the one of the card (`SYSDECK_WM_GAMUT=1`, above). The shader pays off for an **HDR screen (BT.2020 with PQ)** or one whose primaries are those of Display P3, and there is none to see it on (the monitor of the user is SDR). Two limits stay, and are said:

- **No tone mapping.** `conversion_to` shows the white of the content as the white of the output; HDR content on an SDR output **clips the highlights**. A tone mapper is its own piece, not decided here.
- **A converted element is drawn by composition**, never put on a plane (no direct scanout): the card cannot do the conversion.

### The plan, in stages

1. **This document** (docs only).
2. **A policy with no GPU** (`sysdeck-wm`, a module of its own, tested with tables): given what an output can do and what a surface says, it decides (a) the **description of each output** (what the EDID says today; HDR10 only when the screen says it can and the user asked), (b) **what is announced as supported** (`set_supported`: PQ, BT.2020 and Display P3 **only while an output that shows them is on**, and nothing but sRGB otherwise, as now), and (c) for each surface **how it is drawn**: `AsIs` when its description is the output's, when it has none, or when the renderer cannot convert it (colors are never made wrong to be made different), and `Convert(Conversion)` otherwise.
3. **A render element** that wraps the one of a surface, draws it with the shader and the uniforms of its `Conversion`, and says that it has **no underlying storage** (so it is never scanned out); the shader is compiled once for each renderer. The surfaces that are `AsIs` are drawn exactly as now. Tested with the shader on a real GL context, off screen, pixel by pixel against `Conversion::apply`.
4. **The HDR output itself** (a framebuffer format that holds the range, `Colorspace` and `HDR_OUTPUT_METADATA` in the commit of the connector, which the fork already knows how to say): **parked**, written when there is a screen to see it on. The commit of a connector is not touched blind.

**All of 2 and 3 is behind `SYSDECK_WM_HDR=1`, off by default** (decided with the user): with it off nothing is announced beyond sRGB, no shader is compiled and the frame is the one of today, so the screen of the user does not change by a pixel. With it on and no HDR screen, the policy gives the same: every output is SDR and every surface is `AsIs`.

### How it is checked

- **The policy:** tests of table, no GPU: (description of the surface, description of the output) → `AsIs` or `Convert`, and what is announced for each set of outputs, including the cases that must stay as they are (no description, an unknown one, HLG, a screen that is not HDR).
- **The shader:** already tested in the fork against `Conversion::apply`. In `sysdeck-wm` (its own workspace, `--manifest-path crates/sysdeck-wm/Cargo.toml`) the element is drawn off screen with a real GL context and compared pixel by pixel, taking care of `highp` in PQ.
- **Not checked, and said so:** nothing is run on a screen and no HDR connector is committed; the sessions of the virtual machine have no HDR monitor. A fake client of the wire (as the fork's tests of #133) can describe a surface as HDR10, which is how the whole of the policy is tried before a screen exists.

### Stage 2, built (2026-12-22): the policy of description and announcement

`crates/sysdeck-wm/src/color_policy.rs` (pure, no GPU, no state) and its wiring in `color_management.rs`:

- **`Mode`** from `SYSDECK_WM_HDR`: exactly `1` is on, anything else (no value, `0`, `true`, ` 1`) is off.
- **`output_description(mode, panel, from_the_panel)`**: what the EDID makes of the screen (what was said before) stays, unless the mode is on, the output **is driven in HDR** and its monitor says it takes PQ and BT.2020 (HLG alone is not enough, the renderer has nothing for it): then it is HDR10. **Nothing is driven in HDR** (`DRIVEN_IN_HDR` is `false` until the output itself exists, stage 4), so nothing is described as HDR10 however much the monitor could: the programs are not told something that the connector does not do.
- **`supported(mode, outputs)`**: off, or with no screen, only sRGB (as always). On, **Display P3** is announced while a screen has the primaries of Display P3 or of BT.2020 by name, and **BT.2020 with PQ** while one is described with PQ; a set is never announced twice and goes when its screen goes. `ColorManagement::refresh_support` calls `set_supported` only if what is announced would change, and `State::refresh_color_support` does it in `screens_changed`, so after a screen comes or goes.
- **A known gap until stage 3:** with the mode on and a screen of P3 beside another that is not, a program that draws in P3 is told that it may, and the compositor does not convert yet. It is behind the variable, which is off by default; the conversion that closes it is the next piece.
- **Tests**: the table of the policy (the mode, the descriptions for a monitor that says nothing, one that could do HDR but is not driven so, one that is, one that lacks PQ or BT.2020, HLG; the unions of several screens) and the wiring with a real `State` (a P3 screen comes and goes, and on and off after it). The environment of a process cannot be changed from inside a test without `unsafe`, so the tests that depend on it run the same binary again once for each value. Mutation of the diff: 19 caught, 1 unviable, no survivors.
- **Left for stage 3, with the element that uses it:** `Draw { AsIs, Convert }` and its table, including that a difference of only the sRGB curve against gamma 2.2 with the same primaries is drawn as it is (so that no direct scanout is lost for a difference that cannot be seen).
