#!/usr/bin/env bash
# Run only the measurement in the child process so HOME cannot leak into other tests.
set -euo pipefail
root=$(mktemp -d "${TMPDIR:-/tmp}/elsewhere-encrypted.XXXXXXXX")
# sshd checks every ancestor of AuthorizedKeysFile. Keep test keys under
# the user home even when the measured disk is a shared temporary folder.
keys=
trap 'rm -rf "$root"; if [[ -n "$keys" ]]; then rm -rf "$keys"; fi' EXIT
keys=$(mktemp -d "$HOME/.elsewhere-test-keys.XXXXXXXX")
source "$(dirname "$0")/../openssh-fixture.sh" "$keys"
export PATH="$root/bin:$PATH" ELSEWHERE_TEST_ROOT="$root"
timeout 120 "$1" --exact performance::encrypted::workload --ignored --nocapture
