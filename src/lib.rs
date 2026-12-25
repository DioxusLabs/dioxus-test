#![cfg_attr(docsrs, feature(doc_cfg))]
#![allow(clippy::test_attr_in_doctest)] // The doctests need to show examples of tests
//! A testing crate for Dioxus.
//!
//! This crate facilitates rendering, interacting with, and querying the DOM in tests of Dioxus
//! apps. Tests have fairlz precise control over both the rendering lifecycle and asynchronous
//! operations. Thus they can assert both on the final outcome of interactions, such as the
//! rendered data obtained from a call to a backend, as well as intermediate states, such as the
//! presence of a spinner while loading data.
//!
//! This uses the dioxus-native crate to manage the DOM, which in turn uses
//! [Blitz](https://crates.io/crates/blitz) for layout. It does not depend on a browser or any
//! other external process.
//!
//! Tests operate "headless", so they cannot render their state to the screen.
//!
//! ## Usage
//!
//! Tests can construct a [DocumentTester] instance to render and interact with the DOM. To
//! construct a [DocumentTester], the test can invoke the [render] function on a Dioxus component.
//! The tester provides methods for querying elements by CSS selector or by test ID.
//!
//! ```
//! use dioxus::prelude::*;
//! use dioxus_test::{matchers::{eq, inner_html}, render};
//!
//! #[component]
//! fn MyComponent() -> Element {
//!     rsx! {
//!         div {
//!              class: "test-component",
//!              "Hello, world!"
//!         }
//!     }
//! }
//!
//! # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
//! # /* Make sure this also compiles as a doctest.
//! #[dioxus_test::test]
//! # */
//! fn my_component_renders_correctly() -> dioxus_test::Result<()> {
//!     let tester = render(MyComponent);
//!     tester
//!         .query(".test-component")
//!         .expect(inner_html(eq("Hello, world!")))
//!         .immediately()
//! }
//! # #[cfg(not(target_arch = "wasm32"))] my_component_renders_correctly().unwrap();
//! ```
//!
//! Assertions can be awaited asynchronously, allowing asynchronous operations to run and the DOM to
//! evolve. The tester will keep checking whether the assertion is true and handing control back to
//! the asynchronous runtime until the assertion is true, or a maximum number of tries is reached.
//!
//! ```
//! use dioxus::prelude::*;
//! use dioxus_test::{matchers::{eq, inner_html}, render};
//!
//! #[component]
//! fn MyComponent() -> Element {
//!     let mut text = use_signal(|| "Click me!");
//!     rsx! {
//!         button {
//!              class: "test-button",
//!              onclick: move |_| {
//!                  *text.write() = "Don't click any more!";
//!              },
//!              {text}
//!         }
//!     }
//! }
//!
//! # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
//! # /* Make sure this also compiles as a doctest.
//! #[dioxus_test::test]
//! # */
//! async fn my_component_changes_button_text_on_click() -> dioxus_test::Result<()> {
//!     let tester = render(MyComponent);
//!     tester.query(".test-button").click().await?;
//!     tester
//!         .query(".test-button")
//!         .expect(inner_html(eq("Don't click any more!")))
//!         .await
//! }
//! # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_changes_button_text_on_click()).unwrap();
//! ```
//!
//! ## Asynchronous operations
//!
//! For more precise control over DOM evolution, one can use the method [DocumentTester::pump]. This
//! returns control to the async runtime and thus drives any asynchronous operations such as
//! requests to the backend.
//!
//! ```
//! use dioxus::prelude::*;
//! use dioxus_test::{matchers::{eq, inner_html}, render};
//!
//! #[component]
//! fn MyComponent() -> Element {
//!     let mut text = use_signal(|| "Click me!");
//!     rsx! {
//!         button {
//!              class: "test-button",
//!              onclick: move |_| {
//!                  *text.write() = "Don't click any more!";
//!              },
//!              {text}
//!         }
//!     }
//! }
//!
//! # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
//! # /* Make sure this also compiles as a doctest.
//! #[dioxus_test::test]
//! # */
//! async fn my_component_changes_button_text_on_click() -> dioxus_test::Result<()> {
//!     let tester = render(MyComponent);
//!     tester.query(".test-button").click().await?;
//!     tester.pump().await;
//!     tester
//!         .query(".test-button")
//!         .expect(inner_html(eq("Don't click any more!")))
//!         .immediately()
//! }
//! # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_changes_button_text_on_click()).unwrap();
//! ```
//!
//! For example, a test can assert on the state of the DOM while backend requests are in flight.
//!
//! ## Limitations
//!
//! Interactions with the DOM operate directly on elements, not on the screen. So if, say, the test
//! dispatches a click on an element which is covered by a frost, the element will respond as though
//! it were reachable even though it would not be in reality.
//!
//! The layout system is limited by what the Blitz layout system can support. Since Blitz is not
//! complete as of the time of writing, computed layouts may not match the web or desktop renderers.

#[cfg(any(all(target_arch = "wasm32", target_os = "unknown"), test))]
mod assets;
mod backend;
mod condition;
#[cfg(any(test, all(target_arch = "wasm32", target_os = "unknown")))]
mod css_content;
mod document;
mod element;
pub mod matchers;
mod native;
mod query;
mod result;
mod timer;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod web;

pub use accesskit::Role;
pub use backend::{
    AriaTree, Backend, NodeHandle, PointerAction, PointerKind, WheelAction, WheelDelta,
};
pub use condition::{AllElementsCondition, ElementCondition, MAX_TRIES};
pub use dioxus_html::{Modifiers, input_data::MouseButton};
pub use dioxus_test_macros::test;

// Lets `#[dioxus_test::test]` refer to this crate by name when it is used inside it.
extern crate self as dioxus_test;

/// What `#[dioxus_test::test]` expands to. Not part of the API.
#[doc(hidden)]
pub mod __private {
    pub use test_that;

    #[cfg(not(target_arch = "wasm32"))]
    pub use tokio;

    #[cfg(target_arch = "wasm32")]
    pub use gloo_timers;
    #[cfg(target_arch = "wasm32")]
    pub use wasm_bindgen_test;
}
pub use document::{DocumentTester, render};
pub use element::ResolvedElement;
pub use native::NativeBackend;
pub use query::{QueryByAriaProperties, by_name, by_placeholder, by_role, by_testid, by_tooltip};
pub use result::{Result, TesterError};
pub use timer::Elapsed;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use web::WebBackend;
