#!/usr/bin/env bash
# Runs the tests of `make test-rs` with the code instrumented and fails when
# they cover less than MINIMUM percent of the lines of the code.
#
# cargo-llvm-cov finds only the binaries in `debug/` and `debug/deps/`, and
# cargo 1.100 writes a test binary to `debug/build/<package>/<hash>/out/`,
# so this script asks cargo for the test binaries and runs llvm-cov itself.
# compiler/builtins is a workspace of its own, and its binaries go into the
# same report.
set -euo pipefail

MINIMUM=80

root=$(cd "$(dirname "$0")/.." && pwd)
dir=$root/target/coverage
tools=$(rustc --print sysroot)/lib/rustlib/$(rustc --print host-tuple)/bin

export CARGO_TARGET_DIR=$dir
export RUSTFLAGS="-C instrument-coverage"
export LLVM_PROFILE_FILE=$dir/profiles/%p-%m.profraw
rm -rf "$dir/profiles"

# Prints the test binaries of the workspace in the current directory, which
# `cargo test` builds and runs before.
test_binaries() {
    cargo test "$@" --no-run --message-format=json 2>/dev/null |
        python3 -c '
import json, sys
for line in sys.stdin:
    message = json.loads(line)
    if message.get("profile", {}).get("test") and message.get("executable"):
        print(message["executable"])
'
}

cd "$root"
cargo test --workspace
binaries=$(test_binaries --workspace)
(cd compiler/builtins && cargo test)
binaries+=$'\n'$(cd compiler/builtins && test_binaries)
# The tests of the cli start the binary, which writes profiles too.
binaries+=$'\n'$dir/debug/spython

"$tools/llvm-profdata" merge -sparse "$dir"/profiles/*.profraw -o "$dir/merged.profdata"
objects=()
while read -r binary; do
    objects+=(-object "$binary")
done <<<"$binaries"
options=(-instr-profile="$dir/merged.profdata" "${objects[@]}"
    -ignore-filename-regex='/rustc/|/\.cargo/(registry|git)/|/tests/|/target/')
"$tools/llvm-cov" report "${options[@]}"
lines=$("$tools/llvm-cov" export -summary-only "${options[@]}" |
    python3 -c 'import json, sys; print("%.2f" % json.load(sys.stdin)["data"][0]["totals"]["lines"]["percent"])')
if awk -v lines="$lines" -v minimum=$MINIMUM 'BEGIN { exit !(lines < minimum) }'; then
    echo "coverage: $lines% of the lines, under the minimum of $MINIMUM%" >&2
    exit 1
fi
echo "coverage: $lines% of the lines, the minimum is $MINIMUM%"
