#!/usr/bin/env bash
# Called only by the tag workflow. A cache hit is never a release input.
set -euo pipefail

version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
if [[ $GITHUB_REF_NAME != "v$version" ]]; then
    echo "::error::Expected v$version from Cargo.toml, got $GITHUB_REF_NAME"
    exit 1
fi
echo "version=$version" >> "$GITHUB_OUTPUT"

# Only a successful push to this repository's main branch at this exact
# revision can supply packages. Missing or expired artifacts mean a full build.
actions="repos/$GITHUB_REPOSITORY/actions"
find_build() {
    local run
    run=$(gh api --method GET "$actions/workflows/desktop.yml/runs" \
        -f event=push -f branch=main -f status=success -f head_sha="$GITHUB_SHA" |
        jq -r --arg sha "$GITHUB_SHA" --arg repo "$GITHUB_REPOSITORY" '
          first(.workflow_runs[] | select(
              .head_repository.full_name == $repo and .head_branch == "main" and
              .head_sha == $sha and .event == "push" and .conclusion == "success"
          ) | .id) // empty') || return 1
    [[ $run =~ ^[0-9]+$ ]] || return 1

    gh api "$actions/runs/$run/artifacts" | jq -e '
      [.artifacts[] | select(.name | startswith("elsewhere-"))] |
      all(.expired == false and .size_in_bytes > 0) and
      (map(.name) | sort) == [
        "elsewhere-aarch64-apple-darwin", "elsewhere-aarch64-pc-windows-msvc",
        "elsewhere-aarch64-unknown-linux-gnu", "elsewhere-x86_64-pc-windows-msvc",
        "elsewhere-x86_64-unknown-linux-gnu"
      ]' >/dev/null || return 1
    echo "$run"
}

if run=$(find_build); then
    echo "Using tested packages from main run $run at $GITHUB_SHA"
    echo "run_id=$run" >> "$GITHUB_OUTPUT"
else
    echo "No complete main build available at $GITHUB_SHA. Building this tag."
fi
