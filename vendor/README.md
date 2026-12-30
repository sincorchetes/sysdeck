# Vendored crates

Each is a copy from crates.io with small changes, marked `sysdeck patch` in the source, and wired
with `[patch.crates-io]`. The code is the dependency's: it keeps its own `unsafe`, which the rule of
`AGENTS.md` allows for a dependency, and is exempt from the size limit. Drop a copy once upstream has
the change.

`crates/sysdeck-core/tests/vendor_patches.rs` fails if a lock file takes `wayland-backend` or
`libseat` from crates.io instead of from here, or a version other than the copy's: a `cargo update`
past the copy would leave the patch unused with only a warning. To move to a newer version, copy it
here with the change and its test again.

## rustables 0.9.0 (GPL-3.0-or-later)

Two small changes:

- `src/query.rs` gains `list_objects_in_family` and `get_list_of_objects_in_family`, so a
  dump can ask the kernel for one protocol family. The stock crate always sends `unspec`,
  and with a table name filter the kernel then returns only the `ip` rules, never the
  `ip6` ones.
- `src/table.rs` and `src/chain.rs` gain `Table::family()` and `Chain::family()`, the
  getters the stock crate lacks.

Examples are not included.

## wayland-backend 0.3.17 (MIT)

Patched in the main workspace and in the kiosk's. Two changes in `src/rs/server_impl/client.rs`
(`docs/design/kiosk-audit.md`, F1): a string of length 0 (null) where the protocol does not allow
one panicked the server, in `wl_registry.bind` (`unreachable!()`) and in every generated parser
(`unwrap()`). The bind posts `wl_display.error` (`invalid_method`) instead, and `process_request`
refuses a null string whose argument is not `Str(AllowNull::Yes)` before the parsers see it. Any
client could end the compositor before; now it is disconnected. Tested by
`crates/sysdeck-kiosk-wayland/src/tests/nulls.rs`, which fails without the patch. Upstream `master`
had the same code on 2026-12-29; sending the fix there is the user's to decide.

Tests are not included.

## libseat 0.2.4 (MIT)

Patched in the kiosk's workspace (the only user). `Device` held the descriptor that libseat hands
out as a bare number and never closed it, while `libseat_close_device` does not close it either
(wlroots and Smithay close it themselves). So every hand-back of the devices at a change of console
leaked the card and every device of input, until the kiosk passed its limit of descriptors and
ended (audit of 2026-12-30, S-04). `Device` owns an `OwnedFd` now, made in the `unsafe` that was
already there, and `close_device` closes it after libseat is told. Tested by
`crates/sysdeck-kiosk/src/session/tests.rs`, which counts the descriptors and fails without it.
