# The client side of Wayland: `sysdeck-wayland`

**Decided 2026-12-26 with the user, started the same day.** The programs of the session (bar, lock screen, notices, password window, recorder, portal, clipboard, idle) talk to the compositor through protocols that `wayland-protocols` only generates as raw objects. Until now the typed, bounded side of each protocol was written in `sysdeck-client-toolkit`, a fork of the client-toolkit of Smithay (MIT). `sysdeck-wayland` is where **new** work of that kind goes, in this repository.

## Why a crate of its own, and not the fork

- **The license stays one.** The fork mixes MIT and GPL-3.0-or-later files; whatever we write for it is ours but sits next to code that is not. `sysdeck-wayland` has only GPL-3.0-or-later files, and takes `wayland-client`, `wayland-protocols` and `wayland-server` (tests) as dependencies, which is what a dependency is for: no MIT code is copied into the repository, and `LICENSE` does not change.
- **One pull request instead of two.** A change in a module of the fork meant a PR there, moving the pin in four places (`Cargo.toml`, `Cargo.lock`, `nix/cargo-lock.nix`, `packaging/rpm/sysdeck.spec`) and the hash of a clean checkout. In the workspace it is one PR, with the same checks as every crate: 300 lines a file, no `unsafe`, mutation tests.
- **Written from the protocol, not from the toolkit.** Each module is written from the XML of its protocol (`wayland-protocols/protocols/`). Nothing is copied or adapted from a file of the toolkit; the only shapes shared are the ones the `Dispatch` trait of `wayland-client` forces.

## What it promises (`src/lib.rs`)

- What the compositor sends is **bounded before it is kept** (a list of names at 64, no repeats; at most 8 descriptions asked for at once on one watch). What is not understood is left out; nothing in the crate panics on what a compositor says (the lints of the repository deny `unwrap`, `expect`, `panic` and indexing outside tests).
- The handlers get **typed values** (`Description`, `Supported`), not objects of the protocol; a program calls what it watches by a `Tag` of its own and gets it back with each answer.
- **What a module creates it destroys:** dropping a handle (`SurfaceColor`, `SurfaceFollow`, `OutputFollow`) sends the destructor of its object.
- Each module has a test with a **compositor of the test in the same process** (`wayland-server` over a socket pair), so the glue is tried and not left for a virtual machine.

## What is in it

| Module | Protocol | Status |
| --- | --- | --- |
| `color` | `wp_color_management_v1` (version 1 to 2) | built 2026-12-26 |
| `data_control` | `wlr-data-control` (version 1 to 2): following the clipboard and reading an offer | built 2026-12-27; `sysdeck-clipboardd` stands on it |
| `testing` (feature `testing`) | a compositor of the test for the programs that use the crate: `testing::data_control` follows a script (offers, selection, primary selection, `finished`) and tells what it was asked | built 2026-12-27 |

`color`: `ColorState::bind`, what the compositor supports (`Supported`, told once), `surface` (`SurfaceColor::set` with named primaries and a named transfer function and the perceptual intent, `unset`), `follow_surface` (the description the compositor prefers for a surface) and `follow_output` (what an output shows). Only **named** values are used, which is what the compositor of sysdeck announces (`color.md`); an ICC file is not sent, and one the compositor gives is closed without being read (the file descriptor of the event is dropped). A description is asked for only after the compositor said it supports it (`Refused::NotKnown`, `Refused::Unsupported`), so the protocol error `unsupported_feature` is not reached.

`data_control`: `DataControlState::bind`, `device` (a `Device` that follows a seat; dropping it stops and destroys the offers that wait), a `DataControlHandler` (`selection`, `primary_selection`, `finished`) and `Offer` (`mime_types`, at most 256 of at most 255 bytes with no repeats; `receive`, which refuses with `NotOffered` a type the offer does not have; dropped, it is destroyed). Only following and reading are written: no program of sysdeck offers a selection through this protocol. At most 8 offers wait for the compositor to say which is the selection. **A lesson of its tests:** the destroy of the offers that wait was first in a `Drop` of the data of the device, and the test hung: the library drops the data of an object while it holds its own lock, and a request sent from there waits for that lock for ever. A request is sent from the handle (`Device::drop`), never from a `Drop` of user data.

**Not done, and said so:** `ColorHandler::described` is called when the information of a description is complete; a description given by coordinates (`primaries`, not named) or by a power curve is told as `None` in that part. The pointer of the compositor, the HDR luminance data of a surface (`set_luminances`, mastering display) and the Windows descriptions are not sent. Nothing here has been run against the compositor of sysdeck, only against the one of the test; the first user (`sysdeck-capture`, then `sysdeck-window`) is the first run against it.

## What comes next

The modules written for the fork (`workspace`, `image_copy_capture`, `idle_notify`, `foreign_toplevel_list`, and the `dmabuf` that was changed in a file of Smithay) are **written again here, one by one**, each from its protocol, each in its own pull request that also moves the clients that use it. Where the fork is left with only code that is not ours (shm, seat, compositor, layer shell, registry), whether it is still worth keeping or the clients go back to upstream is decided then.
