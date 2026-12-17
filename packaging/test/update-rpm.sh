#!/bin/bash
# The .rpm updates itself in a throw-away fedora:42 container: see update-system.sh.   packaging/test/update-rpm.sh [WORKDIR]
exec "$(dirname "$0")/update-system.sh" rpm "$@"
