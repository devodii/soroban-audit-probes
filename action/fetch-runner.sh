#!/usr/bin/env bash
set -euo pipefail

if [ -n "$RUNNER" ]; then
  echo "PROBE_RUNNER=$(realpath "$RUNNER")" >> "$GITHUB_ENV"
  exit 0
fi

asset=probe-runner-linux-x86_64
directory="$RUNNER_TEMP/probe-runner"
mkdir -p "$directory"
if [ "$VERSION" = latest ]; then
  gh release download --repo "$ACTION_REPOSITORY" --pattern "$asset" --dir "$directory"
else
  gh release download "$VERSION" --repo "$ACTION_REPOSITORY" --pattern "$asset" --dir "$directory"
fi
gh attestation verify "$directory/$asset" --repo "$ACTION_REPOSITORY"
chmod +x "$directory/$asset"
echo "PROBE_RUNNER=$directory/$asset" >> "$GITHUB_ENV"
