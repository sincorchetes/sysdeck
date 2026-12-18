# MIME types and default applications

**Decided 2026-12-18 with the user. Steps 1 (the library crate `sysdeck-mimeapps`) and 2 (the panel `sysdeck-mime`) are built.** The rules in `AGENTS.md` apply.

## Scope

The user sees which MIME types exist, which applications can open each one, which one is the default, and changes that: set or unset the default, add or remove an association. It is the work of `xdg-mime`, `xdg-settings` and `gio mime`, **without spawning any of them**: the files are read and written directly.

## The files

- **Written: only `$XDG_CONFIG_HOME/mimeapps.list`** (default `~/.config/mimeapps.list`), per the freedesktop *Association between MIME types and applications* spec: the groups `[Default Applications]`, `[Added Associations]` and `[Removed Associations]`, keys are MIME types, values are `;`-separated desktop file ids. Nothing else is ever written; the system files and the desktop files are read only.
- **Read:** the `mimeapps.list` of `$XDG_CONFIG_DIRS`, of `$XDG_DATA_HOME/applications` and of `$XDG_DATA_DIRS/applications` (lower priority than the user's, in the order of the spec); `mime/types`, `mime/globs2` and `mime/<type>.xml` (the description, English only) of every data dir; and `applications/**/*.desktop` for `Name`, `NoDisplay`, `Hidden`, `Type` and `MimeType=`.

## Decisions

- **Nothing the user wrote is lost.** The file is kept as lines. Unknown groups, unknown keys, comments, blank lines and the order are kept as they are; only the line of the key that changes is rewritten (or one added at the end of its group, or a group at the end of the file). Lines the parser does not understand are kept. The only normalization: the file ends with one newline.
- **`mimeinfo.cache` is not read.** It is derived from the same desktop files that are read here, so what can open a type comes from `MimeType=` directly. Wildcards (`text/*`), aliases and subclasses are not followed, and the desktop-specific files (`$XDG_CURRENT_DESKTOP-mimeapps.list`) are not read: the user's own file is the one that is edited, and that is the one that wins.
- **Operations are pure.** `MimeApps` in, `MimeApps` out; only `save_user` touches the disk. `set_default` puts the id first (the others stay as fallbacks) and takes it out of the removed list; `add_association` adds it and takes it out of the removed list; `remove_association` takes it out of added and default and puts it in removed; `unset_default` drops the key.
- **A default only counts if the app is installed.** The resolver skips ids with no desktop file. With no explicit default the first candidate is reported, flagged as not explicit.
- **The file is replaced, not edited in place.** If it was a symlink (dotfile managers), the link is replaced by a regular file; that is what `xdg-mime` does too.

## Security

- **Everything read is untrusted** (a desktop file of a package, the file of a home folder, the environment). Bounds, checked before anything is allocated: 1 MiB for `mimeapps.list`, 64 KiB per line, 50 000 lines, 10 000 entries, 256 ids per key, 16 data dirs, 64 KiB per desktop file or XML, 20 000 apps and 20 000 types, 1 024 types per app, 64 globs per type, 4 levels of folders. A file with a NUL byte, that is not UTF-8, or that is over a bound is an **error for the user's file** and **skipped for the system's**. Nothing panics on any input (tested with hostile input).
- **Names are validated** before they are written: a MIME type is `type/subtype` of ASCII letters, digits and `+-._`, at most 255 bytes; a desktop id is ASCII `[A-Za-z0-9._+@:~-]` ending in `.desktop`, at most 255 bytes. No `;`, `=`, newline or `/` can reach the file.
- **Anti-TOCTOU:** `save_user` takes the file as it was loaded and the new one; right before writing it re-reads the file and refuses (`Error::Changed`) if it is not what the user looked at.
- **Atomic write:** a temporary file in the same folder (`create_new`, mode `0600`, never follows a link), `fsync`, `rename`, `fsync` of the folder; the temporary file is removed on failure. The folder is created with `0700` if it is missing.
- No `unsafe`, no process, no network, no new dependency (only `std`).

## Steps

1. **`sysdeck-mimeapps`** (this crate): parse and write, the catalog of types and apps, the resolver, the operations. Unit tests, integration tests with temporary folders, mutation tests.
2. The panel (`sysdeck-mime`) and its feature in `sysdeck`.

## Built: step 2, the panel (`sysdeck-mime`)

The panel "MIME types" is its own crate and an optional feature `mime` of `sysdeck`, after Apps. It runs no process: every read and write is a job on a blocking task over `sysdeck-mimeapps`, never on the thread that draws.

- **List.** Every type grouped by category (the part before the `/`), with its English description and the application that opens it now. An application that is only the first candidate, nobody's choice, is marked with `~`. The path of the file that is written is shown above the list.
- **Keys.** `j`/`k`, `PgUp`/`PgDn`, `Home`/`End` move; `/` types a filter (type, description or application, case does not matter; the panel takes the typed text with `captures_text`), `Enter` applies it and `Esc` clears it; `Enter` on a type opens the picker of the applications that open it to choose the new default (`set_default`); `x` unsets the user's default; `a` opens the picker of every application that says it opens the type, to add an association; `d` opens the picker of those that open it now, to remove one; `r` reads the files again. In the picker `j`/`k` move, `Enter` chooses and `Esc` cancels.
- **Writes** go through `save_user(loaded, new)` with the file as it was on screen. If someone else wrote it meanwhile (`Error::Changed`) nothing is written, the panel reads the files again and says so. After every write the files are read again, so the screen always shows what is on disk. A user file that cannot be used (a NUL byte, not UTF-8, over a bound) is shown with its path and the reason, and nothing is written.
- **Untrusted text.** Names, descriptions, application names and error texts are drawn with control characters replaced by spaces and cut to a length; the typed filter is at most 64 characters.
- **Tried:** unit tests of the keys and the state, drawing on a `TestBackend`, jobs against temporary folders (set, unset, add, remove, a file changed meanwhile, a file that cannot be used, invalid names), the catalogs having the same keys, the registry list, and mutation testing of the crate (137 mutants: 119 caught, 18 unviable, none missed).
- **Not tried:** a real session with a real `mimeapps.list` and the real MIME database of a distribution (thousands of types: the reading is done on a task, but its time was not measured), and the es-ES texts on a screen.
