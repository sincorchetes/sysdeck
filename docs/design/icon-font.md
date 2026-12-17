# The font of the icons

**Decided and built 2026-12-12, asked for by the user** ("we make the font, and so we drop the licenses"). It replaces `nerd-fonts.symbols-only` as the default.

- **What it is.** `data/fonts/sysdeck-icons.ttf`, family "Sysdeck Icons": the 51 icons the code draws (35 at first, five more for the session menu, seven for the indicators of the bar, three for the Volumes and SSH keys panels, one for the Keyring), in the private-use area, **at the same code points as Nerd Fonts (Font Awesome range)**, so no source line changed and any Nerd Font still works in its place. Every glyph is drawn by us from simple shapes (rectangles, circles, arcs, strokes), so no outline comes from another project.
- **License.** SIL Open Font License 1.1 (`data/fonts/OFL.txt`), the usual one for fonts and what distributions accept. The OFL text is installed beside the font, as the license asks. The rest of sysdeck stays GPL-3.0-or-later.
- **How it is built.** `tools/icon-font/` (`shapes.py`, `icons_ui.py`, `icons_system.py`, `icons_session.py`, `icons_indicators.py`, `icons_volumes.py`, `build.py`) with Python and fonttools: `python3 tools/icon-font/build.py`. `preview.py` draws a sheet of all the icons to look at them. The `.ttf` is committed, so building sysdeck needs neither.
- **Adding an icon.** Draw it in `icons_*.py` on the 100 by 100 grid, add it to that file's `ICONS`, build, and commit the `.ttf`. The test `crates/sysdeck-canvas/tests/icon_font.rs` fails if the code uses an icon the font lacks, **and** if the font has one nobody uses.
- **Where it is installed.** NixOS: `nix/icon-font.nix`, the default of `programs.sysdeck.font` (a list of packages: put a Nerd Font there instead, or `[ ]` for none). RPM, deb and Arch: `make install` puts it in `/usr/share/fonts/sysdeck-icons/`, and the RPM lists it.
- **Open:** the drawings are simple on purpose. If a better one is wanted for an icon, it is redrawn in its file; the code points do not change.
