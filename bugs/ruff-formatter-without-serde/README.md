# ruff_python_formatter does not build without serde

- Kind: build error.
- Component: the crate `ruff_python_formatter` of ruff, in the fork
  `malbarbo/ruff`, branch `spython-0.6`, commit `dfe5014`.
- Reported: no.
- Affects this project: no. `engine` keeps the default features of the
  crate, so it builds; only the feature `serde` that `engine` does not use
  cannot be turned off.

The function `deserialize_docstring_code_line_width_dynamic` of
`crates/ruff_python_formatter/src/options.rs` names `serde` outside of
`#[cfg(feature = "serde")]`, and `serde` is an optional dependency that
only the feature `serde` turns on.

## How to reproduce

In `engine/Cargo.toml`, turn off the default features of the crate:

```toml
ruff_python_formatter = { git = "https://github.com/malbarbo/ruff.git", branch = "spython-0.6", default-features = false }
```

Then `cargo build -p engine` fails with:

```
error[E0433]: cannot find module or crate `serde` in this scope
   --> crates/ruff_python_formatter/src/options.rs:503:9
```
