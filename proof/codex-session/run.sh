#!/bin/bash
# Run only in a fresh disposable Ubuntu x86_64 guest, as an unprivileged user.
# Stage the verified files listed in README.md outside any checkout. No downloads.
set -euo pipefail
umask 077
cd -- "$(dirname -- "$0")"
[[ $(uname -s) == Linux && $(uname -m) == x86_64 && $(id -u) -gt 0 ]]
[[ ${PREAGENT_PROOF_APPROVED:-} == offline-netns && -x ./preagent ]]
[[ ! -e home && ! -e workspace && ! -e tmp && ! -e codex && ! -e policy.txt ]]
for file in preagent codex.tar.gz trial.mjs; do
  [[ -f $file && ! -L $file && -O $file ]]
done
printf '%s\n' \
  'ba7d6f6dc2902aaac980b365b7bd9eaee6f7baa2a0dc3568d214c40343ba3bbb  preagent' \
  '5e71d014a798f154f0bf569f7b3b580b6506ddc3981fadbe8c7947c9bb8ea008  codex.tar.gz' |
  sha256sum -c -
host=$(readlink /proc/self/ns/net)
node=$(readlink -f "$(command -v node)")
[[ -x /usr/sbin/ip && -x /usr/bin/setpriv && -x /usr/bin/unshare && -x "$node" ]]
# Mount a PID-local procfs. PID 1 is the harness, so exiting reaps the whole trial.
sudo -n /usr/bin/unshare --net --pid --fork --mount-proc --kill-child /bin/bash -eu -c '
  [[ $(readlink /proc/self/ns/net) != "$1" ]]
  /usr/sbin/ip link set dev lo up
  if /usr/sbin/ip -4 route get 192.0.2.1 >/dev/null 2>&1; then exit 1; fi
  if /usr/sbin/ip -6 route get 2001:db8::1 >/dev/null 2>&1; then exit 1; fi
  exec /usr/bin/setpriv --reuid "$2" --regid "$3" --clear-groups --no-new-privs \
    --bounding-set=-all --inh-caps=-all --ambient-caps=-all /usr/bin/env -i \
    PATH=/usr/bin:/bin HOME="$4" PREAGENT_HOST_NETNS="$1" PREAGENT_PROOF_APPROVED=offline-netns \
    "$5" "$4/trial.mjs" --approved-isolated-namespace
' proof "$host" "$(id -u)" "$(id -g)" "$PWD" "$node" </dev/null
