#!/bin/sh
set -eu

tools=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
plugin=${1:-PurestDrive}
source=$("$tools/fetch-airwindows.sh" "$plugin")
"${CXX:-g++}" -std=c++20 -O2 -Wno-multichar -I"$tools" -I"$source" \
    "-DPLUGIN_HEADER=\"$plugin.h\"" "-DPLUGIN_CLASS=$plugin" \
    "$tools/runner.cpp" "$source/$plugin.cpp" "$source/${plugin}Proc.cpp" -o "$source/runner"
printf '%s\n' "$source/runner"
