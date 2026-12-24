#!/bin/bash
set -euo pipefail
umask 077
cd -- "$(dirname -- "$0")"
[[ $(uname -s) == Linux && $(uname -m) == x86_64 && $(id -u) -gt 0 ]]
[[ ${PREAGENT_PROOF_APPROVED:-} == offline-netns && ${PREAGENT_PROOF_SHA256:-} =~ ^[a-f0-9]{64}$ ]]
host=$(readlink /proc/self/ns/net)
node=$(readlink -f "$(command -v node)")
[[ -x /usr/sbin/ip && -x /usr/bin/setpriv && -x /usr/bin/unshare && -x "$node" ]]
# Setup only a new namespace, with no access to the runner's external interfaces.
sudo -n /usr/bin/unshare --net --pid --fork --mount-proc --kill-child /bin/bash -eu -c '
  [[ $(readlink /proc/self/ns/net) != "$1" ]]
  /usr/sbin/ip link set dev lo up
  if /usr/sbin/ip -4 route get 192.0.2.1 >/dev/null 2>&1; then exit 1; fi
  if /usr/sbin/ip -6 route get 2001:db8::1 >/dev/null 2>&1; then exit 1; fi
  exec /usr/bin/setpriv --reuid "$2" --regid "$3" --clear-groups --no-new-privs \
    --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/env -i \
    PATH=/usr/bin:/bin HOME="$4" PREAGENT_HOST_NETNS="$1" \
    PREAGENT_PROOF_APPROVED=offline-netns PREAGENT_PROOF_SHA256="$5" \
    "$6" "$4/trial.mjs" --approved-isolated-namespace
' proof "$host" "$(id -u)" "$(id -g)" "$PWD" "$PREAGENT_PROOF_SHA256" "$node"
