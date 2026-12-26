# Third-party notices: `THIRD-PARTY`

**Written 2026-12-26, asked for by the user.** sysdeck is GPL-3.0-or-later (`LICENSE`). Most of what is built into it is crates of other people under MIT, Apache-2.0 and other licenses that ask for their notice to travel with a binary or a package. `THIRD-PARTY` is that notice, **generated** from the lock files and not written by hand.

## What is where

- `THIRD-PARTY` (root): the crates of the main workspace (`Cargo.lock`), grouped by license, each with the crates that use it and the full text. `crates/sysdeck-wm/THIRD-PARTY`: the same for the compositor, a workspace of its own with its own lock.
- Not listed: the crates of sysdeck itself, and `vendor/rustables`, a patched copy of a GPL-3.0-or-later crate (`vendor/README.md`). Listed, on purpose: the two forks of Smithay (`sysdeck-client-toolkit`, `sysdeck-compositor`), which are MIT for what comes from Smithay and GPL-3.0-or-later for what was written for them. `sysdeck-client-toolkit` goes away when the clients no longer stand on it (`wayland-client.md`, "Decision: the toolkit is retired").
- `about.toml` (the licenses it accepts, the same as `deny.toml`; build and test dependencies are not distributed, so they are left out), `about.hbs` (the template) and `tools/third-party.sh` (writes both files, or with `--check` says whether they are current).

## How to keep it current

1. After a change of `Cargo.lock` or of `crates/sysdeck-wm/Cargo.lock` (a new dependency, a version that moved, the pin of a fork): `tools/third-party.sh`, inside `devenv shell` with `cargo-about` (`nix shell nixpkgs#cargo-about`), and commit both files with the change.
2. **`cargo test -p sysdeck-core --test third_party`** says it is stale when `THIRD-PARTY` lists a crate or a version that the lock file does not have (a version that moved, a crate that left). It needs no tool, so it runs with every `cargo test`.
3. **`tools/third-party.sh --check`** is the exact check: it also catches a crate that **came** and is not listed, which the test cannot tell (the test does not know which crates of the lock are only for building or testing). **There is no CI service in this repository**, so this is run by hand, or from a hook if the user wants one: `devenv.nix` was not touched for it (it has changes of the user that are not committed).

## Packaging

`packaging/rpm/sysdeck.spec` installs `THIRD-PARTY` with `LICENSE` in each package (`%license`). **Not done:** the derivations of Nix (`nix/*-package.nix`) do not install `LICENSE` or `THIRD-PARTY` either, and the deb and Arch packaging (`packaging/deb`, `packaging/arch`) were not looked at. A binary that is distributed from there needs the notice with it.

## Open, on purpose (written as it was decided)

This file puts the notices in order; it does **not** close the licensing of sysdeck. Left open, to be done before sysdeck is given to others:

- **A legal review** of the MIT/GPL mixture that is still in `sysdeck-client-toolkit` (the base from Smithay: shm, seat, compositor, layer shell, and the `dmabuf` file that was changed in it) while it is being retired, and of the same mixture in `sysdeck-compositor`, which stays. By someone qualified in free software licenses; an assistant is not.
- **The authorship of code written by an assistant** (most of this repository is): whether and to whom it belongs varies by country and is not settled. The commits carry `Co-Authored-By`; that is transparency, not an answer.
- **That no line of the new `sysdeck-wayland` resembles the toolkit** cannot be certified: the toolkit was read while the first versions were written (`wayland-client.md`, "Origin and licenses").
- **Nix, deb and Arch packages** do not carry the notices yet (above).
- **The bar on two real screens** (the laptop), and the rest of `wm-checks.md`, are not run.
