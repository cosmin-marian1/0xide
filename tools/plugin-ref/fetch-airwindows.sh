#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
revision=6d87013e5091dbc907af7d62ab9451c0afb44b6e
plugin=${1:-PurestDrive}
case "$plugin" in
    ''|*[!a-zA-Z0-9]*) exit 2 ;;
esac
cache="$root/target/plugin-ref/$revision/$plugin"
mkdir -p "$cache"
for file in "$plugin.h" "$plugin.cpp" "${plugin}Proc.cpp"; do
    if [ ! -s "$cache/$file" ]; then
        curl -fsSL "https://raw.githubusercontent.com/airwindows/airwindows/$revision/plugins/LinuxVST/src/$plugin/$file" -o "$cache/$file.tmp"
        mv "$cache/$file.tmp" "$cache/$file"
    fi
done
printf '%s\n' "$cache"
