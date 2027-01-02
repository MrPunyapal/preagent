#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: bash scripts/package-release.sh vVERSION" >&2
  exit 2
fi

tag="$1"
node scripts/release-check.cjs tag "$tag"

exe="preagent"
if [[ "$RUNNER_OS" == 'Windows' ]]; then
  exe="preagent.exe"
fi
if [[ ! -f "target/release/$exe" ]]; then
  echo "release binary missing: $exe" >&2
  exit 1
fi

mkdir -p dist
archive="preagent-${tag}-${RUNNER_OS}-${RUNNER_ARCH}.tar.gz"
tar -czf "dist/$archive" -C target/release "$exe"

(
  cd dist
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$archive" > "$archive.sha256"
    sha256sum -c "$archive.sha256"
  else
    shasum -a 256 "$archive" > "$archive.sha256"
    shasum -a 256 -c "$archive.sha256"
  fi
)

entry="$(tar -tzf "dist/$archive")"
if [[ "$entry" != "$exe" && "$entry" != "./$exe" ]]; then
  echo "release archive must contain only $exe: $entry" >&2
  exit 1
fi

# Test the actual, extracted package without adding it to PATH.
scratch="$(mktemp -d)"
trap 'rm -f -- "$scratch/$exe"; rmdir -- "$scratch"' EXIT
tar -xzf "dist/$archive" -C "$scratch"
(
  cd "$scratch"
  actual=$(PATH= "./$exe" --version)
  if [[ "$actual" != "preagent ${tag#v}" ]]; then
    echo "wrong extracted binary version: $actual" >&2
    exit 1
  fi
  PATH= "./$exe" --help >/dev/null
  PATH= "./$exe" quickstart >/dev/null
  PATH= "./$exe" help run >/dev/null
  prompt='Fix the failing login test'
  PATH= "./$exe" route --no-git "$prompt" >/dev/null
  for agent in codex claude opencode; do
    output=$(PATH= "./$exe" run --agent "$agent" --no-git --dry-run "$prompt")
    if [[ "$output" != *"Agent arguments: $agent "* || "$output" != *"\"$prompt\""* ||
          "$output" != *"No agent was started. Original prompt is unchanged."* ]]; then
      echo "unexpected extracted binary dry-run output for $agent" >&2
      exit 1
    fi
  done
)

echo "Verified dist/$archive"
