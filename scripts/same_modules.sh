#!/usr/bin/env bash
# Runs `make test-rs` and hashes the modules that its tests write, to show that
# a refactor of the compiler does not change what it emits.
#
#   scripts/same_modules.sh NEW         keeps the hashes under the name NEW
#   scripts/same_modules.sh NEW BASE    and compares them with the ones of BASE
#
# A module has the path of its source, so both runs are in one checkout. Of the
# programs that a test compiles under one name, only the last is compared. The
# sites of the traceback of a trap are not in the module, so only the tests
# check them.
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "usage: scripts/same_modules.sh NEW [BASE]" >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
dir=$root/target/modules
new=$dir/$1
mkdir -p "$dir"
if [[ $# -eq 2 && ! -f $dir/$2 ]]; then
    echo "same_modules: no hashes under the name $2 in $dir" >&2
    exit 2
fi

# The directory keeps the modules of older runs, so only the ones that this run
# writes count.
start=$dir/.start
touch "$start"
make -C "$root" test-rs

cd "$root/target/tmp"
find . -name '*.wasm' -newer "$start" -print0 | sort -z | xargs -0 sha256sum >"$new"
echo "same_modules: $(wc -l <"$new") modules in $new"

if [[ $# -eq 2 ]]; then
    if ! diff "$dir/$2" "$new"; then
        echo "same_modules: the modules changed" >&2
        exit 1
    fi
    echo "same_modules: the same modules as $2"
fi
