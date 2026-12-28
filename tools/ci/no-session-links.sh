#!/bin/sh
# AGENTS.md, "Sessions of the assistant": no commit message, title or description of a pull
# request names a session of an assistant or points to one.
#
#   tools/ci/no-session-links.sh BASE
#
# looks at the messages of the commits from BASE to HEAD and at PR_TITLE and PR_BODY, if they are
# in the environment. It prints which of them has a link, never the link itself.
set -eu

base=${1:?usage: no-session-links.sh BASE}
# The address of a conversation, and the trailer that carries one.
pattern='claude\.ai|Claude-Session:'
found=0

if git log "$base..HEAD" --format=%B | grep -Eiq "$pattern"; then
    echo "a commit message names a session of an assistant:"
    git log "$base..HEAD" --format='%h %s' | while read -r commit subject; do
        if git log -1 --format=%B "$commit" | grep -Eiq "$pattern"; then
            echo "  $commit $subject"
        fi
    done
    found=1
fi

if printf '%s' "${PR_TITLE:-}" | grep -Eiq "$pattern"; then
    echo "the title of the pull request names a session of an assistant"
    found=1
fi

if printf '%s' "${PR_BODY:-}" | grep -Eiq "$pattern"; then
    echo "the description of the pull request names a session of an assistant"
    found=1
fi

exit "$found"
