#!/bin/sh
set -eu

# Resolve a user-supplied IPA before switching to the bundle's resource directory.
case ${1-} in
    ""|-*|/*) ;;
    *) input="$PWD/$1"; shift; set -- "$input" "$@" ;;
esac

bundle=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export TOUCHHLE_USER_DATA_DIR="${TOUCHHLE_USER_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/DeadSpaceMobile/R0.9}"
mkdir -p -- "$TOUCHHLE_USER_DATA_DIR"
cd -- "$bundle"
if [ "$#" -eq 0 ] && [ -x ./r09-launcher ]; then
    exec ./r09-launcher
fi
exec ./touchHLE "$@"
