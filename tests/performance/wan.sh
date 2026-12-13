#!/usr/bin/env bash
# An optional prebuilt test executable goes before the network profile.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
if [[ ${1:-} == --* ]]; then
    binary=$(cargo test --manifest-path "$here/../../Cargo.toml" --locked --release \
        --config profile.release.lto=false --no-run --message-format=json-render-diagnostics |
        python3 -c 'import json,sys; print([v["executable"] for v in map(json.loads,sys.stdin)
            if v.get("executable") and v["target"]["name"] == "elsewhere"][0])')
else
    binary=${1:?Use --netem MBPS RTT_MS, --loss [SEED] [PERCENT], --disconnect, --shared, --limited or --host SSH_ALIAS}
    shift
fi
root=$(mktemp -d "${TMPDIR:-/tmp}/elsewhere-wan.XXXXXXXX")
keys=
host=
remote=
options=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o ClearAllForwardings=yes -o ForwardAgent=no -o ConnectTimeout=10)
cleanup() {
    rm -rf "$root"
    if [[ -n $keys ]]; then rm -rf "$keys"; fi
    if [[ -n $host && $remote =~ ^/tmp/elsewhere-wan\.[a-zA-Z0-9]{12}$ ]]; then
        ssh "${options[@]}" -T -- "$host" "rm -rf '$remote'" || {
            echo "Could not remove benchmark folder $remote on $host" >&2
            return 1
        }
    fi
}
trap cleanup EXIT
runner=()
workload=performance::wan::workload
unset ELSEWHERE_WAN_LIMITED ELSEWHERE_DROP_FIXTURE ELSEWHERE_WAN_LOSS ELSEWHERE_WAN_SEED ELSEWHERE_WAN_SHARED
if [[ $1 == --disconnect ]]; then
    export ELSEWHERE_DROP_FIXTURE=1
    workload=performance::disconnect::interrupted_copies
    set -- --netem 10000 80
elif [[ $1 == --limited ]]; then
    export ELSEWHERE_WAN_LIMITED=1
    set -- --netem 10000 80
elif [[ $1 == --shared ]]; then
    export ELSEWHERE_WAN_SHARED=1
    set -- --netem 10000 80
elif [[ $1 == --loss ]]; then
    export ELSEWHERE_WAN_LOSS=1 ELSEWHERE_WAN_PERCENT="${3:-0.05}"
    [[ $ELSEWHERE_WAN_PERCENT =~ ^(0|[1-9])([.][0-9]{1,5})?$ ]]
    if [[ -n ${2:-} ]]; then
        [[ $2 =~ ^[0-9]{1,9}$ ]]
        export ELSEWHERE_WAN_SEED="$2"
    fi
    set -- --netem 10000 80
fi
case "$1" in
    --netem)
        [[ $2 =~ ^[1-9][0-9]*$ && $3 =~ ^[0-9]+$ ]]
        keys=$(mktemp -d "$HOME/.elsewhere-wan-keys.XXXXXXXX")
        source "$here/../openssh-fixture.sh" "$keys"
        if [[ -n ${ELSEWHERE_WAN_LIMITED:-} ]]; then
            echo 'MaxSessions 1' >> "$root/sshd_config"
        fi
        if [[ -n ${ELSEWHERE_WAN_SHARED:-} ]]; then
            printf '  ControlMaster auto\n  ControlPath "%s/mux"\n' "$root" >> "$HOME/.ssh/config"
        fi
        runner=(python3 "$here/netem.py" run "$root/link" "$2" "$3")
        sed -i "s|  ProxyCommand |  ProxyUseFdpass yes\n  ProxyCommand python3 \"$here/netem.py\" proxy \"$root/link\" |" "$HOME/.ssh/config"
        export PATH="$root/bin:$PATH" ELSEWHERE_WAN_HOST=fixture
        remote="$root/remote"
        ;;
    --host)
        host=$2
        [[ $host =~ ^[a-zA-Z0-9_][a-zA-Z0-9_.-]*$ ]]
        remote=$(ssh "${options[@]}" -T -- "$host" 'mktemp -d /tmp/elsewhere-wan.XXXXXXXXXXXX')
        [[ $remote =~ ^/tmp/elsewhere-wan\.[a-zA-Z0-9]{12}$ ]]
        export ELSEWHERE_WAN_HOST="$host"
        ;;
    *) echo "Use --netem MBPS RTT_MS or --host SSH_ALIAS" >&2; exit 2 ;;
esac
export ELSEWHERE_WAN_DIR="$remote" ELSEWHERE_WAN_LOCAL="$root"
"${runner[@]}" timeout 180 "$binary" --exact "$workload" --ignored --nocapture
