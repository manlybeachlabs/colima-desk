#!/bin/bash
# Checks fake-ssh alone (no cargo): tools/fake-ssh/test.sh. Exit 0 when the three cases (ok, host key unknown, auth failed) behave.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
fake="$here/fake-ssh"
fail=0
check() { if ! "$@"; then echo "FAIL: $*"; fail=1; fi; }

out="$(printf 'ping' | FAKE_SSH_ENGINE='cat' "$fake" -o BatchMode=yes user@host docker system dial-stdio)"
check test "$out" = ping
err="$(FAKE_SSH_MODE=host-key-unknown "$fake" user@host docker 2>&1 >/dev/null)"; code=$?
check test "$code" = 255
check test "$err" = "Host key verification failed."
err="$(FAKE_SSH_MODE=auth-failed "$fake" user@host docker 2>&1 >/dev/null)"; code=$?
check test "$code" = 255
case "$err" in *"Permission denied (publickey)."*) ;; *) echo "FAIL: auth text: $err"; fail=1 ;; esac
[[ $fail -eq 0 ]] && echo "fake-ssh: ok, host-key-unknown and auth-failed behave"
exit "$fail"
