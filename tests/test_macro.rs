//! Exercises `#[dioxus_test::test]` on the target it is compiled for. Run it natively with
//! `cargo test` and in a browser with `cargo test --target wasm32-unknown-unknown`.

use dioxus::prelude::*;
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use dioxus_test::WebBackend;
use dioxus_test::{
    DocumentTester, NativeBackend,
    matchers::{eq, inner_html},
};

#[dioxus_test::test]
fn runs_a_plain_function() {
    assert_eq!(std::hint::black_box(1) + 1, 2);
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

#[dioxus_test::test]
async fn selects_the_native_backend_explicitly() -> dioxus_test::Result<()> {
    let document = DioxusDocument::new(
        VirtualDom::new(TestComponent),
        DocumentConfig {
            style_threading: blitz_dom::StyleThreading::Sequential,
            ..Default::default()
        },
    );
    let tester = DocumentTester::from_backend(NativeBackend::new(document));

    tester
        .query("div")
        .expect(inner_html(eq("explicit backend")))
        .await
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
#[dioxus_test::test]
async fn selects_the_web_backend_explicitly() -> dioxus_test::Result<()> {
    let tester = DocumentTester::from_backend(WebBackend::new(VirtualDom::new(TestComponent)));

    tester
        .query("div")
        .expect(inner_html(eq("explicit backend")))
        .await
}

#[component]
fn TestComponent() -> Element {
    rsx! {
        div { "explicit backend" }
    }
}
