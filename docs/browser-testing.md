# Running tests in a browser

This guide explains how to run `dioxus-test` tests on the Web platform against a real browser DOM,
using headless Firefox or Chromium.

## Prerequisites

Install the WebAssembly target:

```sh
rustup target add wasm32-unknown-unknown
```

Install the test runner, using the version of `wasm-bindgen` in your `Cargo.lock`. For this
repository, that is currently 0.2.130:

```sh
cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

If you already have a different version installed and need to keep that, see
[Troubleshooting](#troubleshooting).

Install a browser and its matching WebDriver:

| Browser | WebDriver | Environment variable |
| --- | --- | --- |
| Firefox | `geckodriver` | `GECKODRIVER` |
| Chromium | `chromedriver` | `CHROMEDRIVER` |

The WebDriver must be compatible with the installed browser. Set the corresponding environment
variable to the driver's executable path when running the tests.

## Configure the test runner

This repository's `.cargo/config.toml` selects the runner for the wasm target:

```toml
[target.wasm32-unknown-unknown]
runner = "wasm-bindgen-test-runner"
```

A downstream workspace needs the same configuration. Run Cargo from the workspace containing that
configuration so it can discover the file.

## Write browser-compatible tests

Use `#[dioxus_test::test]` for both synchronous and asynchronous tests. The attribute adapts the
function to the runner for its compilation target; it does not run the function or select a DOM
backend. On `wasm32-unknown-unknown`, it registers the function with `wasm-bindgen-test` and marks
the binary to run in a browser. Cargo and the test runner execute the function.

```rust
#[dioxus_test::test]
fn runs_in_the_native_or_browser_test_runner() {
    // Test body.
}

#[dioxus_test::test]
async fn asynchronous_tests_are_supported_too() {
    // Test body.
}
```

Tests which require native-only behavior can be excluded from browser builds:

```rust
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
#[dioxus_test::test]
fn native_only_test() {
    // Test body.
}
```

Inside the tests, `DocumentTester::from_virtual_dom` chooses the default backend based on the target
architecture: web for `wasm32-unknown-unknown`, native for everything else.
`DocumentTester::from_backend` selects the backend explicitly.

The macro emits the browser configuration itself. There is no need to add a separate
`wasm_bindgen_test_configure!(run_in_browser)` call.

## Run the tests

Run all test targets in headless Firefox:

```sh
GECKODRIVER=/path/to/geckodriver cargo test --target wasm32-unknown-unknown
```

Or run them in headless Chromium:

```sh
CHROMEDRIVER=/path/to/chromedriver cargo test --target wasm32-unknown-unknown
```

These commands also run the library's doctests in the browser. To run only the doctests:

```sh
GECKODRIVER=/path/to/geckodriver cargo test --doc --target wasm32-unknown-unknown
```

Examples marked `ignore` or `no_run` remain excluded, as they are for native doctests.

To run only selected integration test binaries, name them explicitly:

```sh
GECKODRIVER=/path/to/geckodriver \
  cargo test --locked --target wasm32-unknown-unknown --test web --test test_macro
```

Substitute `CHROMEDRIVER=/path/to/chromedriver` to use Chromium instead. See
[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) for the complete CI setup, including
installing the matching runner and selecting each browser's preinstalled WebDriver.

## Troubleshooting

- **The runner reports a different `wasm-bindgen` schema version.** Install the version of
  `wasm-bindgen-cli` which the error message names. To keep the version you already have for
  another project, install this one into the project and point Cargo to it:

  ```sh
  cargo install wasm-bindgen-cli --version 0.2.130 --locked --root target/wasm-bindgen
  export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="$PWD/target/wasm-bindgen/bin/wasm-bindgen-test-runner"
  ```
- **The runner cannot start the browser or WebDriver.** Check the browser installation and set
  `GECKODRIVER` or `CHROMEDRIVER` to the correct executable path.
- **Tests run under Node.js instead of a browser.** Check that the target is
  `wasm32-unknown-unknown` and that Cargo discovers the runner configuration above.
