use crate::{
    backend::{Backend, NodeHandle},
    condition::{AllElementsCondition, ElementCondition, ElementFraction},
    element::ResolvedElement,
    native::NativeBackend,
    query::{IntoQuery, Query},
    timer::{Elapsed, timeout},
};
use dioxus::core::{Element, VirtualDom};
use dioxus_html::{Key, Modifiers, geometry::euclid::Point2D, input_data::MouseButton};
use dioxus_native_dom::{DioxusDocument, DocumentConfig};
use std::{cell::Cell, rc::Rc, time::Duration};

/// The maximum time [DocumentTester] will wait for new events when running [DocumentTester::pump]
/// before concluding that no new events are forthcoming.
// TODO: Make this configurable.
const PUMP_TIMEOUT: Duration = Duration::from_millis(1000);

/// Returns a new [DocumentTester] resulting from rendering the given [Element].
pub fn render(element: fn() -> Element) -> DocumentTester {
    DocumentTester::from_element(element)
}

/// A wrapper which allows querying and interacting with a DOM in Dioxus tests.
pub struct DocumentTester {
    backend: Rc<dyn Backend>,
    window_size: Option<(u32, u32)>,
    built: Cell<bool>,
}

impl DocumentTester {
    /// Constructs a new instance by rendering the given `element`.
    ///
    /// This runs on the web backend when compiled for `wasm32-unknown-unknown` and on the native
    /// backend otherwise. Use [Self::from_backend] to select a backend explicitly.
    pub fn from_element(element: fn() -> Element) -> Self {
        Self::from_virtual_dom(VirtualDom::new(element))
    }

    /// Constructs a new instance from the given [VirtualDom].
    ///
    /// This runs on the web backend when compiled for `wasm32-unknown-unknown` and on the native
    /// backend otherwise. Use [Self::from_backend] to select a backend explicitly.
    pub fn from_virtual_dom(virtual_dom: VirtualDom) -> Self {
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        return Self::from_backend(crate::web::WebBackend::new(virtual_dom));
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        return Self::from_native_virtual_dom(virtual_dom);
    }

    /// Constructs a new instance from the given [VirtualDom] on the native backend, which runs the
    /// app on Blitz without a browser. This is also possible when compiled for wasm.
    pub fn from_native_virtual_dom(virtual_dom: VirtualDom) -> Self {
        let document = DioxusDocument::new(
            virtual_dom,
            DocumentConfig {
                style_threading: blitz_dom::StyleThreading::Sequential,
                ..Default::default()
            },
        );
        Self::from_backend(NativeBackend::new(document))
    }

    /// Constructs a new instance on the given [Backend].
    ///
    /// This selects the backend independently of the target architecture. The backend must be
    /// available on the target. [Self::from_virtual_dom] instead chooses the default backend for
    /// the target. The tester shares the backend internally with resolved elements and queries.
    pub fn from_backend(backend: impl Backend + 'static) -> Self {
        Self {
            backend: Rc::new(backend),
            window_size: None,
            built: Cell::new(false),
        }
    }

    /// Adds the given context to the root of this tester's virtual DOM.
    ///
    /// The context is available to all elements within the DOM.
    ///
    /// See [Dioxus documentation](https://dioxuslabs.com/learn/0.7/essentials/basics/context) for
    /// more information on context.
    pub fn with_root_context<T: Clone + 'static>(self, context: T) -> Self {
        self.backend
            .provide_root_context(&|virtual_dom| virtual_dom.provide_root_context(context.clone()));
        self
    }

    /// Makes a script or stylesheet which the app loads with `document::Script` or `document::Link`
    /// available to the test, with the given `contents`.
    ///
    /// An `asset!` is normally processed and served by the Dioxus CLI. A test has neither, and in
    /// a browser the request for it fails, so the component's JavaScript never runs. This inserts
    /// the contents into the page where the app asked for the file.
    ///
    /// `name` is the file name of the asset, such as `"focus-trap.js"`, with or without its
    /// directory. The contents usually come from `include_str!` of the file the `asset!` points
    /// at. The component is not changed, and requests for files which were not registered go out
    /// as usual:
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # #[component]
    /// # fn Dialog() -> Element { rsx! { } }
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn registers_an_asset() {
    ///     let tester = dioxus_test::render(Dialog)
    ///         .with_asset("focus-trap.js", "window.createFocusTrap = () => {};");
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] registers_an_asset();
    /// ```
    ///
    /// Without the CLI, the URL of an `asset!` does not say which file it is, so the file name
    /// cannot be matched. A request which does not name its file gets every registered file of
    /// its kind: all `.js` files for a script, all `.css` files for a stylesheet. Dioxus loads a
    /// `Script` only once per URL, so these requests count as one. The registered files are
    /// still all inserted.
    ///
    /// A script runs as soon as the component loads it, and a stylesheet becomes a `<style>`
    /// element, not a `<link>`. Images and anything else which the app requests by URL are not
    /// covered.
    ///
    /// This only has an effect on the web backend. The native backend does not run scripts or
    /// load files, so it ignores the registration, which lets the same test run on both.
    pub fn with_asset(self, name: &str, contents: impl AsRef<str>) -> Self {
        self.backend.register_asset(name, contents.as_ref());
        self
    }

    /// Sets the size of the window in pixels to which this DOM will virtually render.
    pub fn with_window_size(mut self, width: u32, height: u32) -> Self {
        self.window_size = Some((width, height));
        self
    }

    /// Performs a layout and build for the DOM managed by this tester.
    ///
    /// This method must be invoked before querying any elements.
    pub(crate) fn build(&self) {
        if self.built.get() {
            return;
        }
        self.backend.build(self.window_size.unwrap_or((500, 800)));
        self.built.set(true);
    }

    /// Resolve a single round of asynchronous operations via the async runtime and the Dioxus
    /// runtime.
    ///
    /// This performs a single round of one of the following:
    ///
    /// - Allow the runtime to process any events which have been dispatch, invoking the event
    ///   handlers.
    /// - Resolve a single round of async operations external to the Dioxus runtime, such as
    ///   network requests.
    ///
    /// For example, if you have a button whose event handler initiates a network request, then a
    /// single call to this method will invoke the event handler and run it until it performs the
    /// network request. A second invocation of this method will resolve the network request and
    /// continue the event handler from that point.
    ///
    /// ```no_run
    /// # use dioxus::prelude::*;
    /// # #[component]
    /// # fn AComponent() -> Element { rsx! { } }
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # #[cfg_attr(target_arch = "wasm32", ignore)]
    /// # async fn pump_click_and_network_request() -> Result<(), Box<dyn std::error::Error>> {
    /// # let tester = dioxus_test::render(AComponent);
    /// tester.query("make-request-button").click().await;
    ///
    /// tester.pump().await?; // React to the click
    /// // Assert on the state of the UI while the network request is in flight.
    ///
    /// tester.pump().await?; // Receive the server response
    /// // Assert on the state of the UI after the response is received and the UI has been
    /// // rerendered.
    /// # Ok(())
    /// # }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(pump_click_and_network_request()).unwrap();
    /// ```
    ///
    /// If this method is invoked with no pending asynchronous operations, then it times out after
    /// one second and returns `Err(Elapsed)`.
    pub async fn pump(&self) -> Result<(), Elapsed> {
        timeout(PUMP_TIMEOUT, self.backend.pump()).await
    }

    /// Lets pending work outside the virtual DOM run after a simulated action. See
    /// [Backend::settle].
    pub(crate) async fn settle(&self) {
        self.backend.settle().await;
    }

    /// Advance the internal clock by the given [Duration].
    ///
    /// This advances any CSS animations which may be in progress and recalculates the layout.
    ///
    /// Returns [TesterError::Unsupported](crate::TesterError::Unsupported) on a backend without a
    /// simulated clock, such as the web backend.
    pub async fn advance_time(&mut self, duration: Duration) -> crate::Result<()> {
        self.backend.advance_time(duration)
    }

    /// Returns an element referencing the root DOM node managed by this tester.
    ///
    /// This allows interacting with and asserting on the root element. However, there is no support
    /// for awaiting expectations. If the test must await an expectation on the root element use
    /// [Self::query] with the CSS selector `:root`.
    pub fn root(&self) -> ResolvedElement {
        self.build();
        ResolvedElement::new(
            self.backend.clone(),
            self.backend.root_element(),
            None,
            None,
            Modifiers::empty(),
        )
    }

    /// Returns a representation of first element in the DOM satisfying the given query.
    ///
    /// The query can be anything which dereferences to a `str`, including `&str` and `String`. This
    /// method then interprets it as a CSS selector. Alternatively, one can select by testid with
    /// [by_testid][crate::by_testid].
    ///
    /// The test can:
    ///
    /// - await the matching element by driving the event loop until it appears,
    /// - immediately resolve the element in order to assert on or interact with it, or
    /// - make an assertion and drive the event loop until that assertion to be true.
    ///
    /// See [ElementCondition] for more.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{*, matchers::*};
    /// #[component]
    /// fn AComponent() -> Element {
    ///    let mut click_count = use_signal(|| 0);
    ///    rsx! {
    ///        button {
    ///            onclick: move |_| click_count += 1,
    ///            "Click me!"
    ///        }
    ///        div {
    ///            id: "click-count",
    ///            "Click count: {click_count}"
    ///        }
    ///    }
    /// }
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # async fn query_click_count_before_and_after_click() -> std::result::Result<(), Box<dyn std::error::Error>> {
    /// let tester = dioxus_test::render(AComponent);
    /// tester.query("#click-count").expect(inner_html(contains_substring("Click count: 0"))).await?;
    /// tester.query("button").click().await?;
    /// tester.query("#click-count").expect(inner_html(contains_substring("Click count: 1"))).await?;
    /// # Ok(())
    /// # }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(query_click_count_before_and_after_click()).unwrap();
    /// ```
    ///
    /// Panics if the query contains a syntactically invalid CSS selector.
    pub fn query<'vdom, Q: Query + Clone + 'vdom>(
        &'vdom self,
        query: impl IntoQuery<Query = Q>,
    ) -> ElementCondition<'vdom, Q> {
        self.build();
        ElementCondition::new(self, query.into_query())
    }

    /// Returns a representation of elements in the DOM satisfying the given query.
    ///
    /// The query can be anything which dereferences to a `str`, including `&str` and `String`. This
    /// method then interprets it as a CSS selector. Alternatively, one can select by testid with
    /// [by_testid][crate::by_testid].
    ///
    /// The test can immediately resolve the set of elements in order to assert on or interact with
    /// them, or it can make an assertion and drive the event loop until that assertion to be true.
    /// See [AllElementsCondition] for more.
    ///
    /// Panics if the query contains a syntactically invalid CSS selector.
    pub fn query_all<'vdom, Q: Query + Clone + 'vdom>(
        &'vdom self,
        query: impl IntoQuery<Query = Q>,
    ) -> AllElementsCondition<'vdom, Q> {
        self.build();
        AllElementsCondition::new(self, query.into_query())
    }

    /// Triggers an event that the given `key` with the given `modifiers` has been pressed.
    ///
    /// This will normally be processed by whichever element has keyboard focus, propagating through
    /// the DOM as needed until a suitable event handler is found.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, by_testid, matchers::{ends_with, inner_html}};
    /// # use dioxus_html::{Key, Modifiers};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut input = use_signal(String::new);
    ///     rsx! {
    ///         input {
    ///             "data-testid": "input",
    ///             onkeydown: move |e| {
    ///                 input.set(e.key().to_string());
    ///             }
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             "Key pressed: {input}"
    ///         }
    ///     }
    /// }
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # async fn key_down_updates_output() {
    /// let tester = render(MyComponent);
    ///
    /// tester.query(by_testid("input")).focus().await.unwrap();
    /// tester.key_down(Key::Character("A".into()), Modifiers::empty()).unwrap();
    /// tester
    ///     .query(by_testid("output"))
    ///     .expect(inner_html(ends_with("A")))
    ///     .await
    ///     .unwrap();
    /// # }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(key_down_updates_output());
    /// ```
    pub fn key_down(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        self.build();
        self.backend.key_down(key, modifiers)
    }

    /// Triggers an event that the given `key` with the given `modifiers` has been released.
    ///
    /// This will normally be processed by whichever element has keyboard focus, propagating through
    /// the DOM as needed until a suitable event handler is found.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, by_testid, matchers::{ends_with, inner_html}};
    /// # use dioxus_html::{Key, Modifiers};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut input = use_signal(String::new);
    ///     rsx! {
    ///         input {
    ///             "data-testid": "input",
    ///             onkeyup: move |e| {
    ///                 input.set(e.key().to_string());
    ///             }
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             "Key released: {input}"
    ///         }
    ///     }
    /// }
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # async fn key_up_updates_output() {
    /// let tester = render(MyComponent);
    ///
    /// tester.query(by_testid("input")).focus().await.unwrap();
    /// tester.key_up(Key::Character("A".into()), Modifiers::empty()).unwrap();
    /// tester
    ///     .query(by_testid("output"))
    ///     .expect(inner_html(ends_with("A")))
    ///     .await
    ///     .unwrap();
    /// # }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(key_up_updates_output());
    /// ```
    pub fn key_up(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        self.build();
        self.backend.key_up(key, modifiers)
    }

    pub(crate) fn build_resolved_element(
        &self,
        node: NodeHandle,
        action_coords: Option<Point2D<f32, ElementFraction>>,
        trigger_button: Option<MouseButton>,
        modifiers: Modifiers,
    ) -> ResolvedElement {
        ResolvedElement::new(
            self.backend.clone(),
            node,
            action_coords,
            trigger_button,
            modifiers,
        )
    }

    pub(crate) fn backend(&self) -> &dyn Backend {
        &*self.backend
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Result, Role, by_role, by_testid,
        matchers::{has_focus, inner_html},
        render,
    };
    use dioxus::prelude::*;
    use indoc::indoc;
    use test_that::prelude::*;

    #[dioxus_test::test]
    fn document_builds_when_accessing_root_element() -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    "Correct content"
                }
            }
        }
        let tester = render(MyComponent);

        verify_that!(
            tester.root().inner_html(),
            contains_substring("Correct content")
        )
    }

    #[dioxus_test::test]
    fn document_resolves_nested_queries_correctly() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    "Incorrect content"
                }
                div {
                    "data-testid": "Arbitrary testid",
                    div {
                        class: "arbitrary-class",
                        "Correct content"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("Arbitrary testid"))
            .query(".arbitrary-class")
            .expect(inner_html(eq("Correct content")))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_all_allows_matching_multiple_elements() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "some-class",
                }
                div {
                    class: "some-class",
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query_all(".some-class")
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_all_allows_matching_multiple_elements_as_subquery() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "some-class",
                }
                div {
                    class: "outer-class",
                    div {
                        class: "some-class",
                    }
                    div {
                        class: "some-class",
                    }
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(".outer-class")
            .query_all(".some-class")
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_all_allows_matching_multiple_elements_as_subquery_with_test_id() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "some-test-id",
                }
                div {
                    class: "outer-class",
                    div {
                        "data-testid": "some-test-id",
                    }
                    div {
                        "data-testid": "some-test-id",
                    }
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(".outer-class")
            .query_all(by_testid("some-test-id"))
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_all_allows_matching_multiple_elements_by_role() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                button {
                    onclick: |_| {},
                    "Button one"
                }
                button {
                    onclick: |_| {},
                    "Button two"
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query_all(by_role(Role::Button))
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_by_role_selects_subelement_when_used_as_subquery() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                button {
                     onclick: |_| {},
                     "A different label"
                }
                div {
                    class: "some-class",
                    button {
                         onclick: |_| {},
                         "Some label"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(".some-class")
            .query(by_role(Role::Button))
            .expect(inner_html(eq("Some label")))
            .immediately()
    }

    #[dioxus_test::test]
    async fn query_all_allows_matching_multiple_elements_as_subquery_with_role() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                button {
                    onclick: |_| {},
                    "Unmatched button"
                }
                div {
                    class: "outer-class",
                    button {
                        onclick: |_| {},
                        "Button one"
                    }
                    button {
                        onclick: |_| {},
                        "Button two"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(".outer-class")
            .query_all(by_role(Role::Button))
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn clicking_unclickable_element_causes_failure_with_correct_message() -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "arbitrary-testid",
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester.query(by_testid("arbitrary-testid")).click().await;

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                Attempted to send `click` event to noninteractive element:
                  <div data-testid="arbitrary-testid" />"#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn assertion_failure_message_includes_query_actual_value_description_and_explanation()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                     "data-testid": "the-label",
                     "Actual value"
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(by_testid("the-label"))
            .expect(inner_html(eq("Expected value")))
            .immediately();

        verify_that!(
            result,
            err(displays_as(eq(indoc!(
                r#"
                Element: [data-testid="the-label"]
                Expected: has inner HTML which
                  is equal to "Expected value"
                But was:
                  <div data-testid="the-label">
                    Actual value
                  </div>
                which has inner HTML which
                  isn't equal to "Expected value""#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn assertion_failure_message_includes_all_matched_elements_for_query_all()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                     "data-testid": "the-label",
                     "Actual value 1"
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query_all(by_testid("the-label"))
            .expect(is_empty())
            .immediately();

        verify_that!(
            result,
            err(displays_as(eq(indoc!(
                r#"
                Element: [data-testid="the-label"]
                Expected: is empty
                But was:
                [
                  <div data-testid="the-label">
                    Actual value 1
                  </div>
                ]
                which isn't empty"#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn document_allows_multiple_unresolved_queries_in_parallel() {
        #[component]
        fn MyComponent() -> Element {
            let mut text = use_signal(|| "Click me!");
            let mut label = use_signal(|| "Not clicked yet");
            rsx! {
                div {
                     "data-testid": "the-label",
                     {label}
                }
                button {
                     class: "test-button",
                     onclick: move |_| {
                         *text.write() = "Clicked";
                         *label.write() = "Now clicked";
                     },
                     {text}
                }
            }
        }

        let tester = render(MyComponent);
        let test_button = tester.query(".test-button");
        let label = tester.query(by_testid("the-label"));
        tester.query(".test-button").click().await.unwrap();
        test_button.expect(inner_html(eq("Clicked"))).await.unwrap();
        label
            .expect(inner_html(eq("Now clicked")))
            .immediately()
            .unwrap();
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    fn assertion_failure_message_includes_dom_when_no_element_matches_css_query() -> TestResult<()>
    {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class"
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".different-class")
            .expect(anything())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with CSS selector `.different-class`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div class="arbitrary-class" />
                    </main>
                  </body>
                </html>
                "#
            ))))
        )
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    fn assertion_failure_message_includes_dom_when_no_element_has_testid() -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "Arbitrary testid"
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(by_testid("Different testid"))
            .expect(anything())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div data-testid="Arbitrary testid" />
                    </main>
                  </body>
                </html>
                "#
            ))))
        )
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    async fn assertion_failure_message_includes_dom_when_element_was_awaited() -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "Arbitrary testid"
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(by_testid("Different testid"))
            .expect(anything())
            .await;

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div data-testid="Arbitrary testid" />
                    </main>
                  </body>
                </html>
                "#
            ))))
        )
    }

    #[dioxus_test::test]
    fn dom_displayed_in_assertion_failure_message_starts_from_node_of_innermost_matching_query()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".arbitrary-class")
            .query(by_testid("Different testid"))
            .expect(anything())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <div class="arbitrary-class">
                  <div data-testid="Arbitrary testid" />
                </div>
                "#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn dom_displayed_in_test_failure_message_starts_from_node_of_innermost_matching_query_when_requesting_resolved_element_directly()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".arbitrary-class")
            .query(by_testid("Different testid"))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <div class="arbitrary-class">
                  <div data-testid="Arbitrary testid" />
                </div>
                "#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn dom_displayed_in_test_failure_message_starts_from_node_of_innermost_matching_query_when_interacting_with_element()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".arbitrary-class")
            .query(by_testid("Different testid"))
            .click()
            .await;

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <div class="arbitrary-class">
                  <div data-testid="Arbitrary testid" />
                </div>
                "#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn dom_displayed_in_test_failure_message_starts_from_node_of_innermost_matching_query_in_async_mode()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".arbitrary-class")
            .query(by_testid("Different testid"))
            .expect(anything())
            .await;

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with test ID `Different testid`
                DOM is:
                <div class="arbitrary-class">
                  <div data-testid="Arbitrary testid" />
                </div>
                "#
            ))))
        )
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    fn assertion_failure_when_outer_node_not_matched_references_outer_node() -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".different-class")
            .query(by_testid("Arbitrary testid"))
            .expect(anything())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with CSS selector `.different-class`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div class="arbitrary-class">
                        <div data-testid="Arbitrary testid" />
                      </div>
                    </main>
                  </body>
                "#
            ))))
        )
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    async fn assertion_failure_when_outer_node_not_matched_references_outer_node_in_async_mode()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".different-class")
            .query(by_testid("Arbitrary testid"))
            .await;

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with CSS selector `.different-class`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div class="arbitrary-class">
                        <div data-testid="Arbitrary testid" />
                      </div>
                    </main>
                  </body>
                "#
            ))))
        )
    }

    // This asserts Blitz's synthetic document root, not the browser test page's root.
    #[cfg(not(target_arch = "wasm32"))]
    #[dioxus_test::test]
    fn assertion_failure_when_outer_node_not_matched_references_outer_node_in_immediate_mode()
    -> TestResult<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    class: "arbitrary-class",
                    div {
                        "data-testid": "Arbitrary testid"
                    }
                }
            }
        }
        let tester = render(MyComponent);

        let result = tester
            .query(".different-class")
            .query(by_testid("Arbitrary testid"))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(indoc!(
                r#"
                No such element with CSS selector `.different-class`
                DOM is:
                <html>
                  <head />
                  <body>
                    <main id="main">
                      <div class="arbitrary-class">
                        <div data-testid="Arbitrary testid" />
                      </div>
                    </main>
                  </body>
                "#
            ))))
        )
    }

    #[dioxus_test::test]
    async fn element_does_not_have_focus_before_setting_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeydown: move |_| {}
                }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("input"))
            .expect(not(has_focus()))
            .await
    }

    #[dioxus_test::test]
    async fn element_has_focus_after_setting_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    onkeyup: move |_| {}
                }
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeydown: move |_| {}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;

        tester.query(by_testid("input")).expect(has_focus()).await
    }

    #[dioxus_test::test]
    async fn element_processes_focus_event_when_gaining_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onfocus: move |_| {
                        input.set("Value set");
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("Value set")))
            .await
    }

    #[dioxus_test::test]
    async fn element_processes_focus_in_event_when_gaining_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onfocusin: move |_| {
                        input.set("Value set");
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("Value set")))
            .await
    }

    #[dioxus_test::test]
    async fn element_processes_blur_event_when_losin_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onblur: move |_| {
                        input.set("Value set");
                    }
                }
                div {
                    "data-testid": "second-element",
                    tabindex: "0",
                    onfocus: move |_| {}
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);
        tester.query(by_testid("input")).focus().await?;

        tester.query(by_testid("second-element")).focus().await?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("Value set")))
            .await
    }

    #[dioxus_test::test]
    async fn element_processes_focus_out_event_when_losing_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onfocusin: move |_| {}
                }
                div {
                    "data-testid": "second-element",
                    tabindex: "0",
                    onfocusin: move |_| {
                        input.set("Value set");
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);
        tester.query(by_testid("input")).focus().await?;

        tester.query(by_testid("second-element")).focus().await?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("Value set")))
            .await
    }

    #[dioxus_test::test]
    async fn key_down_is_processed_by_element_with_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(String::new);
            rsx! {
                div {
                    onkeyup: move |_| {}
                }
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeydown: move |e| {
                        input.set(e.key().to_string());
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;
        tester.key_down(Key::Character("A".into()), Modifiers::empty())?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("A")))
            .await
    }

    #[dioxus_test::test]
    async fn key_up_is_processed_by_element_with_focus() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(String::new);
            rsx! {
                div {
                    onkeyup: move |_| {}
                }
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeyup: move |e| {
                        input.set(e.key().to_string());
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;
        tester.key_up(Key::Character("A".into()), Modifiers::empty())?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("A")))
            .await
    }

    #[dioxus_test::test]
    async fn effects_are_processed_when_rendering() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut value = use_signal(String::new);
            use_effect(move || value.set("A value".into()));
            rsx! {
                div {
                    "data-testid": "value",
                    {value}
                }
            }
        }

        let tester = render(MyComponent);

        tester
            .query(by_testid("value"))
            .expect(inner_html(eq("A value")))
            .immediately()
    }

    #[dioxus_test::test]
    async fn effects_are_processed_when_handling_an_event() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut value = use_signal(String::new);
            let mut counter = use_signal(|| 0);
            use_effect(move || {
                value.set(format!("Counter value: {counter}"));
            });
            rsx! {
                button {
                    "data-testid": "button",
                    onclick: move |_| {
                        counter.set(counter() + 1);
                    }
                }
                div {
                    "data-testid": "value",
                    {value}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("button")).click().await?;

        tester
            .query(by_testid("value"))
            .expect(inner_html(eq("Counter value: 1")))
            .immediately()
    }

    #[dioxus_test::test]
    async fn styles_are_recomputed_when_handling_an_event_on_the_element() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut hidden = use_signal(|| true);
            rsx! {
                button {
                    "data-testid": "button",
                    onclick: move |_| {
                        hidden.set(false);
                    }
                }
                div {
                    "hidden": if *hidden.read() { "true" }
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("button")).click().await?;

        tester
            .query_all(by_role(Role::GenericContainer))
            .expect(len(gt(0)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn styles_are_recomputed_when_handling_key_down_event() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut hidden = use_signal(|| true);
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeydown: move |_| {
                        hidden.set(false);
                    }
                }
                h1 {
                    "hidden": if *hidden.read() { "true" }
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;
        tester.key_down(Key::Character("A".into()), Modifiers::empty())?;

        tester
            .query_all(by_role(Role::Heading))
            .expect(len(gt(0)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn styles_are_recomputed_when_handling_key_up_event() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut hidden = use_signal(|| true);
            rsx! {
                div {
                    "data-testid": "input",
                    tabindex: "0",
                    onkeyup: move |_| {
                        hidden.set(false);
                    }
                }
                h1 {
                    "hidden": if *hidden.read() { "true" }
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).focus().await?;
        tester.key_up(Key::Character("A".into()), Modifiers::empty())?;

        tester
            .query_all(by_role(Role::Heading))
            .expect(len(gt(0)))
            .immediately()
    }

    #[dioxus_test::test]
    async fn input_is_processed_by_target_element() -> crate::Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut input = use_signal(String::new);
            rsx! {
                input {
                    "data-testid": "input",
                    oninput: move |e| {
                        input.set(e.value());
                    }
                }
                div {
                    "data-testid": "output",
                    {input}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("input")).input("Some value").await?;

        tester
            .query(by_testid("output"))
            .expect(inner_html(eq("Some value")))
            .await
    }
}
