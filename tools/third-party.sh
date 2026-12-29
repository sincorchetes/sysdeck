#!/bin/sh
# The notices of the third-party crates that sysdeck is built from (docs/design/third-party.md).
#
#   tools/third-party.sh           writes THIRD-PARTY, crates/sysdeck-wm/THIRD-PARTY and
#                                  crates/sysdeck-kiosk/THIRD-PARTY
#   tools/third-party.sh --check   says whether they are current, and changes nothing
#
# It needs `cargo-about` and `cargo` (`nix shell nixpkgs#cargo-about`, inside `devenv shell`), and
# works from what is already downloaded (`--offline`).
set -eu
cd "$(dirname "$0")/.."

generate() {
    cargo-about generate --offline -c about.toml "$@" about.hbs
}

if [ "${1:-}" = "--check" ]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    generate -o "$work/main"
    generate -m crates/sysdeck-wm/Cargo.toml -o "$work/wm"
    generate -m crates/sysdeck-kiosk/Cargo.toml -o "$work/kiosk"
    diff -q "$work/main" THIRD-PARTY
    diff -q "$work/wm" crates/sysdeck-wm/THIRD-PARTY
    diff -q "$work/kiosk" crates/sysdeck-kiosk/THIRD-PARTY
else
    generate -o THIRD-PARTY
    generate -m crates/sysdeck-wm/Cargo.toml -o crates/sysdeck-wm/THIRD-PARTY
    generate -m crates/sysdeck-kiosk/Cargo.toml -o crates/sysdeck-kiosk/THIRD-PARTY
fi
