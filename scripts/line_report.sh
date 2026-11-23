#!/bin/bash
# Lists the production source files over the length limit and exits non-zero if there are any
# (feature 024, FR-024, SC-007). Generated files, tests, fixtures and lockfiles do not count.
set -euo pipefail
cd "$(dirname "$0")/.."
limit="${LINE_LIMIT:-1500}"

files() {
    git ls-files --cached --others --exclude-standard '*.rs' '*.py' '*.ts' '*.tsx' ':!:web/src/connection/generated/*' |
        grep -v -E '(^|/)(tests?|fixtures)/|\.test\.tsx?$|\.spec\.tsx?$|lock' || true
}

total=0
over=0
while read -r file; do
    [ -f "$file" ] || continue
    lines=$(wc -l <"$file")
    total=$((total + lines))
    if [ "$lines" -gt "$limit" ]; then
        printf '%6d  %s\n' "$lines" "$file"
        over=$((over + 1))
    fi
done < <(files)

echo "production lines: $total"
if [ "$over" -gt 0 ]; then
    echo "$over file(s) over $limit lines" >&2
    exit 1
fi
