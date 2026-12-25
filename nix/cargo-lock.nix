# The lock file of the main workspace, for every package that is built from it. The one dependency
# that is a git repository needs its hash here (`nix hash path --type sha256 --sri` of a clean checkout
# of the `rev` in `Cargo.toml`); it changes with the `rev`, and in no other place.
{
  lockFile = ../Cargo.lock;
  outputHashes."sysdeck-client-toolkit-0.1.0" = "sha256-1+Mo0rFpcMmg9Pb2VllJYMMYpOlCIWfo4cg8cV9HbJg=";
}
