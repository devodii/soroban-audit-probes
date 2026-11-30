#!/usr/bin/env bash
set -euo pipefail
shopt -s nullglob globstar

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# shellcheck disable=SC2206
files=($WASM)
if [ "${#files[@]}" -eq 0 ]; then
  echo "::error::No WASM file matches '$WASM'. Build the contract first."
  exit 1
fi

certain=0
flagged=0
echo "## Soroban audit probes" >> "$GITHUB_STEP_SUMMARY"
for file in "${files[@]}"; do
  origin=$(jq -nc --arg repo "$GITHUB_REPOSITORY" --arg commit "$GITHUB_SHA" '{kind: "repo-build", repo: $repo, commit: $commit}')
  report=$("$PROBE_RUNNER" "$file" --origin "$origin")
  inspect=""
  if [ "$(wc -c < "$file")" -le 60000 ] && [ "$(jq '[.probes[] | select(.outcome == "flagged")] | length' <<< "$report")" -gt 0 ]; then
    owner="${ACTION_REPOSITORY%%/*}"
    names=$(jq -r '[.decompiled[].function] | join(",")' <<< "$report")
    inspect="https://${owner}.github.io/${ACTION_REPOSITORY#*/}/inspect.html#fn=${names}&w=$(base64 < "$file" | tr -d '\n' | tr '+/' '-_' | tr -d '=')"
  fi
  jq -r --arg file "$(basename "$file")" --arg inspect "$inspect" -f "$here/summary.jq" <<< "$report" >> "$GITHUB_STEP_SUMMARY"
  jq -r -f "$here/trace.jq" <<< "$report"
  jq -r --arg inspect "$inspect" -f "$here/decompiled.jq" <<< "$report"
  jq -r -f "$here/annotations.jq" <<< "$report"
  certain=$((certain + $(jq '[.probes[] | select(.confidence == "certain")] | length' <<< "$report")))
  flagged=$((flagged + $(jq '[.probes[] | select(.outcome == "flagged")] | length' <<< "$report")))
done

echo "$flagged probes flagged something, $certain of them certain. The calls and decompiled code are in the groups above, and the full table is on the run Summary page."
case "$FAIL_ON" in
  certain) [ "$certain" -eq 0 ] ;;
  flagged) [ "$flagged" -eq 0 ] ;;
  never) true ;;
  *) echo "::error::fail-on must be certain, flagged or never"; false ;;
esac
