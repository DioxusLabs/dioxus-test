# An experimental library for testing Dioxus apps

This allows writing tests in Rust which interact with and assert on the Dioxus
component model.

More details to come.

## Browser tests

Tests made with this crate can run both in Dioxus native and inside a browser. For instructions on
the latter, see [Running tests in a browser](docs/browser-testing.md).

## Development

This repo ships a pre-commit hook that runs `cargo fmt --check`, `cargo
clippy`, and `cargo doc`. To enable it, run once after cloning:

```
git config core.hooksPath .githooks
```
