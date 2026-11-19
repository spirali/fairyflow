#!/bin/bash
# Runs a command with the memory of its whole process tree capped.
# FF2_TEST_MEMORY sets the cap (any systemd MemoryMax value); the default is 50% of RAM.
# See specs/018-editor-fixes/contracts/capped-script.md.
set -euo pipefail

# Nested call: an outer wrapper already holds the cap.
if [ "${FF2_CAPPED:-}" = 1 ]; then
    exec "$@"
fi

cap="${FF2_TEST_MEMORY:-50%}"

if ! err="$(systemd-run --user --scope --quiet --collect -p MemoryMax=1G true 2>&1)"; then
    echo "ff2: memory cap unavailable (${err%%$'\n'*}); running without it." >&2
    exec env FF2_CAPPED=1 "$@"
fi

# A scope inherits the caller's environment, so the marker is exported rather than passed.
export FF2_CAPPED=1

exec systemd-run --user --scope --quiet --collect \
    -p MemoryMax="$cap" -p MemorySwapMax=0 -p OOMPolicy=continue -- \
    bash -c '
cap=$1
shift
status=0
"$@" || status=$?
events="/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/memory.events"
kills=0
if [ -r "$events" ]; then
    kills="$(awk "\$1 == \"oom_kill\" { print \$2 }" "$events")"
fi
if [ "${kills:-0}" -gt 0 ]; then
    echo "ff2: the test run reached its memory limit ($cap) and a process was killed. Set FF2_TEST_MEMORY (e.g. FF2_TEST_MEMORY=24G) to change it." >&2
    if [ "$status" -eq 0 ]; then
        status=137
    fi
fi
exit "$status"
' ff2-capped "$cap" "$@"
