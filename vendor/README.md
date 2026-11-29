# Vendored crates

## rustables 0.9.0 (GPL-3.0-or-later)

Copied from crates.io, with two small changes (marked `sysdeck patch` in the source):

- `src/query.rs` gains `list_objects_in_family` and `get_list_of_objects_in_family`, so a
  dump can ask the kernel for one protocol family. The stock crate always sends `unspec`,
  and with a table name filter the kernel then returns only the `ip` rules, never the
  `ip6` ones.
- `src/table.rs` and `src/chain.rs` gain `Table::family()` and `Chain::family()`, the
  getters the stock crate lacks.

Examples are not included. Drop this copy once upstream offers both.
