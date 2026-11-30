#!/usr/bin/env bash
# usage: gate.sh <probe-runner> <directory with the control wasm files>
# Every enabled probe in the catalog must flag its vulnerable control and clear its fixed control.
set -euo pipefail
runner="$1"
controls="$2"
failed=0
while read -r id vulnerable fixed; do
  if [ "$vulnerable" = "null" ] || [ "$fixed" = "null" ]; then
    echo "FAIL $id is enabled but has no controls"
    failed=1
    continue
  fi
  flagged=$("$runner" "$controls/$vulnerable.wasm" | jq -r --arg id "$id" '[.probes[] | select(.probe == $id)][0].outcome')
  cleared=$("$runner" "$controls/$fixed.wasm" | jq -r --arg id "$id" '[.probes[] | select(.probe == $id)][0].outcome')
  if [ "$flagged" = "flagged" ] && [ "$cleared" = "clean" ]; then
    echo "pass $id: $vulnerable flagged, $fixed clean"
  else
    echo "FAIL $id: $vulnerable is $flagged, $fixed is $cleared"
    failed=1
  fi
done < <("$runner" --catalog | jq -r '.[] | select(.enabled) | [.id, .controls.vulnerable, .controls.fixed] | @tsv')
exit "$failed"
