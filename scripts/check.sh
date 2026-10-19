#!/bin/sh
# Compatibility entry point; use dev.py for scoped checks.
set -eu

if [ "$#" -ne 0 ]; then
    echo "Usage: sh scripts/check.sh (or python3 scripts/dev.py check PROFILE)" >&2
    exit 2
fi

exec python3 "$(dirname "$0")/dev.py" check full
