#!/bin/bash
# Guard for m3-rev-5-04: down.sh ends a fake kubectl left in its private home (by PID), and only that home's.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
id="downtest-$$"
other="downtest-other-$$"
for d in "$id" "$other"; do mkdir -p "/tmp/dk-$d/bin"; printf '#!/bin/bash\nsleep 300\n' > "/tmp/dk-$d/bin/kubectl"; chmod +x "/tmp/dk-$d/bin/kubectl"; done
"/tmp/dk-$id/bin/kubectl" 300 & mine=$!
"/tmp/dk-$other/bin/kubectl" 300 & theirs=$!
# A fake-dockerd of a flow that stopped and started the machine: its pid file is gone or stale, the process is still the home's.
printf '#!/bin/bash\nsleep 300\n' > "/tmp/dk-$id/bin/fake-dockerd"; chmod +x "/tmp/dk-$id/bin/fake-dockerd"
mkdir -p "/tmp/dk-$id/colima/default"; echo 1 > "/tmp/dk-$id/colima/default/dockerd.pid"
"/tmp/dk-$id/bin/fake-dockerd" --socket "/tmp/dk-$id/colima/default/docker.sock" & dockerd=$!
sleep 0.3
"$here/down.sh" "$id" >/dev/null
sleep 0.3
if kill -0 "$mine" 2>/dev/null; then echo "FAIL: kubectl of the home still runs" >&2; kill "$mine" "$theirs" 2>/dev/null; "$here/down.sh" "$other" >/dev/null; exit 1; fi
if kill -0 "$dockerd" 2>/dev/null; then echo "FAIL: fake-dockerd of the home still runs" >&2; kill "$dockerd" "$theirs" 2>/dev/null; "$here/down.sh" "$other" >/dev/null; exit 1; fi
if ! kill -0 "$theirs" 2>/dev/null; then echo "FAIL: down.sh ended a process of another home" >&2; "$here/down.sh" "$other" >/dev/null; exit 1; fi
"$here/down.sh" "$other" >/dev/null
echo "PASS: down.sh ends the kubectl and fake-dockerd of its home by PID"
