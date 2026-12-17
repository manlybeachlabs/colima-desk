#!/bin/bash
# The .deb updates itself in a throw-away ubuntu:24.04 container: see update-system.sh.   packaging/test/update-deb.sh [WORKDIR]
exec "$(dirname "$0")/update-system.sh" deb "$@"
