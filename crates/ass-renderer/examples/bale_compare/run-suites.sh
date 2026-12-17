#!/usr/bin/env bash
# Run the bale_compare harness over the feature cases, extra script dirs and
# the libass-tests regression groups.
#
# Usage: run-suites.sh BIN OUT [--libass-tests DIR] [EXTRA_PATH...]
#
# Each libass-tests group runs in its own process with FONTCONFIG_FILE naming
# a config that adds the group directory, so ass-rs (whose font database is
# process-wide) can find the group's fonts. libass uses only that directory.
set -euo pipefail

bin=$1
out=$2
shift 2
here=$(cd "$(dirname "$0")" && pwd)
tests=""
extra=()
while [ $# -gt 0 ]; do
    case $1 in
        --libass-tests) tests=$2; shift 2 ;;
        *) extra+=("$1"); shift ;;
    esac
done

mkdir -p "$out/features"
"$bin" --out "$out/features" "$here/cases"

if [ ${#extra[@]} -gt 0 ]; then
    mkdir -p "$out/extra"
    "$bin" --out "$out/extra" "${extra[@]}"
fi

if [ -n "$tests" ]; then
    for group in "$tests"/regression/*/; do
        name=$(basename "$group")
        conf="$out/fontconfig-$name.conf"
        printf '<?xml version="1.0"?>\n<fontconfig><dir>%s</dir></fontconfig>\n' \
            "$(cd "$group" && pwd -P)" > "$conf"
        mkdir -p "$out/libass-tests/$name"
        FONTCONFIG_FILE=$conf "$bin" --out "$out/libass-tests/$name" "$group" ||
            echo "group $name failed" >&2
    done
fi
