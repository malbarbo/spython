WASM_TARGET = wasm32-wasip1

.PHONY: release wasm wasm-test test test-rs test-measures test-interpreter test-wasm test-wasm-cli test-images test-pygments coverage check check-interpreter docs clean

# The binary that is published, with the interpreter and the REPL.
release:
	cargo build --release -p spython --features interpreter
	objcopy --remove-section=.eh_frame --remove-section=.eh_frame_hdr target/release/spython

wasm:
	cargo build -p wasm --target $(WASM_TARGET) --profile release-small
	wasm-opt -Oz --enable-bulk-memory --enable-mutable-globals --enable-sign-ext --enable-nontrapping-float-to-int target/$(WASM_TARGET)/release-small/spython.wasm -o target/$(WASM_TARGET)/release-small/spython.wasm

# Like wasm, plus the `wasm-backend` feature, which adds the `run_source`,
# `check_source` and `test_source` the dual-run needs. Used by test-wasm-cli,
# never by a release build.
wasm-test:
	cargo build -p wasm --target $(WASM_TARGET) --profile release-small --features wasm-backend
	wasm-opt -Oz --enable-bulk-memory --enable-mutable-globals --enable-sign-ext --enable-nontrapping-float-to-int target/$(WASM_TARGET)/release-small/spython.wasm -o target/$(WASM_TARGET)/release-small/spython.wasm

# The crate wasm stays out of every command over the workspace: it asks the
# engine for the feature `interpreter`, and cargo would give it to the other
# crates that it builds in the same command.
test: test-rs test-measures

test-rs:
	cargo test --workspace --exclude wasm
	cd compiler/builtins && cargo test

# The ignored tests of the compiler but pygments, which measure a module.
test-measures:
	cargo test -p compiler -- --ignored --exact --skip pygments::pygmentize_writes_what_cpython_writes

# What the other targets leave out while the interpreter is off: RustPython,
# the REPL, the images and the page. No other target and no job of CI runs it.
test-interpreter: check-interpreter test-wasm test-wasm-cli test-images
	cargo test -p engine -p spython --features interpreter

test-wasm: wasm
	deno test --config wasm/tests/deno.json --allow-read wasm/tests/

# The tests of test-rs with the code instrumented; fails under the minimum
# of the script, which also says why it does not use cargo-llvm-cov.
coverage:
	scripts/coverage.sh

# Runs the CLI integration tests against both the native binary and the Deno
# WASM wrapper, asserting both backends produce identical output. Requires
# the wasm32-wasip1 target and Deno. CI should enable this only on one
# platform (e.g., Linux) to avoid redundant WASM runs across the matrix.
# The feature `wasm-backend` turns `interpreter` on.
test-wasm-cli: wasm-test
	cargo test -p spython --features wasm-backend --test cli

# The image snapshots are long and many, so they carry `#[ignore]`.
test-images:
	cargo test -p spython --features interpreter --test integration -- --ignored

# Compares the compiled pygmentize of the port in ../pygments with CPython
# 3.14. Only compiling the port takes about 45 s in debug, so it runs in
# release and outside test-images.
test-pygments:
	cargo test --release -p compiler --test run pygments -- --ignored --nocapture

# The Python and the TypeScript that the checks cover. The programs under
# cli/tests and compiler/tests/probes stay out: they are the input of tests.
# The [src] of ty.toml names the same directories, so that ty run by hand
# reads them too.
PYTHON_DIRS = lib/ compiler/prelude/__spython_prelude__/ compiler/tests/re/ engine/src/ scripts/ examples/
# The files git tracks, named one by one: deno lint given wasm/ skips
# wasm/spython.ts, and deno check given a directory reads untracked files.
TS_FILES = $(shell git ls-files 'wasm/*.ts' 'compiler/runner/*.ts')

check:
	cargo clippy --workspace --exclude wasm --all-targets -- -D warnings
	cargo fmt -- --check
	cd compiler/builtins && cargo clippy --all-targets -- -D warnings
	cd compiler/builtins && cargo clippy --target wasm32-unknown-unknown -- -D warnings
	cd compiler/builtins && cargo fmt -- --check
	ruff format --check $(PYTHON_DIRS)
	ruff check $(PYTHON_DIRS)
	ty check
	deno fmt --check wasm/tests/ wasm/spython.ts compiler/runner/
	deno lint --config wasm/tests/deno.json $(TS_FILES)
	deno check --config wasm/tests/deno.json $(TS_FILES)

check-interpreter:
	cargo clippy -p engine -p spython --all-targets --features interpreter -- -D warnings
	cargo clippy -p spython --all-targets --features wasm-backend -- -D warnings
	cargo clippy --target $(WASM_TARGET) -p wasm -- -D warnings
	cargo clippy --target $(WASM_TARGET) -p wasm --features wasm-backend -- -D warnings

docs:
	bash docs/build-docs.sh

clean:
	rm -rf dist/docs
