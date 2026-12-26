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
| `workspace` | `ext-workspace-v1`: the workspaces and the groups (a group for each screen), and showing one | built 2026-12-27; `sysdeck-bar` stands on it |
| `idle_notify` | `ext-idle-notify-v1`: to be told when nobody has touched the machine, and when somebody is back | built 2026-12-27; `sysdeck-sessiond` stands on it |
| `testing` (feature `testing`) | a compositor of the test for the programs that use the crate: `testing::data_control` follows a script (offers, selection, primary selection, `finished`) and tells what it was asked | built 2026-12-27 |

`color`: `ColorState::bind`, what the compositor supports (`Supported`, told once), `surface` (`SurfaceColor::set` with named primaries and a named transfer function and the perceptual intent, `unset`), `follow_surface` (the description the compositor prefers for a surface) and `follow_output` (what an output shows). Only **named** values are used, which is what the compositor of sysdeck announces (`color.md`); an ICC file is not sent, and one the compositor gives is closed without being read (the file descriptor of the event is dropped). A description is asked for only after the compositor said it supports it (`Refused::NotKnown`, `Refused::Unsupported`), so the protocol error `unsupported_feature` is not reached.

`data_control`: `DataControlState::bind`, `device` (a `Device` that follows a seat; dropping it stops and destroys the offers that wait), a `DataControlHandler` (`selection`, `primary_selection`, `finished`) and `Offer` (`mime_types`, at most 256 of at most 255 bytes with no repeats; `receive`, which refuses with `NotOffered` a type the offer does not have; dropped, it is destroyed). Only following and reading are written: no program of sysdeck offers a selection through this protocol. At most 8 offers wait for the compositor to say which is the selection. **A lesson of its tests:** the destroy of the offers that wait was first in a `Drop` of the data of the device, and the test hung: the library drops the data of an object while it holds its own lock, and a request sent from there waits for that lock for ever. A request is sent from the handle (`Device::drop`), never from a `Drop` of user data.

`workspace`: `WorkspaceState::bind`, handles that are the keys of a program's tables (`Workspace`, `Group`, clonable and comparable), a `WorkspaceHandler` told of names (cut at 255 bytes, at a letter), states (`Status`: active, urgent, hidden; bits of a later version are left out), the screens of a group and the workspaces in it, and `WorkspaceState::show` (asks for a workspace and commits). **The library destroys a workspace or a group right after it tells that it was removed**, so no program has to remember it (the bar did it by hand, and a forgotten one would stay for ever). At most 1024 workspaces and 64 groups are admitted; the rest are destroyed at once and what they say is not looked at. The limit is a `Places` counter (`places.rs`), which `color` uses too for its descriptions being asked for. What is not here: creating, deactivating, assigning and removing workspaces, which no program of sysdeck asks for.

`idle_notify`: `IdleNotifierState::bind`, `notify(seat, timeout, tag, queue)` returns a `Notification` (dropping it takes the wait back), and an `IdleNotifyHandler` with `idled(&tag)` and `resumed(&tag)`. The time is a `Duration`, cut to what a `u32` of milliseconds holds. **A change is told once:** `idled` after `idled`, or `resumed` with no `idled` before, is the compositor saying again what it said, so the program (which locks or suspends on `idled`) is not made to act twice. Only version 1 of the protocol is used.

**Not done, and said so:** `ColorHandler::described` is called when the information of a description is complete; a description given by coordinates (`primaries`, not named) or by a power curve is told as `None` in that part. The pointer of the compositor, the HDR luminance data of a surface (`set_luminances`, mastering display) and the Windows descriptions are not sent. Nothing here has been run against the compositor of sysdeck, only against the one of the test; the first user (`sysdeck-capture`, then `sysdeck-window`) is the first run against it.

## What comes next

The modules written for the fork (`image_copy_capture`, `foreign_toplevel_list`, and the `dmabuf` that was changed in a file of Smithay) are **written again here, one by one**, each from its protocol, each in its own pull request that also moves the clients that use it. Where the fork is left with only code that is not ours (shm, seat, compositor, layer shell, registry), whether it is still worth keeping or the clients go back to upstream is decided then.

## Origin and licenses (written 2026-12-27, asked for by the user)

This crate is **not a way around the MIT license**: MIT allows code to be reused inside a GPL project as long as its notice is kept. What is decided is to keep the licenses of the tree clean (`sysdeck-wayland` has GPL-3.0-or-later files only) and to say where each piece comes from.

- **The modules `color`, `data_control` and `workspace`** were first written for `sysdeck-client-toolkit` by the same author as the rest of this repository, with GPL-3.0-or-later headers, from the specification of each protocol. They are written again here, and the files of the toolkit are not copied.
- **The shape of a module** (`bind`, a handler, `delegate_...!`, `Dispatch` implementations, `event_created_child!`) is what `wayland-client` asks of any client, and it is the pattern that the toolkit follows too. It is the use of an API, not an implementation of a third party. **What cannot be certified** is that no line looks like one of the toolkit: the toolkit was read while the first versions were written, so the claim here is "written from the protocol, with the pattern of the library", not "nothing resembles it".
- **What stays MIT:** `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr` and `wayland-server` are dependencies, unmodified and not relicensed; `sysdeck-client-toolkit` keeps `MIT AND GPL-3.0-or-later` for the base that comes from Smithay (shm, seat, compositor, layer shell, registry, and the `dmabuf` file that was changed there). `cargo deny` checks the licenses of the dependencies as for every crate.
- **Left for its own pull request, if it is wanted:** a `THIRD-PARTY` file with the notices of the dependencies (or its generation with `cargo-about`). It has to be kept in step with `Cargo.lock`, so it is not mixed into this change.

## Decision: the toolkit is retired (2026-12-27, with the user)

**The aim is that the code of this repository that we write is all GPL-3.0-or-later, that a change to a Wayland client is one pull request in one repository, and that an assistant that works on it has all the context in one place.** So `sysdeck-client-toolkit` is to be retired, not kept as a second repository: every module that the clients use from it is written again here, from its protocol, in `sysdeck-wayland`. `sysdeck-compositor` is **not** part of this: it is the fork of Smithay of the server side, it is not new code, and it keeps its own repository and rules.

Code that is copied from upstream, if any is ever, keeps the license and the notice of its file: a copied file does not become ours by being in this repository, and "all GPL" is said only of what is written here. The order, one pull request each, is: what is already ours (`idle_notify`, `foreign_toplevel_list`, `image_copy_capture`, `dmabuf`); then the simple part that came from Smithay (registry, output, compositor, layer shell, session lock, activation); then `shm` (without `unsafe`: the pool maps memory today, and the rule of the repository only allows it in `sysdeck-pam`, so it is a design to decide first) and `seat` (keyboard with `xkbcommon`, pointer); and last the pin of the fork in `Cargo.toml`, `Cargo.lock`, `nix/cargo-lock.nix` and `packaging/rpm/sysdeck.spec` is removed and the fork archived. `sysdeck-window` (`winit`) will still bring the upstream `smithay-client-toolkit` as a transitive dependency: that is a dependency, not code of ours.
