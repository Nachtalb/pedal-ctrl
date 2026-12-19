#!/usr/bin/env bash
# Release notes from the semantic commit subjects since the previous tag.
# Usage: release-notes.sh <tag>  (prints Markdown)
set -euo pipefail
tag=$1
repo=${GITHUB_REPOSITORY:-Nachtalb/pedal-ctrl}
prev=$(git describe --tags --abbrev=0 "$tag^" 2>/dev/null || true)
range=${prev:+$prev..}$tag

section() { # title, type regex
  local lines
  lines=$(git log --no-merges --reverse --format='%s%x09%h' "$range" |
    grep -E "^($2)(\([^)]*\))?!?: " |
    sed -E -e 's/^[a-z]+\(([^)]*)\)!?: /- **\1:** /' -e 's/^[a-z]+!?: /- /' \
      -e "s|\t(.*)$| ([\1](https://github.com/$repo/commit/\1))|" || true)
  [ -n "$lines" ] && printf '## %s\n\n%s\n\n' "$1" "$lines"
  return 0
}

section Features feat
section Fixes fix
section Performance perf
section Other 'refactor|build|ci|docs|style|test|chore|revert'
if [ -n "$prev" ]; then echo "**Full changelog:** https://github.com/$repo/compare/$prev...$tag"; fi
