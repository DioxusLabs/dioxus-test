//! Exercises `#[dioxus_test::test]` on the target it is compiled for. Run it natively with
//! `cargo test` and in a browser with `cargo test --target wasm32-unknown-unknown`.

#[cfg(target_arch = "wasm32")]
dioxus_test::wasm_bindgen_test_configure!(run_in_browser);

#[dioxus_test::test]
fn runs_a_plain_function() {
    assert_eq!(1 + 1, 2);
}

/// A native async test needs a runtime with timers enabled. A browser has its own.
#[dioxus_test::test]
async fn runs_an_async_function_with_timers() {
    #[cfg(not(target_arch = "wasm32"))]
    dioxus_test::__private::tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::sleep(std::time::Duration::from_millis(1)).await;
}

#[dioxus_test::test]
async fn accepts_a_result_return_type() -> dioxus_test::Result<()> {
    Ok(())
}

#[dioxus_test::test]
#[ignore = "checks that other attributes are passed through"]
fn passes_other_attributes_through() {
    panic!("must not run");
}
