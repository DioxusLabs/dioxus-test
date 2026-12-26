use crate::element::ResolvedElement;
pub use test_that::matchers::{containers::*, *};
use test_that::{
    description::Description,
    matcher::{Describable, MatcherResult},
    prelude::Matcher,
};

/// Returns a [Matcher] which matches an element whose inner HTML is matched by the [Matcher]
/// `inner`.
pub fn inner_html(inner: impl Matcher<String>) -> impl Matcher<ResolvedElement> {
    struct InnerHtmlMatcher<InnerMatcher>(InnerMatcher);

    impl<InnerMatcher: Matcher<String>> Matcher<ResolvedElement> for InnerHtmlMatcher<InnerMatcher> {
        fn matches(&self, actual: &ResolvedElement) -> MatcherResult {
            let inner_html = actual.inner_html();
            self.0.matches(&inner_html)
        }
    }

    impl<InnerMatcher: Describable> Describable for InnerHtmlMatcher<InnerMatcher> {
        fn describe(&self, matcher_result: MatcherResult) -> test_that::description::Description {
            Description::new()
                .text("has inner HTML which")
                .nested(self.0.describe(matcher_result))
        }
    }

    InnerHtmlMatcher(inner)
}

/// Returns a [Matcher] which matches an element whose element `name` is matched by the [Matcher]
/// `inner`.
///
/// Because the attribute might not exist on the element, the inner matcher must match an
/// `Option<String>`. When asserting that the attribute exists, use `some()`:
///
/// ```
/// # use dioxus::prelude::*;
/// # use dioxus_test::{by_testid, matchers::{attribute, eq, some}, render};
/// #[component]
/// fn TestComponent() -> Element {
///     rsx! {
///         div {
///             "data-testid": "item",
///             "my-attribute": "A value",
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// fn attribute_value_is_present() -> dioxus_test::Result<()> {
///     let tester = render(TestComponent);
///
///     tester
///         .query(by_testid("item"))
///         .expect(attribute("my-attribute", some(eq("A value"))))
///         .immediately()
/// }
/// # #[cfg(not(target_arch = "wasm32"))] attribute_value_is_present().unwrap();
/// ```
///
/// When assertings its absence, use `none()`:
///
/// ```
/// # use dioxus::prelude::*;
/// # use dioxus_test::{by_testid, matchers::{attribute, none}, render};
/// #[component]
/// fn TestComponent() -> Element {
///     rsx! {
///         div {
///             "data-testid": "item",
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// fn attribute_value_is_absent() -> dioxus_test::Result<()> {
///     let tester = render(TestComponent);
///
///     tester
///         .query(by_testid("item"))
///         .expect(attribute("my-attribute", none()))
///         .immediately()
/// }
/// # #[cfg(not(target_arch = "wasm32"))] attribute_value_is_absent().unwrap();
/// ```
pub fn attribute(
    name: impl AsRef<str>,
    inner: impl Matcher<Option<String>>,
) -> impl Matcher<ResolvedElement> {
    struct AttributeMatcher<InnerMatcher>(String, InnerMatcher);

    impl<InnerMatcher: Matcher<Option<String>>> Matcher<ResolvedElement>
        for AttributeMatcher<InnerMatcher>
    {
        fn matches(&self, actual: &ResolvedElement) -> MatcherResult {
            let attribute_content = actual.attribute(&self.0);
            self.1.matches(&attribute_content)
        }
    }

    impl<InnerMatcher: Describable> Describable for AttributeMatcher<InnerMatcher> {
        fn describe(&self, matcher_result: MatcherResult) -> test_that::description::Description {
            Description::new()
                .text(format!("has an attribute `{}` matching", self.0))
                .nested(self.1.describe(matcher_result))
        }
    }

    AttributeMatcher(name.as_ref().to_string(), inner)
}

/// Returns a [Matcher] which matches the element which has keyboard focus.
///
/// ```
/// # use dioxus::prelude::*;
/// # use dioxus_test::{render, by_testid, matchers::has_focus};
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         input {
///             "data-testid": "input",
///             onkeydown: move |_| {}
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn focus_gives_input_keyboard_focus() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///
///     tester.query(by_testid("input")).focus().await?;
///
///     tester
///         .query(by_testid("input"))
///         .expect(has_focus())
///         .await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(focus_gives_input_keyboard_focus());
/// ```
pub fn has_focus() -> impl Matcher<ResolvedElement> {
    struct HasFocusMatcher;

    impl Matcher<ResolvedElement> for HasFocusMatcher {
        fn matches(&self, actual: &ResolvedElement) -> MatcherResult {
            actual.has_focus().into()
        }

        fn explain_match(&self, actual: &ResolvedElement) -> Description {
            match self.matches(actual) {
                MatcherResult::Match => "which has keyboard focus".into(),
                MatcherResult::NoMatch => Description::new()
                    .text("which does not have keyboard focus")
                    .nested(if let Some(focus_node_html) = actual.focus_node_html() {
                        Description::new()
                            .text("Element with focus is:")
                            .indent()
                            .text(focus_node_html)
                    } else {
                        Description::new().text("No element has focus")
                    }),
            }
        }
    }

    impl Describable for HasFocusMatcher {
        fn describe(&self, matcher_result: MatcherResult) -> Description {
            match matcher_result {
                MatcherResult::Match => "has keyboard focus".into(),
                MatcherResult::NoMatch => "does not have keyboard focus".into(),
            }
        }
    }

    HasFocusMatcher
}

#[cfg(test)]
mod tests {
    use crate::{Result, by_testid, matchers::attribute, render};
    use dioxus::prelude::*;
    use test_that::prelude::*;

    #[dioxus_test::test]
    async fn attribute_matches_when_asserting_async() -> Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "item",
                    "my-attribute": "Arbitrary value",
                }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_testid("item"))
            .expect(attribute("my-attribute", some(eq("Arbitrary value"))))
            .await
    }

    #[dioxus_test::test]
    fn attribute_does_not_match_when_attribute_has_wrong_value() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "item",
                    "my-attribute": "Arbitrary value",
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_testid("item"))
            .expect(attribute("my-attribute", some(eq("A different value"))))
            .immediately();

        verify_that!(result, err(anything()))
    }

    #[dioxus_test::test]
    fn attribute_does_not_match_when_attribute_is_missing() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "item",
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_testid("item"))
            .expect(attribute("my-attribute", some(eq("A different value"))))
            .immediately();

        verify_that!(result, err(anything()))
    }

    #[dioxus_test::test]
    fn attribute_does_not_match_when_attribute_is_present_but_asserting_absence() -> TestResult<()>
    {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "item",
                    "my-attribute": "Arbitrary value",
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_testid("item"))
            .expect(attribute("my-attribute", none()))
            .immediately();

        verify_that!(result, err(anything()))
    }

    #[dioxus_test::test]
    fn attribute_mismatch_message_includes_name_of_attribute_and_failure_explanation()
    -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "item",
                    "my-attribute": "Arbitrary value",
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_testid("item"))
            .expect(attribute("my-attribute", some(eq("A different value"))))
            .immediately();

        verify_that!(
            result,
            err(displays_as(all![
                contains_substring("has an attribute `my-attribute` matching"),
                contains_substring(r#"equal to "A different value""#)
            ]))
        )
    }
}
