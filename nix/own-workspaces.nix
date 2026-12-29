# The crates that are a workspace of their own (`sysdeck-wm` and `sysdeck-kiosk`, each with its own
# lock file): the packages of the main workspace leave them out of their source, so that the
# `target/` and `mutants.out/` where they were built never enter the store.
lib: lib.fileset.unions [
  (lib.fileset.maybeMissing ../crates/sysdeck-wm)
  (lib.fileset.maybeMissing ../crates/sysdeck-kiosk)
]
