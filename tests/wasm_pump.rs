//! Runs only on `wasm32-unknown-unknown`, in a browser:
//!
//! ```sh
//! cargo test --target wasm32-unknown-unknown --test wasm_pump
//! ```
//!
//! `.cargo/config.toml` makes `wasm-bindgen-test-runner` the runner for this target. It needs the
//! `wasm-bindgen-cli` crate at the same version as the `wasm-bindgen` in `Cargo.lock`, and a
//! WebDriver for the browser (for example `GECKODRIVER=/path/to/geckodriver`).
#![cfg(target_arch = "wasm32")]

use dioxus::prelude::*;
use dioxus_test::wasm_bindgen_test_configure;
use dioxus_test::{
    Elapsed,
    matchers::{eq, inner_html},
    render,
};

wasm_bindgen_test_configure!(run_in_browser);

#[component]
fn Idle() -> Element {
    rsx! { div { id: "d", "idle" } }
}

/// With no work pending, `pump()` must give up with `Elapsed`, not panic reading the clock.
#[dioxus_test::test]
async fn pump_times_out_when_nothing_is_pending() {
    let tester = render(Idle);
    tester.query("#d").immediately().unwrap();

    assert_eq!(tester.pump().await, Err(Elapsed));
}

#[component]
fn Delayed() -> Element {
    let mut state = use_signal(|| "idle");
    rsx! {
        button {
            id: "b",
            onclick: move |_| async move {
                gloo_timers::future::sleep(std::time::Duration::from_millis(20)).await;
                state.set("done");
            },
            "{state}"
        }
    }
}

/// Awaiting an expectation which only becomes true after a browser timer fires goes through
/// `pump()` and must see the update.
#[dioxus_test::test]
async fn awaited_expectation_sees_a_change_made_by_a_browser_timer() {
    let tester = render(Delayed);
    tester.query("#b").immediately().unwrap().click().unwrap();

    tester
        .query("#b")
        .expect(inner_html(eq("done")))
        .await
        .unwrap();
}
