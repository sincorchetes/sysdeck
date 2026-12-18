# Wallpaper

The desktop background of `sysdeck-wm`, asked for by the user (2026-12-18). A user service of its
own, `sysdeck-wallpaper`, that the window manager starts with the session like the bar and the
notifications, and a section of the Settings panel to choose it. This file grows with each step
of the work; what is built is said in each section.

## The Settings panel (built)

Ten lines after those of the clipboard history, each a row that goes round on `Enter`, `Space`,
`l` or a click like the others, and written to `[wallpaper]` for the service to follow:

| Row | What `Enter` does |
| --- | --- |
| Wallpaper | the next kind: color of the profile, gradient, theme, picture |
| Wallpaper: gradient | the next preset (`dusk`, `ocean`, `ember`, `meadow`, `spotlight`, `mist`), which sets the shape, the direction and the colors together; `Custom` when they were changed one by one |
| gradient shape, gradient goes | linear or radial; top to bottom, left to right or corner to corner |
| first, second and third color | the next color of the profile; the third goes round through none, which is a gradient of two |
| theme | the next of `aurora`, `horizon`, `grid`, `rings`, `stripes` |
| picture fit | the next of `fill`, `fit`, `stretch`, `center`, `tile` |
| picture file | **takes a line of text** |

- **Changing what a kind is made of shows that kind**: choosing a preset, a color, the shape or
  the direction makes the wallpaper a gradient, a theme makes it a theme and a path makes it a
  picture, so the change is seen at once. Only the kind row and the way the picture is put leave
  the kind as it is.
- **The path is typed in the line of its row**: `Enter` on it starts from what is there, every
  key is then a character (`j` and `k` do not move the cursor), `Backspace` takes one back, `Enter`
  saves (nothing typed forgets the picture) and `Esc` leaves it as it was. The line is **bounded**
  to 4096 bytes and a control character is not kept, so what is pasted cannot be longer than a path
  that is accepted nor carry an escape sequence. On `Enter` it is checked with the same
  `valid_image_path` as the file (absolute, no `..`, no control character); what is not a path
  is told and not written. The panel never opens the file: that the file is there and is a PNG or
  a JPEG is told by the service to the journal of the session.
- Both catalogs (`en-US`, `es-ES`) have every word, and a test draws each name of each list.

## The choice: `[wallpaper]` of `config.toml` (built)

`sysdeck_core::wallpaper`, as the other tables: every key is optional and checked one at a time,
and what is wrong is dropped, so a wrong value does not cost the others. A value of the wrong
type (a number where a word goes) makes the whole file unusable, as everywhere in `config.toml`.

| Key | Values | Without it |
| --- | --- | --- |
| `kind` | `profile`, `gradient`, `theme`, `image` | `profile` |
| `shape` | `linear`, `radial` | that of the first preset |
| `direction` | `vertical`, `horizontal`, `diagonal` (of a linear gradient) | that of the first preset |
| `colors` | two or three of `base`, `surface`, `text`, `accent`, `muted`, `good`, `warn`, `bad` | those of the first preset |
| `theme` | `aurora`, `horizon`, `grid`, `rings`, `stripes` | `aurora` |
| `image` | an absolute path | none: the color of the profile is drawn |
| `fit` | `fill`, `fit`, `stretch`, `center`, `tile` | `fill` |

- **The four kinds.** `profile` is a flat background in the base color of the color profile, which
  it follows as the bar does (`sysdeck_look::Watch`). `gradient` is linear or radial, with two or
  three colors that are **roles of the profile**, not RGB values, so a gradient follows the
  profile too; six presets (`dusk`, `ocean`, `ember`, `meadow`, `spotlight`, `mist`) are ready and
  the Settings panel goes round through them, and the colors, the shape and the direction can be
  changed one by one. `theme` is a background that we draw (no bundled picture, so nothing to
  license), in the colors of the profile. `image` is a PNG or a JPEG from a file.
- **The path of an image is untrusted**: absolute, at most 4096 bytes, no control character, no
  `..` component (`valid_image_path`); a wrong one is dropped when `config.toml` is read. That it
  is a regular file is checked by whoever opens it.
- **One wallpaper for all the screens**, drawn at the size of each. One for each screen is left
  for later: the table would need a key per output name, which the Settings panel would have to
  offer and the file to bound.
- **Whatever cannot be drawn is the color of the profile**: a picture that is missing, too large
  or damaged never leaves the screen without a background and never stops the service.
- **NixOS**: `programs.sysdeck.settings.wallpaper.*` are typed options with the same bounds
  (`nix/settings/config-toml.nix`).
