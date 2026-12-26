# The lock file of the main workspace, for every package that is built from it. It has no
# dependency that is a git repository, so it needs no hashes; the next one that is needs its hash
# here (`nix hash path --type sha256 --sri` of a clean checkout of its `rev`).
{
  lockFile = ../Cargo.lock;
}
