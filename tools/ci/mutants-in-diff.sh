#!/bin/sh
# Mutation tests of what a pull request changes: only the lines of its diff, and only in the
# crates it touches, each tested with its own tests.
#
#   tools/ci/mutants-in-diff.sh BASE
#
# It needs `cargo` and `cargo-mutants` (inside `devenv shell`). It ends with a status that is not
# zero when a mutant of a changed line is caught by no test, in either workspace.
#
# Not here: `crates/sysdeck-wm`, a workspace of its own whose mutants need a session
# (.cargo/mutants.toml), and `sysdeck-testutil`, which is the tests' own. `crates/sysdeck-kiosk` is a
# workspace of its own too: it is mutated in its folder, with its own `.cargo/mutants.toml`.
set -eu
cd "$(dirname "$0")/../.."

base=${1:?usage: mutants-in-diff.sh BASE}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
status=0

git diff "$base...HEAD" -- 'crates/*/src/*' > "$work/diff"

packages=$(
    git diff --name-only "$base...HEAD" -- 'crates/*/src/*' \
        | cut -d/ -f2 \
        | sort -u \
        | grep -vx -e sysdeck-wm -e sysdeck-testutil -e sysdeck-kiosk \
        || true
)

set --
for package in $packages; do
    # A crate that the pull request removed has no source left to mutate.
    if [ -f "crates/$package/Cargo.toml" ]; then
        set -- "$@" -p "$package"
    fi
done

if [ "$#" -eq 0 ]; then
    echo "no source of a crate of the workspace changed: nothing to mutate there"
else
    echo "mutating the changed lines of: $packages"
    cargo mutants --in-diff "$work/diff" --test-workspace false --jobs 2 "$@" || status=$?
fi

# The paths of its diff are the kiosk's own, as `cargo mutants` sees them from its folder.
git diff --relative=crates/sysdeck-kiosk "$base...HEAD" -- 'crates/sysdeck-kiosk/src/*' > "$work/kiosk.diff"
if [ -s "$work/kiosk.diff" ]; then
    echo "mutating the changed lines of: sysdeck-kiosk"
    (cd crates/sysdeck-kiosk && cargo mutants --in-diff "$work/kiosk.diff" --jobs 2) || {
        code=$?
        [ "$status" -ne 0 ] || status=$code
    }
else
    echo "no source of sysdeck-kiosk changed: nothing to mutate there"
fi

exit "$status"
