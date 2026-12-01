#!/bin/bash
# Runs a command with the memory of its whole process tree capped.
# FAIRYFLOW_TEST_MEMORY sets the cap (any systemd MemoryMax value); the default is 65% of RAM.
# See specs/018-editor-fixes/contracts/capped-script.md.
set -euo pipefail

# Nested call: an outer wrapper already holds the cap.
if [ "${FAIRYFLOW_CAPPED:-}" = 1 ]; then
    exec "$@"
fi

cap="${FAIRYFLOW_TEST_MEMORY:-65%}"

if ! err="$(systemd-run --user --scope --quiet --collect -p MemoryMax=1G true 2>&1)"; then
    echo "fairyflow: memory cap unavailable (${err%%$'\n'*}); running without it." >&2
    exec env FAIRYFLOW_CAPPED=1 "$@"
fi

# A scope inherits the caller's environment, so the marker is exported rather than passed.
export FAIRYFLOW_CAPPED=1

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
    echo "fairyflow: the test run reached its memory limit ($cap) and a process was killed. Set FAIRYFLOW_TEST_MEMORY (e.g. FAIRYFLOW_TEST_MEMORY=24G) to change it." >&2
    if [ "$status" -eq 0 ]; then
        status=137
    fi
fi
exit "$status"
' fairyflow-capped "$cap" "$@"
