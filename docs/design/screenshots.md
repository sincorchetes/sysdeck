# Screenshots and what keeps them on the clipboard

Decided 2026-12-11 with the user, and built: the keys, the area, screen and window shots, `sysdeck-shot` and `sysdeck-clipboard`; the clipboard manager and the recorder have their own records. The editor over the picture is only a model so far (`sysdeck-annotate`, not yet used by `sysdeck-shot`). Read this before changing them; the rules in `AGENTS.md` still apply.

## Keys

`Print` chooses an area by dragging, `Shift+Print` takes the whole screen and `Super+Print` the focused window with its title (`Alt` when nested). Not behind the lock. `Ctrl+Print` records the screen instead (`Ctrl+Shift+Print` with sound) and `Ctrl+Super+Print` (`Ctrl+Alt+Print` nested) a part of it, which is chosen with this same program (`--pick`): see `screencast.md`.

## The design

- **The compositor takes the picture**, composing once more into memory, without the pointer, at the moment of the key: the screen is frozen for choosing. **No protocol lets a program see the screen** (`ext-image-copy-capture` is offered since 2026-12-12 to the portal and the recorder only: see `screencast.md`).
- **It hands it to `sysdeck-shot`**, which it starts with a connection of its own (`layer-shell` and the keyboard), through a file of mode 0600 in `XDG_RUNTIME_DIR` that is removed as soon as it is read. For a window the compositor cuts the window out before it writes the file, so the file holds nothing else of the screen (audit of 2026-12-30, S-12). Choosing a part (`--select`, `--pick`) needs the whole screen shown, so that file still holds the whole screen for the moment it exists; a program of the same user that is not sandboxed could read it then, as it can read the pictures that are kept.
- **`sysdeck-shot`** keeps all of it, the window's part, or what is dragged over (`Enter`: all; `Esc`: nothing). It saves a PNG, **readable only by the user**, in the pictures folder of `user-dirs.dirs` (else `~/Pictures`), in `Screenshots` (`Capturas` in Spanish), copies it and sends a notification with the path.
- **`sysdeck-clipboard`** keeps what was copied: on Wayland the clipboard holds nothing, the program that copied must stay. It takes a type and up to 64 MB on its input and stays until something else is copied (`wl-clipboard-rs`, MIT or Apache-2.0, through data-control). It is **the core of the clipboard manager** to come (the user asked for it not to be done twice).
- Dependencies new: `png` (MIT or Apache-2.0).

## Limits and what comes next

One screen. The editor (shapes, lines, text and pixelating, as Gradia) is the next part: it is not built. A screenshot taken while another is being chosen replaces the file waiting to be read.
