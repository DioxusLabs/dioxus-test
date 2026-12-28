use crate::{
    DocumentTester, MouseButton, TesterError,
    element::ResolvedElement,
    query::{IntoQuery, LastElementQuery, NthElementQuery, ParentableQuery, Query},
};
use dioxus_html::{Modifiers, geometry::euclid::Point2D};
use std::{marker::PhantomData, ops::ControlFlow, pin::Pin};
use test_that::{description::Description, matcher::MatcherResult, prelude::Matcher};

/// The maximum number of attempts [`DocumentTester`] will make to find a given element or make a
/// given assertion on the DOM before concluding that the element will not appear.
// TODO: Make this configurable.
pub const MAX_TRIES: usize = 5;

pub trait EventLoopDriver {
    fn pump(&mut self) -> impl Future<Output = ()>;
}

pub trait Waitable: EventLoopDriver {
    type Output;
    fn check(&self) -> ControlFlow<Self::Output>;
    fn describe_failure(&self) -> TesterError;

    fn to_waitable_future<'vdom>(
        &'vdom mut self,
    ) -> Pin<Box<dyn Future<Output = Result<Self::Output, TesterError>> + 'vdom>>
    where
        Self: Sized,
    {
        Box::pin(async move {
            let mut tries = 0;
            loop {
                match self.check() {
                    ControlFlow::Break(data) => break Ok(data),
                    ControlFlow::Continue(_) => {
                        tries += 1;
                        if tries >= MAX_TRIES {
                            break Err(self.describe_failure());
                        }
                    }
                }
                self.pump().await;
            }
        })
    }
}

/// A representation of a single element on the DOM which may already exist or may exist in the
/// future.
///
/// A test can make assertions on the element with [`ElementCondition::expect`]. The test decides
/// whether to make the assertion immediately or await it.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              class: "test-component",
///              "Hello, world!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn my_component_renders_correctly() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     // This works only if the element has already been rendered.
///     tester.query(".test-component").expect(inner_html(eq("Hello, world!"))).immediately()?;
///     // This waits for the element to appear
///     tester.query(".test-component").expect(inner_html(eq("Hello, world!"))).await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly()).unwrap();
/// ```
///
/// A test can interact with the element once it appears, such as with [`ElementCondition::click`].
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         button {
///              class: "test-button",
///              onclick: move |_| {},
///              "Click me"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn my_component_has_a_button() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester.query(".test-button").click().await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_has_a_button()).unwrap();
/// ```
///
/// A test can also fetch or await an `ElementCondition` directly to produce a [`ResolvedElement`]
/// for further assertions.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              class: "test-component",
///              "Hello, world!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn my_component_renders_correctly() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     let element = tester.query(".test-component");
///
///     // This works only if the element has already been rendered.
///     let content = element.immediately()?.inner_html();
///     // This waits for the element to appear
///     let content = element.await?.inner_html();
///     assert_eq!(content, "Hello, world!");
///     Ok(())
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly()).unwrap();
/// ```
///
/// This will drive the event loop up to [`MAX_TRIES`] to await the appearance of the element. If
/// the element does not appear by then, the attempt to await the element returns an error.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::render;
/// # use dioxus_test::matchers::{anything, err};
/// # use dioxus_test::__private::test_that::verify_that;
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {}
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn awaiting_nonexistent_element_returns_error() {
///     let tester = render(MyComponent);
///     let element = tester.query(".nonexistent-component");
///
///     let result = element.await;
///     verify_that!(result, err(anything())).unwrap();
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(awaiting_nonexistent_element_returns_error());
/// ```
pub struct ElementCondition<'vdom, Q> {
    data: &'vdom DocumentTester,
    query: Q,
    action_position: Option<Point2D<f32, ElementFraction>>,
    trigger_button: Option<MouseButton>,
    modifiers: Modifiers,
}

/// A space where the upper left corner of the resolved element is at (0.0, 0.0) and the lower right
/// corner is at (1.0, 1.0).
pub(crate) struct ElementFraction;

impl<'vdom, Q: Clone> Clone for ElementCondition<'vdom, Q> {
    fn clone(&self) -> Self {
        Self {
            data: self.data,
            query: self.query.clone(),
            action_position: self.action_position,
            trigger_button: self.trigger_button,
            modifiers: self.modifiers,
        }
    }
}

impl<'vdom, Q: Query + Clone + 'vdom> ElementCondition<'vdom, Q> {
    pub(crate) fn new(data: &'vdom DocumentTester, query: Q) -> Self {
        Self {
            data,
            query,
            action_position: None,
            trigger_button: None,
            modifiers: Modifiers::empty(),
        }
    }

    /// Dispatches a `click` event to the element to which this query resolves.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onclick: move |_| {
    ///                 text.set("Clicked!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_click_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).click().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Clicked!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_click_event()).unwrap();
    /// ```
    ///
    /// The click lands at the centre of the resolved element. The methods [`at()`](Self::at) and
    /// [`with_button()`](Self::with_button) have no effect: this is always a click with the
    /// primary button. Use [`tap()`](Self::tap) with [`at()`](Self::at) to direct the event to a
    /// specific point.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) _are_ respected.
    ///
    /// The other events associated with a physical click or tap, such as `pointerdown` and
    /// `pointerup` are _not_ triggered. To trigger such events, use [`tap()`](Self::tap) instead.
    ///
    /// This dispatches the event directly to the resolved element. There is no hit testing. If
    /// another element obscures the resolved element, the resolved element still receives the
    /// event. Use [`tap()`](Self::tap) to have full hit testing.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             id: "frost",
    ///             style: "
    ///                 position: fixed; inset: 0;
    ///                 width: 100vw; height: 100dvh;
    ///                 max-width: none; max-height: none;
    ///                 margin: 0; padding: 0; border: none;
    ///                 background: #000;
    ///             ",
    ///         }
    ///         div {
    ///             "data-testid": "obscured-element",
    ///             onclick: move |_| {
    ///                 text.set("Clicked!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn obscured_element_receives_click_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("obscured-element")).click().await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Clicked!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(obscured_element_receives_click_event()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn click(&self) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.click();
        self.data.settle().await;
        result
    }

    /// Simulates the user tapping or clicking on the element to which query resolves.
    ///
    /// This results in the dispatch of the full sequence of events associated with a click or tap,
    /// including:
    ///
    /// - `pointerover`
    /// - `pointerenter`
    /// - `pointerdown`
    /// - `pointerup`
    /// - `click`
    ///
    /// The associated event handlers, if present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onpointerdown: move |_| {
    ///                 text.set("Tapped!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_tap_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).tap().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Tapped!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_tap_event()).unwrap();
    /// ```
    ///
    /// The exact location of the tap is specified by [`at()`](Self::at), or the centre of the
    /// element by default.
    ///
    /// This instructs the underlying runtime to perform hit testing. If another element obscures
    /// the resolved element, the resolved element does _not_ receive any events.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Not tapped!");
    ///     rsx! {
    ///         div {
    ///             id: "frost",
    ///             style: "
    ///                 position: fixed; inset: 0;
    ///                 width: 100vw; height: 100dvh;
    ///                 max-width: none; max-height: none;
    ///                 margin: 0; padding: 0; border: none;
    ///                 background: #000;
    ///             ",
    ///         }
    ///         div {
    ///             "data-testid": "obscured-element",
    ///             style: "width: 100px; height: 100px",
    ///             onpointerdown: move |_| {
    ///                 text.set("Tapped!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn obscured_element_does_not_receive_tap_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("obscured-element")).tap().await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Not tapped!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(obscured_element_does_not_receive_tap_event()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn tap(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.tap();
        self.data.settle().await;
        result
    }

    /// Dispatches a double click, i.e., two `click` events followed by a `dblclick` event to the
    /// element to which this query resolves.
    ///
    /// The `ondoubleclick` handler receives the `dblclick` event.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             ondoubleclick: move |_| {
    ///                 text.set("Double clicked!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_double_click_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).double_click().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Double clicked!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_double_click_event()).unwrap();
    /// ```
    ///
    /// The clicks land at the centre of the resolved element. The methods [`at()`](Self::at) and
    /// [`with_button()`](Self::with_button) have no effect: this is always a click with the
    /// primary button.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) _are_ respected.
    ///
    /// This dispatches the event directly to the resolved element. There is no hit testing. If
    /// another element obscures the resolved element, the resolved element still receives the
    /// event.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn double_click(&self) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.double_click();
        self.data.settle().await;
        result
    }

    /// Dispatches a double tap to the element to which this resolves.
    ///
    /// This has exactly the same effect as invoking [`tap()`](Self::tap) twice. If there is an
    /// `ondoubleclick` handler on the element, then the underlying platform will invoke it.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Not double tapped");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             ondoubleclick: move |_| {
    ///                 text.set("Double tapped!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_double_tap_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).double_tap().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Double tapped!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_double_tap_event()).unwrap();
    /// ```
    ///
    /// The platform counts consecutive taps to recognise a double click. It does so using the
    /// real clock, not simulated time: a tap counts as part of the same sequence if it lands within
    /// 500 ms and 2 pixels of the previous one. The `ondoubleclick` handler is invoked only on the
    /// second tap of a sequence. Thus it is _not_ invoked if another tap on the same spot
    /// precedes the double tap within 500 ms, for example from a previous `tap()` or
    /// `double_tap()`.
    pub async fn double_tap(&self) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.double_tap();
        self.data.settle().await;
        result
    }

    /// Simulates the user clicking or pressing but not yet releasing on the element to which this
    /// resolves.
    ///
    /// This results in the dispatch of the full sequence of events associated with a click or tap,
    /// including:
    ///
    /// - `pointerover`
    /// - `pointerenter`
    /// - `pointerdown`
    ///
    /// The associated event handlers, if present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Not pressed");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerdown: move |_| {
    ///                 text.set("Pressed!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn input_element_processes_entered_text() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).pointer_down().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Pressed!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(input_element_processes_entered_text()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn pointer_down(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.pointer_down();
        self.data.settle().await;
        result
    }

    /// Simulates the user releasing a previous click or press on the element to which this
    /// resolves.
    ///
    /// This dispatches the `pointerup` event to the element. Its associated event handler, if
    /// present, is then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Not released");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerup: move |_| {
    ///                 text.set("Released!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn input_element_processes_entered_text() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).pointer_up().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Released!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(input_element_processes_entered_text()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn pointer_up(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.pointer_up();
        self.data.settle().await;
        result
    }

    /// Simulates the user moving the pointer to the point given by the two parameters.
    ///
    /// The buttons reported as held are those pressed since the last release, for example by
    /// [`pointer_down()`](Self::pointer_down). None are held otherwise.
    ///
    /// The two parameters are in a coordinate system which places (0.0, 0.0) at the upper left of
    /// the element and (1.0, 1.0) at the lower right of the element. So, for example, (0.5, 0.5) is
    /// the centre and (0.1, 0.9) is near the lower left corner of the element.
    ///
    /// This dispatches the `pointermove` event to the element. Its associated event handler, if
    /// present, is then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html, starts_with}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| String::from("Not moved"));
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointermove: move |e| {
    ///                 let destination = e.client_coordinates();
    ///                 text.set(format!("Moved to ({}, {})", destination.x, destination.y))
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn input_element_processes_entered_text() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.pointer_down().await?;
    ///     element.move_pointer_to(0.9, 0.1).await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(starts_with("Moved to")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(input_element_processes_entered_text()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn move_pointer_to(
        &self,
        x_destination: f32,
        y_destination: f32,
    ) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.move_pointer_to(element.coordinates_of(x_destination, y_destination));
        self.data.settle().await;
        result
    }

    /// Simulates the system cancelling a touch interaction on the element to which this query
    /// resolves, for example because it takes the gesture over for scrolling.
    ///
    /// This dispatches the `pointercancel` and `touchcancel` events to the element. Their
    /// associated event handlers, if present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onpointercancel: move |_| {
    ///                 text.set("Cancelled!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_pointer_cancel_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.pointer_down().await?;
    ///     element.pointer_cancel().await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Cancelled!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_pointer_cancel_event()).unwrap();
    /// ```
    ///
    /// A cancelled touch no longer hovers the element, so this also dispatches `pointerout` and
    /// `pointerleave`.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn pointer_cancel(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.pointer_cancel();
        self.data.settle().await;
        result
    }

    /// Simulates the user moving the mouse pointer out of the document.
    ///
    /// This dispatches `pointerout`, `mouseout`, `pointerleave` and `mouseleave` to the element
    /// currently under the mouse pointer and its ancestors. The associated event handlers, if
    /// present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onmouseleave: move |_| {
    ///                 text.set("Left!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_pointer_leave_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.hover().await?;
    ///     element.pointer_leave().await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Left!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_pointer_leave_event()).unwrap();
    /// ```
    ///
    /// This acts on the document's hover state, not specifically on the element to which this
    /// query resolves. If no element is hovered, nothing is dispatched. The query only serves to
    /// locate the pointer coordinates carried by the events.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn pointer_leave(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.pointer_leave();
        self.data.settle().await;
        result
    }

    /// Simulates the user pressing but not yet releasing the primary mouse button on the element
    /// to which this resolves.
    ///
    /// Unlike [`pointer_down()`](Self::pointer_down), which simulates a finger, this simulates a
    /// mouse and so dispatches the mouse events in addition to the pointer events, including:
    ///
    /// - `pointerover`
    /// - `mouseover`
    /// - `pointerenter`
    /// - `mouseenter`
    /// - `pointerdown`
    /// - `mousedown`
    ///
    /// The associated event handlers, if present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onmousedown: move |_| {
    ///                 text.set("Pressed!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_mouse_down_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.mouse_down().await;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Pressed!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_mouse_down_event()).unwrap();
    /// ```
    ///
    /// The exact location of the press is specified by [`at()`](Self::at), or the centre of the
    /// element by default.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn mouse_down(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.mouse_down();
        self.data.settle().await;
        result
    }

    /// Simulates the user releasing the primary mouse button on the element to which this
    /// resolves.
    ///
    /// Unlike [`pointer_up()`](Self::pointer_up), which simulates a finger, this simulates a
    /// mouse and so dispatches the mouse events in addition to the pointer events. This
    /// dispatches `pointerup` and `mouseup`, followed by `click` when the button was previously
    /// pressed with [`mouse_down()`](Self::mouse_down). The associated event handlers, if
    /// present, are then invoked by the runtime.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onmouseup: move |_| {
    ///                 text.set("Released!")
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_mouse_up_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.mouse_down().await?;
    ///     element.mouse_up().await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Released!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_mouse_up_event()).unwrap();
    /// ```
    ///
    /// The exact location of the release is specified by [`at()`](Self::at), or the centre of the
    /// element by default.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn mouse_up(&self) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.mouse_up();
        self.data.settle().await;
        result
    }

    /// Simulates the user moving the mouse pointer to the point given by the two parameters.
    ///
    /// The two parameters are in a coordinate system which places (0.0, 0.0) at the upper left of
    /// the element and (1.0, 1.0) at the lower right of the element. So, for example, (0.5, 0.5) is
    /// the centre and (0.1, 0.9) is near the lower left corner of the element.
    ///
    /// This dispatches the `pointermove` and `mousemove` events to the element. Their associated
    /// event handlers, if present, are then invoked by the runtime. The buttons reported as held
    /// are those pressed since the last release, for example by [`mouse_down()`](Self::mouse_down).
    /// None are held otherwise.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html, starts_with}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| String::new());
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px",
    ///             onmousemove: move |e| {
    ///                 let destination = e.client_coordinates();
    ///                 text.set(format!("Moved to ({}, {})", destination.x, destination.y))
    ///             },
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_mouse_move_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.mouse_down().await?;
    ///     element.move_mouse_to(0.9, 0.1).await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(starts_with("Moved to")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_mouse_move_event()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn move_mouse_to(
        &self,
        x_destination: f32,
        y_destination: f32,
    ) -> Result<(), TesterError>
    where
        Q: Clone,
    {
        let element = self.clone().into_future().await?;
        let result = element.move_mouse_to(element.coordinates_of(x_destination, y_destination));
        self.data.settle().await;
        result
    }

    /// Simulates mouse wheel scrolling by the given numbers of horizontal and vertical lines on the
    /// element to which this resolves.
    ///
    /// On the native backend, each line corresponds to 20 pixels; this may differ on other
    /// backends.
    ///
    /// Positive numbers correspond to scrolling right, respectively downwards. Negative numbers
    /// correspond to scrolling left, respectively upwards.
    ///
    /// This dispatches a `wheel` event, which bubbles from the element under the mouse pointer.
    /// If this scrolls anything, a `scroll` event is also dispatched on each element which
    /// scrolled. The runtime then invokes the `onwheel` and `onscroll` event handlers on the next
    /// opportunity, if present.
    ///
    /// Scrolling starts at the element under the mouse pointer. Any part of the scroll which an
    /// element cannot consume is passed on to its nearest scrollable ancestor, and finally to the
    /// document. A scrolling element needs scrollable `overflow` and may be an ancestor of the
    /// resolved element. If nothing can scroll, for example because the content is already at its
    /// limit, no `scroll` event is dispatched.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| String::new());
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px; overflow-y: scroll",
    ///             onscroll: move |e| {
    ///                 text.set(format!("Scrolled to {}", e.scroll_top()))
    ///             },
    ///             div { style: "height: 1000px" }
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_wheel_lines_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.wheel_lines(0.0, 3.0).await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Scrolled to 60")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_wheel_lines_event()).unwrap();
    /// ```
    ///
    /// The event is positioned at [`at()`](Self::at), or the centre of the element by default. If
    /// the mouse is not already over the resolved element or one of its descendants, it is first
    /// moved to that position, as [`hover()`](Self::hover) does, and remains there afterwards.
    /// Otherwise it is not moved. Hit testing applies: an element obscuring the resolved element
    /// at that position receives the event instead.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) are applied.
    /// [`with_button()`](Self::with_button) has no effect.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn wheel_lines(
        &self,
        horizontal_lines: f64,
        vertical_lines: f64,
    ) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.wheel_lines(horizontal_lines, vertical_lines);
        self.data.settle().await;
        result
    }

    /// Simulates mouse wheel scrolling by the given numbers of horizontal and vertical pixels on
    /// the element to which this resolves.
    ///
    /// Positive numbers correspond to scrolling right, respectively downwards. Negative numbers
    /// correspond to scrolling left, respectively upwards.
    ///
    /// This dispatches a `wheel` event, which bubbles from the element under the mouse pointer.
    /// If this scrolls anything, a `scroll` event is also dispatched on each element which
    /// scrolled. The runtime then invokes the `onwheel` and `onscroll` event handlers on the next
    /// opportunity, if present.
    ///
    /// Scrolling starts at the element under the mouse pointer. Any part of the scroll which an
    /// element cannot consume is passed on to its nearest scrollable ancestor, and finally to the
    /// document. A scrolling element needs scrollable `overflow` and may be an ancestor of the
    /// resolved element. If nothing can scroll, for example because the content is already at its
    /// limit, no `scroll` event is dispatched.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| String::new());
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             style: "width: 100px; height: 100px; overflow-y: scroll",
    ///             onscroll: move |e| {
    ///                 text.set(format!("Scrolled to {}", e.scroll_top()))
    ///             },
    ///             div { style: "height: 1000px" }
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn element_processes_wheel_pixels_event() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     let element = tester.query(by_testid("element"));
    ///     element.wheel_pixels(0.0, 50.0).await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Scrolled to 50")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(element_processes_wheel_pixels_event()).unwrap();
    /// ```
    ///
    /// The event is positioned at [`at()`](Self::at), or the centre of the element by default. If
    /// the mouse is not already over the resolved element or one of its descendants, it is first
    /// moved to that position, as [`hover()`](Self::hover) does, and remains there afterwards.
    /// Otherwise it is not moved. Hit testing applies: an element obscuring the resolved element
    /// at that position receives the event instead.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) are applied.
    /// [`with_button()`](Self::with_button) has no effect.
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn wheel_pixels(
        &self,
        horizontal_pixels: f64,
        vertical_pixels: f64,
    ) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.wheel_pixels(horizontal_pixels, vertical_pixels);
        self.data.settle().await;
        result
    }

    /// Sets the keyboard focus to the element to which this query resolves.
    ///
    /// This means that keyboard focus events triggered through
    /// [`DocumentTester::key_down`][crate::DocumentTester::key_down] and
    /// [`DocumentTester::key_up`][crate::DocumentTester::key_up] will be routed through the
    /// matching element.
    ///
    /// Returns `Result::Ok` if the focus was successful, `Result::Err` if the matching element was
    /// not found in the DOM.
    pub async fn focus(&self) -> crate::Result<()> {
        let element = self.clone().into_future().await?;
        let result = element.focus();
        self.data.settle().await;
        result
    }

    /// Simulates the user hovering the mouse cursor over the element this instance represents.
    ///
    /// This is then handled by an element with the `onpointerenter` event handler.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Not hovered");
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerenter: move |_| {
    ///                 text.set("Hover!")
    ///             },
    ///             {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn input_element_processes_entered_text() -> dioxus_test::Result<()>{
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element")).hover().await?;
    ///     tester
    ///         .query(by_testid("element"))
    ///         .expect(inner_html(eq("Hover!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(input_element_processes_entered_text()).unwrap();
    /// ```
    ///
    /// This runs the event loop until the element appears, if necessary, up to [`MAX_TRIES`] times.
    /// It returns `Err` if the element does not appear.
    pub async fn hover(&self) -> Result<(), TesterError> {
        let element = self.clone().into_future().await?;
        let result = element.hover();
        self.data.settle().await;
        result
    }

    /// Inputs the given text on the element to which this query resolves.
    ///
    /// This does not respect keyboard focus. It operates as though the focus were switched to the
    /// matching element, then the data input, then the focus restored to its previous element.
    ///
    /// On a `<select>`, `text` is the value of the option to choose, and a `change` event follows
    /// the `input` event, as when a user chooses an option.
    ///
    /// ```
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut input = use_signal(String::new);
    ///     rsx! {
    ///         input {
    ///             "data-testid": "input",
    ///             oninput: move |e| {
    ///                 input.set(e.value());
    ///             }
    ///         }
    ///         div {
    ///             "data-testid": "output",
    ///             {input}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn input_element_processes_entered_text() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("input")).input("Entered value").await?;
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Entered value")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(input_element_processes_entered_text()).unwrap();
    /// ```
    pub async fn input(&self, text: impl Into<String>) -> crate::Result<()> {
        let element = self.clone().into_future().await?;
        let result = element.input(text);
        self.data.settle().await;
        result
    }

    /// Asserts that the given [`Matcher`] matches this element, either immediately or in the
    /// future.
    ///
    /// The test can require that the element already be present and matched:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn my_component_renders_correctly() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(".test-component")
    ///         .expect(inner_html(eq("Hello, world!")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] my_component_renders_correctly().unwrap();
    /// ```
    ///
    /// Or the test can wait for the element to exist (if necessary) and the condition to be
    /// matched using `await`:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn my_component_renders_correctly() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(".test-component")
    ///         .expect(inner_html(eq("Hello, world!")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly()).unwrap();
    /// ```
    ///
    /// > Warning! Be aware when awaiting the expectation that it will pass _as soon as that
    /// > expectation is true_. This can lead to the test passing even when the implementation is
    /// > wrong. Namely, suppose the test asserts that the state of a label is left unchanged after
    /// > clicking a button.
    /// >
    /// > ```
    /// > use dioxus::prelude::*;
    /// > use dioxus_test::{matchers::{eq, inner_html}, render};
    /// > use std::time::Duration;
    /// > # #[cfg(not(target_arch = "wasm32"))]
    /// > # use dioxus_test::__private::tokio::time::sleep;
    /// > # #[cfg(target_arch = "wasm32")]
    /// > # use dioxus_test::__private::gloo_timers::future::sleep;
    /// >
    /// > #[component]
    /// > fn MyComponent() -> Element {
    /// >     let mut text = use_signal(|| "Click me!");
    /// >     rsx! {
    /// >         button {
    /// >              class: "test-button",
    /// >              onclick: move |_| async move {
    /// >                  sleep(Duration::from_secs(1)).await;
    /// >                  *text.write() = "Don't click any more!";
    /// >              },
    /// >              {text}
    /// >         }
    /// >     }
    /// > }
    /// >
    /// > # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// > # /* Make sure this also compiles as a doctest.
    /// > #[dioxus_test::test]
    /// > # */
    /// > async fn my_component_does_not_change_label_on_click() -> dioxus_test::Result<()> {
    /// >     let tester = render(MyComponent);
    /// >     tester.query(".test-button").click().await?;
    /// >     tester
    /// >         .query(".test-button")
    /// >         // This should be wrong -- we actually _do_ change the label.
    /// >         .expect(inner_html(eq("Click me!")))
    /// >         .await
    /// > }
    /// > # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_does_not_change_label_on_click()).unwrap();
    /// > ```
    /// >
    /// > Because the assertion is true at the moment of the click, the test passes despite the
    /// > implementation being wrong!
    /// >
    /// > To fix this, first await an actual effect of the interaction which implies that the event
    /// > handler actually ran. _Then_ assert on the state.
    /// >
    /// > ```
    /// > use dioxus::prelude::*;
    /// > use dioxus_test::{by_testid, matchers::{eq, inner_html}, render};
    /// >
    /// > #[component]
    /// > fn MyComponent() -> Element {
    /// >     let mut label_text = use_signal(|| "Not yet clicked");
    /// >     let mut text = use_signal(|| "Click me!");
    /// >     rsx! {
    /// >         div {
    /// >              "data-testid": "test-label",
    /// >              {label_text}
    /// >         }
    /// >         button {
    /// >              class: "test-button",
    /// >              onclick: move |_| {
    /// >                  *label_text.write() = "Already clicked";
    /// >              },
    /// >              {text}
    /// >         }
    /// >     }
    /// > }
    /// >
    /// > # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// > # /* Make sure this also compiles as a doctest.
    /// > #[dioxus_test::test]
    /// > # */
    /// > async fn my_component_does_not_change_label_on_click() -> dioxus_test::Result<()> {
    /// >     let tester = render(MyComponent);
    /// >     tester.query(".test-button").click().await?;
    /// >     tester
    /// >         .query(by_testid("test-label"))
    /// >         .expect(inner_html(eq("Already clicked")))
    /// >         .await?;
    /// >     tester
    /// >         .query(".test-button")
    /// >         .expect(inner_html(eq("Click me!")))
    /// >         .immediately()
    /// > }
    /// > # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_does_not_change_label_on_click()).unwrap();
    /// > ```
    pub fn expect<M>(&self, matcher: M) -> MatcherCondition<'vdom, M, Self>
    where
        M: Matcher<ResolvedElement>,
    {
        MatcherCondition {
            element: self.clone(),
            matcher,
            phantom: Default::default(),
        }
    }

    /// Asserts that no element in the DOM matches the given query.
    ///
    /// One can make the assertion immediately:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    /// # use dioxus_test::matchers::{anything, err};
    /// # use dioxus_test::__private::test_that::verify_that;
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn immediate_no_match_succeeds_when_element_is_absent() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(".nonexistent-component")
    ///         .expect_no_matching_element() // No such element exists, so passes
    ///         .immediately()
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn immediate_no_match_fails_when_element_exists() {
    ///     let tester = render(MyComponent);
    ///     let result = tester
    ///         .query(".test-component")
    ///         .expect_no_matching_element() // Fails because there exists such an element
    ///         .immediately();
    ///     verify_that!(result, err(anything())).unwrap();
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] immediate_no_match_succeeds_when_element_is_absent().unwrap();
    /// # #[cfg(not(target_arch = "wasm32"))] immediate_no_match_fails_when_element_exists();
    /// ```
    ///
    /// On can also wait for the assertion with `await`:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn awaited_no_match_succeeds_when_element_is_absent() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(".nonexistent-component")
    ///         .expect_no_matching_element() // No such element exists, so passes
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(awaited_no_match_succeeds_when_element_is_absent()).unwrap();
    /// ```
    ///
    /// > Warning! The same warning applies as with [`expect`][Self::expect]: the assertion passes
    /// > as soon as _no_ matching element is found in the DOM, even if that is a temporary
    /// > condition which will change later.
    pub fn expect_no_matching_element(&self) -> NoMatchingElementCondition<'vdom, Q> {
        NoMatchingElementCondition {
            element: self.clone(),
            phantom: Default::default(),
        }
    }

    /// Resolves the element represented by this instance without running the event loop.
    ///
    /// This can be used to obtain a [`ResolvedElement`] on which the test can operate when one
    /// knows that the element must already exist.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::*;
    /// #[component]
    /// fn AComponent() -> Element {
    ///    rsx! {
    ///        button {
    ///            onclick: move |_| {},
    ///            "Click me!"
    ///        }
    ///    }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn immediately_resolved_element_can_be_clicked() -> dioxus_test::Result<()> {
    ///     let tester = dioxus_test::render(AComponent);
    ///     let query = tester.query("button");
    ///     query.immediately()?.click()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(immediately_resolved_element_can_be_clicked()).unwrap();
    /// ```
    pub fn immediately(&self) -> Result<ResolvedElement, TesterError> {
        match self.check() {
            ControlFlow::Continue(_) => Err(self.describe_failure()),
            ControlFlow::Break(b) => Ok(self.data.build_resolved_element(
                b,
                self.action_position,
                self.trigger_button,
                self.modifiers,
            )),
        }
    }

    /// Queries an element contained within the element matching this instance.
    ///
    /// The query is scoped to elements strictly contained inside the element to which this instance
    /// resolves. Elements not contained therein are not matched.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{by_testid, render, matchers::{eq, inner_html}};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///             class: "some-class",
    ///             "Incorrect content"
    ///         }
    ///         div {
    ///             "data-testid": "some-testid",
    ///             div {
    ///                 class: "some-class",
    ///                 "Correct content"
    ///             }
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn scoped_query_matches_only_descendants() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///
    ///     tester
    ///         .query(by_testid("some-testid"))
    ///         .query(".some-class")
    ///         .expect(inner_html(eq("Correct content")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] scoped_query_matches_only_descendants().unwrap();
    /// ```
    ///
    /// This can be used to narrow down problems with CSS selectors on larger, more complex DOMs.
    pub fn query(
        &'vdom self,
        query: impl IntoQuery,
    ) -> ElementCondition<'vdom, impl ParentableQuery + Clone> {
        let query = query.into_query().with_parent(&self.query);
        ElementCondition {
            data: self.data,
            query,
            action_position: self.action_position,
            trigger_button: self.trigger_button,
            modifiers: self.modifiers,
        }
    }

    /// Queries all matching elements contained within the element matching this instance.
    ///
    /// The query is scoped to elements strictly contained inside the element to which this instance
    /// resolves. Elements not contained therein are not matched.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{by_testid, render, matchers::{eq, len}};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///             class: "some-class",
    ///             "Non-matching element, since outside the container"
    ///         }
    ///         div {
    ///             "data-testid": "some-testid",
    ///             div {
    ///                 class: "some-class",
    ///                 "First matching element"
    ///             }
    ///             div {
    ///                 class: "some-class",
    ///                 "Second matching element"
    ///             }
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn scoped_query_all_counts_only_descendants() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///
    ///     tester
    ///         .query(by_testid("some-testid"))
    ///         .query_all(".some-class")
    ///         .expect(len(eq(2)))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] scoped_query_all_counts_only_descendants().unwrap();
    /// ```
    ///
    /// This can be used to narrow down problems with CSS selectors on larger, more complex DOMs.
    pub fn query_all(
        &'vdom self,
        query: impl IntoQuery,
    ) -> AllElementsCondition<'vdom, impl ParentableQuery + Clone> {
        let query = query.into_query().with_parent(&self.query);
        AllElementsCondition {
            data: self.data,
            query,
        }
    }

    fn describe_unexpected_element(&self) -> TesterError {
        self.query.describe_unexpected_element(self.data.backend())
    }

    /// Returns a new [ElementCondition] on which any pointer action (tap, click, pointer down
    /// etc.) will take place at the given coordinates relative to the element.
    ///
    /// By default, pointer actions take place at the centre of the element.
    ///
    /// The coordinate space puts the upper left of the resolved element at (0.0, 0.0) and the
    /// lower right at (1.0, 1.0). For example, the following places the tap near the upper right
    /// corner of the element:
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerdown: move |_| {
    ///                 println!("Tapped!")
    ///             },
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn tap_uses_relative_element_coordinates() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element"))
    ///         .at(0.9, 0.1)
    ///         .tap()
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(tap_uses_relative_element_coordinates()).unwrap();
    /// ```
    pub fn at(self, x: f32, y: f32) -> Self {
        Self {
            action_position: Some(Point2D::new(x, y)),
            ..self
        }
    }

    /// Returns a new [ElementCondition] on which any pointer action (tap, pointer down, mouse
    /// down etc.) will use the given [MouseButton].
    ///
    /// By default, pointer actions use [MouseButton::Primary]. The value [MouseButton::Unknown] is
    /// not permitted.
    ///
    /// This has no effect on [`click()`](Self::click), which always dispatches a click with the
    /// primary button directly to the element.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid, MouseButton};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerdown: move |e| {
    ///                 println!("Clicked with button {:?}", e.trigger_button())
    ///             },
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn tap_uses_secondary_mouse_button() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element"))
    ///         .with_button(MouseButton::Secondary)
    ///         .tap()
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(tap_uses_secondary_mouse_button()).unwrap();
    /// ```
    pub fn with_button(self, button: MouseButton) -> Self {
        assert_ne!(
            button,
            MouseButton::Unknown,
            "with_button: button must not be Unknown"
        );
        Self {
            trigger_button: Some(button),
            ..self
        }
    }

    /// Returns a new [ElementCondition] on which any pointer action (tap, pointer down, mouse
    /// down etc.) will occur with the given keyboard [Modifiers] applied.
    ///
    /// This replaces any existing modifiers. By default, no keyboard modifiers are applied.
    ///
    /// This does affect [`click()`](Self::click) and [`double_click()`][Self::double_click] as
    /// well.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{matchers::{eq, inner_html}, render, by_testid, Modifiers};
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///             "data-testid": "element",
    ///             onpointerdown: move |e| {
    ///                 if e.modifiers().shift() {
    ///                     println!("Clicked with shift held");
    ///                 }
    ///             },
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn tap_applies_shift_modifier() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester.query(by_testid("element"))
    ///         .with_modifiers(Modifiers::SHIFT)
    ///         .tap()
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(tap_applies_shift_modifier()).unwrap();
    /// ```
    pub fn with_modifiers(self, modifiers: Modifiers) -> Self {
        Self { modifiers, ..self }
    }
}

impl<'vdom, Q: Query> EventLoopDriver for ElementCondition<'vdom, Q> {
    async fn pump(&mut self) {
        let _ = self.data.pump().await;
    }
}

impl<'vdom, Q: Query> Waitable for ElementCondition<'vdom, Q> {
    type Output = crate::backend::NodeHandle;

    fn check(&self) -> ControlFlow<Self::Output> {
        if let Some(element) = self.query.get_first_element(self.data.backend()) {
            ControlFlow::Break(element)
        } else {
            ControlFlow::Continue(())
        }
    }

    fn describe_failure(&self) -> TesterError {
        self.query.describe_failure(self.data.backend())
    }
}

impl<'vdom, Q: Query, M> Matchable<M> for ElementCondition<'vdom, Q>
where
    M: Matcher<ResolvedElement>,
{
    fn matches(&self, matcher: &M) -> ControlFlow<()> {
        match Waitable::check(self) {
            ControlFlow::Continue(_) => ControlFlow::Continue(()),
            ControlFlow::Break(n) => {
                match matcher.matches(&self.data.build_resolved_element(
                    n,
                    self.action_position,
                    self.trigger_button,
                    self.modifiers,
                )) {
                    MatcherResult::Match => ControlFlow::Break(()),
                    MatcherResult::NoMatch => ControlFlow::Continue(()),
                }
            }
        }
    }

    fn explain_match_failure(&self, matcher: &M) -> TesterError {
        match Waitable::check(self) {
            ControlFlow::Continue(_) => self.query.describe_failure(self.data.backend()),
            ControlFlow::Break(n) => {
                let resolved = self.data.build_resolved_element(
                    n,
                    self.action_position,
                    self.trigger_button,
                    self.modifiers,
                );
                TesterError::AssertionFailure {
                    query: self.query.to_string(),
                    actual_outer_html: Description::new()
                        .nested(Description::new().text(resolved.outer_html()))
                        .to_string(),
                    matcher_description: matcher.describe(MatcherResult::Match).to_string(),
                    failure_explanation: matcher.explain_match(&resolved).to_string(),
                }
            }
        }
    }
}

impl<'vdom, Q: Query + 'vdom> IntoFuture for ElementCondition<'vdom, Q> {
    type Output = Result<ResolvedElement, TesterError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + 'vdom>>;

    fn into_future(mut self) -> Self::IntoFuture {
        Box::pin(async move {
            let node_id = self.to_waitable_future().await?;
            Ok(self.data.build_resolved_element(
                node_id,
                self.action_position,
                self.trigger_button,
                self.modifiers,
            ))
        })
    }
}

/// A representation of a set of elements on the DOM matching a query, currently or in the future.
///
/// A test can make assertions on the elements with [`AllElementsCondition::expect`]. The test decides
/// whether to make the assertion immediately or await it.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html, is_empty, not}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              class: "test-component",
///              "Hello, world!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn my_component_renders_correctly() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///
///     tester.query_all(".test-component").expect(not(is_empty())).immediately()?;
///
///     tester.query_all(".this-selector-does-not-exist").expect(is_empty()).await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly()).unwrap();
/// ```
///
/// The test can also resolve the elements into a `Vec` of [`ResolvedElement`] with
/// [`AllElementsCondition::immediately`].
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html, is_empty, not}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              class: "test-component",
///              "Hello, world!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// fn my_component_renders_correctly() {
///     let tester = render(MyComponent);
///     let elements = tester.query_all(".test-component");
///     assert!(!elements.immediately().is_empty());
/// }
/// # #[cfg(not(target_arch = "wasm32"))] my_component_renders_correctly();
/// ```
///
/// Unlike [`ElementCondition`], there is no notion of waiting for the matched elements to appear. The
/// must use [`AllElementsCondition::expect`] to await a condition on the set of elements.
#[derive(Clone)]
pub struct AllElementsCondition<'vdom, Q> {
    data: &'vdom DocumentTester,
    query: Q,
}

impl<'vdom, Q: Query + Clone + 'vdom> AllElementsCondition<'vdom, Q> {
    pub(crate) fn new(data: &'vdom DocumentTester, query: Q) -> Self {
        Self { data, query }
    }

    /// Asserts that the given [`Matcher`] matches this element collection, either immediately or in
    /// the future.
    ///
    /// The test can require that the element already be present and matched:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html, is_empty, not}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn my_component_renders_correctly() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(".test-component")
    ///         .expect(not(is_empty()))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] my_component_renders_correctly().unwrap();
    /// ```
    ///
    /// Or the test can wait for the condition to be matched using `await`:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html, is_empty, not}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn my_component_renders_correctly() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(".test-component")
    ///         .expect(not(is_empty()))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly()).unwrap();
    /// ```
    ///
    /// > Warning! The same warning applies as with [`ElementCondition`] about awaiting an
    /// > expectation: The test may spuriously pass despite the implementation being wrong.
    pub fn expect<M>(&self, matcher: M) -> MatcherCondition<'vdom, M, Self>
    where
        M: Matcher<Vec<ResolvedElement>>,
    {
        MatcherCondition {
            element: self.clone(),
            matcher,
            phantom: Default::default(),
        }
    }

    /// Resolves elements represented by this instance without running the event loop.
    ///
    /// This can be used to obtain the [`ResolvedElement`]'s on which the test can operate when one
    /// knows that all relevant elements must already exist.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, matchers::{eq, len}};
    /// #[component]
    /// fn AComponent() -> Element {
    ///    rsx! {
    ///        button {
    ///            onclick: move |_| {},
    ///            "Click me!"
    ///        }
    ///    }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn immediately_resolves_all_matching_elements() {
    ///     let tester = dioxus_test::render(AComponent);
    ///     let query = tester.query_all("button");
    ///     assert_eq!(query.immediately().len(), 1);
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(immediately_resolves_all_matching_elements());
    /// ```
    pub fn immediately(&self) -> Vec<ResolvedElement> {
        let node_ids = self.query.get_all_elements(self.data.backend());
        node_ids
            .into_iter()
            .map(|node_id| {
                self.data
                    .build_resolved_element(node_id, None, None, Modifiers::empty())
            })
            .collect()
    }

    /// Returns a new query for the nth element matching this query's condition in DOM order.
    ///
    /// The value is 0-based, so, e.g. passing `1` returns the _second_ matching element.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, matchers::{eq, inner_html}};
    /// #[component]
    /// fn AComponent() -> Element {
    ///    rsx! {
    ///        div {
    ///            "First matching div"
    ///        }
    ///        div {
    ///            "Second matching div"
    ///        }
    ///        div {
    ///            "Third matching div"
    ///        }
    ///    }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn nth_selects_second_matching_element() -> dioxus_test::Result<()> {
    ///     let tester = dioxus_test::render(AComponent);
    ///     tester
    ///         .query_all("div")
    ///         .nth(1)
    ///         .expect(inner_html(eq("Second matching div")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(nth_selects_second_matching_element()).unwrap();
    /// ```
    pub fn nth(&self, n: usize) -> ElementCondition<'vdom, NthElementQuery<Q>> {
        ElementCondition {
            data: self.data,
            query: NthElementQuery::new(self.query.clone(), n),
            action_position: None,
            trigger_button: None,
            modifiers: Modifiers::empty(),
        }
    }

    /// Returns a new query for the first element matching this query's condition in DOM order.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, matchers::{eq, inner_html}};
    /// #[component]
    /// fn AComponent() -> Element {
    ///    rsx! {
    ///        div {
    ///            "First matching div"
    ///        }
    ///        div {
    ///            "Second matching div"
    ///        }
    ///        div {
    ///            "Third matching div"
    ///        }
    ///    }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn first_selects_first_matching_element() -> dioxus_test::Result<()> {
    ///     let tester = dioxus_test::render(AComponent);
    ///     tester
    ///         .query_all("div")
    ///         .first()
    ///         .expect(inner_html(eq("First matching div")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(first_selects_first_matching_element()).unwrap();
    /// ```
    ///
    /// This method is a synonym for [`nth(0)`][Self::nth].
    pub fn first(&self) -> ElementCondition<'vdom, NthElementQuery<Q>> {
        ElementCondition {
            data: self.data,
            query: NthElementQuery::new(self.query.clone(), 0),
            action_position: None,
            trigger_button: None,
            modifiers: Modifiers::empty(),
        }
    }

    /// Returns a new query for the last element matching this query's condition in DOM order.
    ///
    /// ```rust
    /// # use dioxus::prelude::*;
    /// # use dioxus_test::{render, matchers::{eq, inner_html}};
    /// #[component]
    /// fn AComponent() -> Element {
    ///    rsx! {
    ///        div {
    ///            "First matching div"
    ///        }
    ///        div {
    ///            "Second matching div"
    ///        }
    ///        div {
    ///            "Third matching div"
    ///        }
    ///    }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn last_selects_last_matching_element() -> dioxus_test::Result<()> {
    ///     let tester = dioxus_test::render(AComponent);
    ///     tester
    ///         .query_all("div")
    ///         .last()
    ///         .expect(inner_html(eq("Third matching div")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(last_selects_last_matching_element()).unwrap();
    /// ```
    pub fn last(&self) -> ElementCondition<'vdom, LastElementQuery<Q>> {
        ElementCondition {
            data: self.data,
            query: LastElementQuery::new(self.query.clone()),
            action_position: None,
            trigger_button: None,
            modifiers: Modifiers::empty(),
        }
    }
}

impl<'vdom, Q: Query + Clone + 'vdom> EventLoopDriver for AllElementsCondition<'vdom, Q> {
    async fn pump(&mut self) {
        let _ = self.data.pump().await;
    }
}

impl<'vdom, Q: Query + Clone + 'vdom, M> Matchable<M> for AllElementsCondition<'vdom, Q>
where
    M: Matcher<Vec<ResolvedElement>>,
{
    fn matches(&self, matcher: &M) -> ControlFlow<()> {
        match matcher.matches(&self.immediately()) {
            MatcherResult::Match => ControlFlow::Break(()),
            MatcherResult::NoMatch => ControlFlow::Continue(()),
        }
    }

    fn explain_match_failure(&self, matcher: &M) -> TesterError {
        let resolved = self.immediately();
        TesterError::AssertionFailure {
            query: self.query.to_string(),
            actual_outer_html: Description::new()
                .text("[")
                .nested(Description::new().text(resolved.iter().fold(
                    String::new(),
                    |mut acc, element| {
                        if !acc.is_empty() {
                            acc.push_str(",\n");
                        }
                        acc.push_str(&element.outer_html());
                        acc
                    },
                )))
                .text("]")
                .to_string(),
            matcher_description: matcher.describe(MatcherResult::Match).to_string(),
            failure_explanation: matcher.explain_match(&resolved).to_string(),
        }
    }
}

/// A representation of a concrete assertion on an element or set of elements using a [`Matcher`].
///
/// This can be awaited like a `Future`, in which case it resolves to a `Result<(), TesterError>`:
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{matchers::{eq, inner_html}, render, TesterError};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              class: "test-component",
///              "Hello, world!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn my_component_renders_correctly() -> Result<(), TesterError> {
///     let tester = render(MyComponent);
///     tester
///         .query(".test-component")
///         .expect(inner_html(eq("Hello, world!")))
///         .await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_renders_correctly());
/// ```
///
/// This will then drive the event loop up to [`MAX_TRIES`] times until the condition is true. If it
/// is not true in that time, the assertion fails and this instance resolves to a `Result::Err`.
///
/// The test can make this assertion immediately with [`MatcherCondition::immediately`].
pub struct MatcherCondition<'vdom, M, W> {
    element: W,
    matcher: M,
    phantom: PhantomData<&'vdom ()>,
}

impl<'vdom, M, W> MatcherCondition<'vdom, M, W>
where
    W: Matchable<M>,
{
    /// Asserts that the matcher in this instance matches the element or set of elements
    /// immediately.
    ///
    /// This can be used, for example, to assert on the state of the DOM immediately after its
    /// initial render.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {
    ///              class: "test-component",
    ///              "Hello, world!"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn my_component_renders_correctly() {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(".test-component")
    ///         .expect(inner_html(eq("Hello, world!")))
    ///         .immediately()
    ///         .unwrap();
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] my_component_renders_correctly();
    /// ```
    ///
    /// This can also be used if the state of the DOM has already advanced to a point where the
    /// assertion should pass because the test has already used an asynchronous assertion on it.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{by_testid, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Click me!");
    ///     let mut label = use_signal(|| "Not clicked yet");
    ///     rsx! {
    ///         div {
    ///              "data-testid": "the-label",
    ///              {label}
    ///         }
    ///         button {
    ///              class: "test-button",
    ///              onclick: move |_| {
    ///                  *text.write() = "Clicked";
    ///                  *label.write() = "Now clicked";
    ///              },
    ///              {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn my_component_changes_button_text_on_click() {
    ///     let tester = render(MyComponent);
    ///     let test_button = tester.query(".test-button");
    ///     test_button.click().await.unwrap();
    ///     test_button.expect(inner_html(eq("Clicked"))).await.unwrap();
    ///     tester
    ///         .query(by_testid("the-label"))
    ///         .expect(inner_html(eq("Now clicked")))
    ///         .immediately()
    ///         .unwrap();
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_changes_button_text_on_click());
    /// ```
    ///
    /// This does not await any asynchronous actions, such as network activity to responding to user
    /// interaction. For example, the following test will fail:
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{matchers::{eq, inner_html}, render};
    /// use std::time::Duration;
    /// # use dioxus_test::matchers::{anything, err};
    /// # use dioxus_test::__private::test_that::verify_that;
    /// # #[cfg(not(target_arch = "wasm32"))]
    /// # use dioxus_test::__private::tokio::time::sleep;
    /// # #[cfg(target_arch = "wasm32")]
    /// # use dioxus_test::__private::gloo_timers::future::sleep;
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut text = use_signal(|| "Click me!");
    ///     rsx! {
    ///         button {
    ///              class: "test-button",
    ///              onclick: move |_| async move {
    ///                  sleep(Duration::from_secs(1)).await;
    ///                  *text.write() = "Don't click any more!";
    ///              },
    ///              {text}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn my_component_changes_button_text_on_click() {
    ///     let tester = render(MyComponent);
    ///     tester.query(".test-button").click().await;
    ///     let result = tester
    ///         .query(".test-button")
    ///         .expect(inner_html(eq("Don't click any more!")))
    ///         .immediately();
    ///     verify_that!(result, err(anything())).unwrap();
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(my_component_changes_button_text_on_click());
    /// ```
    pub fn immediately(&'vdom self) -> Result<(), TesterError> {
        match self.element.matches(&self.matcher) {
            ControlFlow::Continue(_) => Err(self.element.explain_match_failure(&self.matcher)),
            ControlFlow::Break(_) => Ok(()),
        }
    }
}

impl<'vdom, M, W> EventLoopDriver for MatcherCondition<'vdom, M, W>
where
    W: EventLoopDriver,
{
    async fn pump(&mut self) {
        self.element.pump().await;
    }
}

impl<'vdom, M, W> Waitable for MatcherCondition<'vdom, M, W>
where
    W: EventLoopDriver + Matchable<M>,
{
    type Output = ();

    fn check(&self) -> ControlFlow<Self::Output> {
        self.element.matches(&self.matcher)
    }

    fn describe_failure(&self) -> TesterError {
        self.element.explain_match_failure(&self.matcher)
    }
}

impl<'vdom, M, W> IntoFuture for MatcherCondition<'vdom, M, W>
where
    Self: Waitable<Output = ()> + 'vdom,
{
    type Output = Result<(), TesterError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + 'vdom>>;

    fn into_future(mut self) -> Self::IntoFuture {
        Box::pin(async move { self.to_waitable_future().await })
    }
}

/// A datum on which one can invoke a [Matcher].
///
/// This allows [MatcherCondition] to work with both [ElementCondition] and [AllElementsCondition].
pub trait Matchable<M> {
    fn matches(&self, matcher: &M) -> ControlFlow<()>;

    fn explain_match_failure(&self, matcher: &M) -> TesterError;
}

/// A representation of an assertion that no element exists in the DOM matching the given
/// [`ElementCondition`].
///
/// This will drive the event loop up to [`MAX_TRIES`] to await the disappearance of the element. If
/// the element is still matched after that, the attempt to await the condition returns an error.
pub struct NoMatchingElementCondition<'vdom, Q> {
    element: ElementCondition<'vdom, Q>,
    phantom: PhantomData<&'vdom ()>,
}

impl<'vdom, Q: Query + Clone> NoMatchingElementCondition<'vdom, Q> {
    /// Results this condition without running the event loop.
    ///
    /// This returns `Result::Ok` if no matching element is found in the DOM in its current state,
    /// `Result::Err` if a matching element is present.
    pub fn immediately(&'vdom self) -> Result<(), TesterError> {
        match self.element.check() {
            ControlFlow::Continue(_) => Ok(()),
            ControlFlow::Break(_) => Err(self.describe_failure()),
        }
    }
}

impl<'vdom, Q: Query> EventLoopDriver for NoMatchingElementCondition<'vdom, Q> {
    async fn pump(&mut self) {
        self.element.pump().await;
    }
}

impl<'vdom, Q: Query + Clone> Waitable for NoMatchingElementCondition<'vdom, Q> {
    type Output = ();

    fn check(&self) -> ControlFlow<Self::Output> {
        match self.element.check() {
            ControlFlow::Continue(_) => ControlFlow::Break(()),
            ControlFlow::Break(_) => ControlFlow::Continue(()),
        }
    }

    fn describe_failure(&self) -> TesterError {
        self.element.describe_unexpected_element()
    }
}

impl<'vdom, Q: Query + Clone + 'vdom> IntoFuture for NoMatchingElementCondition<'vdom, Q> {
    type Output = Result<(), TesterError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + 'vdom>>;

    fn into_future(mut self) -> Self::IntoFuture {
        Box::pin(async move { self.to_waitable_future().await })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        by_role,
        matchers::{eq, inner_html},
        render,
    };
    use accesskit::Role;
    use dioxus::prelude::*;
    use test_that::prelude::*;

    #[dioxus_test::test]
    fn shows_correct_failure_message_when_nth_element_does_not_match() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "First"
                }
                div {
                    "Second"
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query_all(by_role(Role::GenericContainer))
            .nth(1)
            .expect(inner_html(eq("Third")))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"role="GenericContainer"; requested element #1"#
            )))
        )
    }

    #[dioxus_test::test]
    fn shows_correct_failure_message_when_nth_element_does_not_exist() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "First"
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query_all(by_role(Role::GenericContainer))
            .nth(1)
            .expect(inner_html(eq("Third")))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"Not enough elements matching role="GenericContainer"; requested element #1, found 1"#
            )))
        )
    }

    #[dioxus_test::test]
    fn shows_correct_failure_message_when_nth_element_unexpectedly_exists() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "First"
                }
                div {
                    "Second"
                }
                div {
                    "Third"
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query_all(by_role(Role::GenericContainer))
            .nth(2)
            .expect_no_matching_element()
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"Unexpected element matching role="GenericContainer"; asserted element #2 does not exist, found 3"#
            )))
        )
    }

    #[dioxus_test::test]
    fn shows_correct_failure_message_when_last_element_does_not_exist() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "First"
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query_all(by_role(Role::Button))
            .last()
            .expect(inner_html(eq("Third")))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button""#
            )))
        )
    }
}
