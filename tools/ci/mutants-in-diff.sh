#!/bin/sh
# Mutation tests of what a pull request changes: only the lines of its diff, and only in the
# crates it touches, each tested with its own tests.
#
#   tools/ci/mutants-in-diff.sh BASE
#
# It needs `cargo` and `cargo-mutants` (inside `devenv shell`). It ends with the status of
# `cargo mutants`: not zero when a mutant of a changed line is caught by no test.
#
# Not here: `crates/sysdeck-wm`, a workspace of its own whose mutants need a session
# (.cargo/mutants.toml), and `sysdeck-testutil`, which is the tests' own.
set -eu
cd "$(dirname "$0")/../.."

base=${1:?usage: mutants-in-diff.sh BASE}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

git diff "$base...HEAD" -- 'crates/*/src/*' > "$work/diff"

packages=$(
    git diff --name-only "$base...HEAD" -- 'crates/*/src/*' \
        | cut -d/ -f2 \
        | sort -u \
        | grep -vx -e sysdeck-wm -e sysdeck-testutil \
        || true
)

if [ -z "$packages" ]; then
    echo "no source of a crate changed: nothing to mutate"
    exit 0
fi

set --
for package in $packages; do
    # A crate that the pull request removed has no source left to mutate.
    if [ -f "crates/$package/Cargo.toml" ]; then
        set -- "$@" -p "$package"
    fi
done

if [ "$#" -eq 0 ]; then
    echo "the crates that changed are gone: nothing to mutate"
    exit 0
fi

echo "mutating the changed lines of: $packages"
cargo mutants --in-diff "$work/diff" --test-workspace false --jobs 2 "$@"
