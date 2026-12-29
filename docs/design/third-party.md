# Third-party notices: `THIRD-PARTY`

**Written 2026-12-26, asked for by the user.** sysdeck is GPL-3.0-or-later (`LICENSE`). Most of what is built into it is crates of other people under MIT, Apache-2.0 and other licenses that ask for their notice to travel with a binary or a package. `THIRD-PARTY` is that notice, **generated** from the lock files and not written by hand.

## What is where

- `THIRD-PARTY` (root): the crates of the main workspace (`Cargo.lock`), grouped by license, each with the crates that use it and the full text. `crates/sysdeck-wm/THIRD-PARTY`: the same for the compositor, a workspace of its own with its own lock. `crates/sysdeck-kiosk/THIRD-PARTY`: the same for the kiosk of the login screen (a third workspace, with its own lock: `drm`, `libseat`, `input` and what they stand on, all MIT but one Unicode license), installed by `nix/kiosk-package.nix` in `share/licenses/sysdeck-kiosk/`. The packagings of the other distributions do not carry the kiosk yet, so they carry no notice for it.
- Not listed: the crates of sysdeck itself, and `vendor/rustables`, a patched copy of a GPL-3.0-or-later crate (`vendor/README.md`). Listed, on purpose: the fork of Smithay `sysdeck-compositor`, which is MIT for what comes from Smithay and GPL-3.0-or-later for what was written for it. The other fork, `sysdeck-client-toolkit`, is retired: no client stands on it (`wayland-client.md`).
- `about.toml` (the licenses it accepts, the same as `deny.toml`; build and test dependencies are not distributed, so they are left out), `about.hbs` (the template) and `tools/third-party.sh` (writes both files, or with `--check` says whether they are current).

## How to keep it current

1. After a change of `Cargo.lock`, of `crates/sysdeck-wm/Cargo.lock` or of `crates/sysdeck-kiosk/Cargo.lock` (a new dependency, a version that moved, the pin of a fork): `tools/third-party.sh`, inside `devenv shell` with `cargo-about` (`nix shell nixpkgs#cargo-about`), and commit both files with the change.
2. **`cargo test -p sysdeck-core --test third_party`** says it is stale when `THIRD-PARTY` lists a crate or a version that the lock file does not have (a version that moved, a crate that left). It needs no tool, so it runs with every `cargo test`.
3. **`tools/third-party.sh --check`** is the exact check: it also catches a crate that **came** and is not listed, which the test cannot tell (the test does not know which crates of the lock are only for building or testing). **There is no CI service in this repository**, so this is run by hand, or from a hook if the user wants one: `devenv.nix` was not touched for it (it has changes of the user that are not committed).

## Packaging

`packaging/rpm/sysdeck.spec` installs `THIRD-PARTY` with `LICENSE` in each package (`%license`). **The other packagings carry them too now** (one source, the files of the repository, so they cannot drift): the derivations of Nix put `LICENSE` and `THIRD-PARTY` in `$out/share/licenses/<name>/` (`nix/notices.nix`, used by every `nix/*-package.nix` and `nix/window.nix`), the `.deb` has `THIRD-PARTY` beside its `copyright` (`packaging/deb/make-deb.sh`), and the Arch packages put both in `/usr/share/licenses/<pkgname>/` (`packaging/arch/PKGBUILD`). The compositor (`nix/wm-package.nix`) installs `crates/sysdeck-wm/THIRD-PARTY`, its own, with `notices.installFrom`. **Built and looked at (2026-12-26, in containers with Docker):** the three `.deb` (Debian trixie), the three Arch packages (`makepkg --nodeps`) and the three RPMs (AlmaLinux 10, `rpmbuild -ba` offline from the two tarballs) each hold `LICENSE` and `THIRD-PARTY`; the RPMs install on a clean AlmaLinux 10; and the Nix packages of `sysdeck-lock`, `sysdeck-portal` and `sysdeck-wm` hold both. **Not done:** the other Nix packages were only evaluated, and no package was installed on a real machine or in a virtual machine with systemd. Making the RPM build found two faults that were there before and are fixed: a `default-features = false` that cargo 1.97 refuses (`sysdeck-backup-key`) and the sockets and timers of the backups, which the `.spec` did not list.

## After the toolkit (all six clients moved)

**What is ours and what is not.** `sysdeck-wayland` is written from the XML of each protocol and every file of it is GPL-3.0-or-later (`// SPDX-License-Identifier: GPL-3.0-or-later`). What it stands on is a dependency, unmodified, and listed in `THIRD-PARTY`: `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr` and `wayland-server` (tests only), `calloop` and `calloop-wayland-source` (re-exported to the clients), and `xkbcommon` with `default-features = false` (the keyboard); all MIT. The upstream `smithay-client-toolkit` is still in the build, MIT, but as a dependency of `winit` (`sysdeck-window`), not of our code. The compositor still stands on the fork `sysdeck-compositor`.

**What is not closed by this**, and is not claimed:

- **The legal review** below was **not done**. It now covers the history: the toolkit fork (to be archived by the user on GitHub, not by an assistant) keeps the MIT code it had, and the same mixture is in `sysdeck-compositor`.
- **Resemblance:** the toolkit was read while the first modules of `sysdeck-wayland` were written; that no line resembles it cannot be certified (`wayland-client.md`, "Origin and licenses").
- **What no virtual machine reaches** (none of it has been in a real session; `wm-checks.md`, section 8): `linux-dmabuf` v5 on the Intel Arc laptop and the HDR television; the bar on two real screens; a held arrow repeating in the bar (the VMs press no key for long); the six clients together in one real session; hostile keymaps against the C parser of `libxkbcommon`; dead keys and layouts with several keysyms in one key; the cost of the copy to shared memory through a client.
- **The RPM** was built and installed in a clean AlmaLinux 10 (above), not on a real machine; the notices are in every package.

## Open, on purpose (written as it was decided)

This file puts the notices in order; it does **not** close the licensing of sysdeck. Left open, to be done before sysdeck is given to others:

- **A legal review** of the MIT/GPL mixture that was in `sysdeck-client-toolkit` (the base from Smithay: shm, seat, compositor, layer shell, and the `dmabuf` file that was changed in it), now retired, and of the same mixture in `sysdeck-compositor`, which stays. By someone qualified in free software licenses; an assistant is not.
- **The authorship of code written by an assistant** (most of this repository is): whether and to whom it belongs varies by country and is not settled. The commits carry `Co-Authored-By`; that is transparency, not an answer.
- **That no line of the new `sysdeck-wayland` resembles the toolkit** cannot be certified: the toolkit was read while the first versions were written (`wayland-client.md`, "Origin and licenses").
- **The packages** (RPM, `.deb`, Arch, Nix) carry the notices and were built, but not installed on a real machine (above).
- **The bar on two real screens** (the laptop), and the rest of `wm-checks.md`, are not run.
