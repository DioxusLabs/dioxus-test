use crate::TesterError;
use crate::backend::{AriaTree, Backend, NodeHandle};
use accesskit::Role;
use std::rc::Rc;
use test_that::{
    matcher::{Matcher, MatcherResult},
    matchers::{none, some},
};

/// A value which can be turned into a CSS selector to query the DOM.
///
/// This is implemented for all types which dereference to `str`, including `&str` and `String`.
///
/// One can also select by [testid](https://testing-library.com/docs/queries/bytestid/) using the
/// function [by_testid].
pub trait Query: ToString {
    /// Returns the node ID of the first element in DOM order matching this query.
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle>;

    /// Returns the node IDs of all elements matching this query.
    fn get_all_elements(&self, document: &dyn Backend) -> Vec<NodeHandle>;

    /// Constructs a [TesterError] representing this query failing to match an element.
    fn describe_failure(&self, document: &dyn Backend) -> TesterError;

    /// Constructs a [TesterError] representing this query unexpectedly matching an element which
    /// is not supposed to exist.
    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError;

    /// Renders the DOM surrounding this query as a pretty-printed string.
    ///
    /// If the query has no parent, this renders the entire DOM of the document. If it has a parent,
    /// and that parent matches an element, then it renders the DOM of that element. If it has a
    /// parent which is not matched, then it returns the output of `render_parent_dom` on the
    /// parent.
    fn render_parent_dom(&self, document: &dyn Backend) -> String;
}

/// A data type which can be converted into the associated [Query].
///
/// Each concrete query returned by the functions in this model implements this trivially. In
/// addition, string-like types implement this to construct [CssSelectorQuery].
pub trait IntoQuery {
    type Query: ParentableQuery + Clone;

    fn into_query(self) -> Self::Query;
}

/// A [Query] on which one can set a parent query.
///
/// This is a separate trait so that [Query] remains dyn-compatible. All existing query types
/// implement it.
pub trait ParentableQuery: Query {
    /// Constructs a new [ParentableQuery] from this instance with the parent set to the given
    /// value.
    fn with_parent(self, parent: &dyn Query) -> impl ParentableQuery + Clone;
}

/// A query based on an arbitrary CSS selector.
#[derive(Clone)]
pub struct CssSelectorQuery<'parent, T>(T, Option<&'parent dyn Query>);

impl<T: AsRef<str> + std::fmt::Display + Clone> IntoQuery for T {
    type Query = CssSelectorQuery<'static, T>;

    fn into_query(self) -> Self::Query {
        CssSelectorQuery(self, None)
    }
}

impl<'parent, T: std::fmt::Display> std::fmt::Display for CssSelectorQuery<'parent, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl<'parent, T: AsRef<str> + std::fmt::Display + Clone> Query for CssSelectorQuery<'parent, T> {
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle> {
        let selector_list = self
            .parse_css_selector_to_query(document)
            .expect("Error parsing CSS selector");
        get_first_element_with_selector(document, selector_list, self.1)
    }

    fn get_all_elements(&self, document: &dyn Backend) -> Vec<NodeHandle> {
        let selector_list = self
            .parse_css_selector_to_query(document)
            .expect("Error parsing CSS selector");
        get_all_elements_with_selector(document, selector_list, self.1)
    }

    fn render_parent_dom(&self, document: &dyn Backend) -> String {
        render_parent_dom(self.1, document)
    }

    fn describe_failure(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.1
            && parent.get_first_element(document).is_none()
        {
            parent.describe_failure(document)
        } else {
            TesterError::NoSuchElementWithCssSelector(
                self.0.as_ref().into(),
                self.render_parent_dom(document),
            )
        }
    }

    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.1
            && parent.get_first_element(document).is_none()
        {
            parent.describe_unexpected_element(document)
        } else {
            TesterError::UnexpectedElementWithCssSelector(
                self.0.as_ref().into(),
                self.render_parent_dom(document),
            )
        }
    }
}

impl<'parent, T: AsRef<str> + std::fmt::Display + Clone> CssSelectorQuery<'parent, T> {
    fn parse_css_selector_to_query(&self, document: &dyn Backend) -> Result<String, TesterError> {
        document.validate_selector(self.0.as_ref())?;
        Ok(self.0.as_ref().to_string())
    }
}

impl<'parent, T: AsRef<str> + std::fmt::Display + Clone> ParentableQuery
    for CssSelectorQuery<'parent, T>
{
    fn with_parent(self, parent: &dyn Query) -> impl ParentableQuery + Clone {
        CssSelectorQuery(self.0, Some(parent))
    }
}

/// Returns a query selector matching elements with the given value in the `data-testid` attribute.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{by_testid, matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         div {
///              "data-testid": "the-label",
///              "Label content"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// fn finds_element_by_test_id() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_testid("the-label"))
///         .expect(inner_html(eq("Label content")))
///         .immediately()
/// }
/// # #[cfg(not(target_arch = "wasm32"))] finds_element_by_test_id().unwrap();
/// ```
///
/// This attribute is a common convention for marking DOM components with which tests interact. Find
/// more information [here](https://testing-library.com/docs/queries/bytestid/).
pub fn by_testid(testid: impl AsRef<str>) -> impl IntoQuery {
    QueryByTestId(testid.as_ref().to_string(), None)
}

#[derive(Clone)]
struct QueryByTestId<'parent>(String, Option<&'parent dyn Query>);

impl<'parent> Query for QueryByTestId<'parent> {
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle> {
        let selector_list = self.create_selector(document);
        get_first_element_with_selector(document, selector_list, self.1)
    }

    fn get_all_elements(&self, document: &dyn Backend) -> Vec<NodeHandle> {
        let selector_list = self.create_selector(document);
        get_all_elements_with_selector(document, selector_list, self.1)
    }

    fn render_parent_dom(&self, document: &dyn Backend) -> String {
        render_parent_dom(self.1, document)
    }

    fn describe_failure(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.1
            && parent.get_first_element(document).is_none()
        {
            parent.describe_failure(document)
        } else {
            TesterError::NoSuchElementWithTestId(self.0.clone(), self.render_parent_dom(document))
        }
    }

    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.1
            && parent.get_first_element(document).is_none()
        {
            parent.describe_unexpected_element(document)
        } else {
            TesterError::UnexpectedElementWithTestId(
                self.0.clone(),
                self.render_parent_dom(document),
            )
        }
    }
}

impl<'parent> QueryByTestId<'parent> {
    fn create_selector(&self, document: &dyn Backend) -> String {
        let selector = format!(r#"[data-testid="{}"]"#, self.0);
        document
            .validate_selector(&selector)
            .expect("Selector with testid should always parse");
        selector
    }
}

impl<'parent> ParentableQuery for QueryByTestId<'parent> {
    fn with_parent(self, parent: &dyn Query) -> impl ParentableQuery + Clone {
        QueryByTestId(self.0, Some(parent))
    }
}

impl<'parent> std::fmt::Display for QueryByTestId<'parent> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, r#"[data-testid="{}"]"#, self.0)
    }
}

impl<'parent> IntoQuery for QueryByTestId<'parent> {
    type Query = Self;

    fn into_query(self) -> Self::Query {
        self
    }
}

fn get_first_element_with_selector(
    document: &dyn Backend,
    selector: String,
    parent: Option<&dyn Query>,
) -> Option<NodeHandle> {
    let scope = if let Some(parent) = parent {
        parent.get_first_element(document)?
    } else {
        document.root()
    };
    document.select_first(&scope, &selector)
}

fn get_all_elements_with_selector(
    document: &dyn Backend,
    selector: String,
    parent: Option<&dyn Query>,
) -> Vec<NodeHandle> {
    let scope = if let Some(parent) = parent {
        let Some(parent_node_id) = parent.get_first_element(document) else {
            return Default::default();
        };
        parent_node_id
    } else {
        document.root()
    };
    document.select_all(&scope, &selector)
}

fn render_parent_dom(parent: Option<&dyn Query>, document: &dyn Backend) -> String {
    match parent {
        Some(parent) => match parent.get_first_element(document) {
            Some(element) => document.outer_html(&element),
            None => parent.render_parent_dom(document),
        },
        None => document.root_element_html(),
    }
}

/// Returns a query selector matching elements with the given ARIA role.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     rsx! {
///         button {
///              onclick: |_| {
///                  print!("Clicked!")
///              },
///              "Click me!"
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn clicks_button_by_role() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_role(Role::Button))
///         .click()
///         .await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(clicks_button_by_role()).unwrap();
/// ```
///
/// Only elements which ae not hidden from assistive technology are matched by default. To include
/// hidden elements, use the methods [`include_hidden`][crate::QueryByAriaProperties::include_hidden]
/// or [`only_hidden`][crate::QueryByAriaProperties::only_hidden]. These only affect elements which
/// are included in the ARIA tree but hidden via the attribute `aria-hidden`, not those which are
/// completely removed from the ARIA tree via CSS selector or the HTML `hidden` attribute.
///
/// Elements which are hidden from the accessibility tree altogether via the `hidden` attribute or
/// the CSS properties `display: none` and `visibility: hidden` cannot be queried with this method.
pub fn by_role(role: Role) -> QueryByAriaProperties<'static> {
    QueryByAriaProperties {
        role: Some(role),
        hidden: Some(false),
        ..Default::default()
    }
}

/// Returns a query selector matching elements whose accessible name is matched by the given
/// matcher.
///
/// See [W3C documentation](https://w3c.github.io/accname/#dfn-accessible-name) for more
/// information on the ARIA accessible name of an element.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{Role, by_name, by_testid, matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     let mut output = use_signal(|| "");
///     rsx! {
///         button {
///              onclick: move |_| {
///                  output.set("Wrong button clicked")
///              },
///              "aria-label": "Do not click me!",
///              "Do not click me!"
///         }
///         button {
///              onclick: move |_| {
///                  output.set("Right button clicked")
///              },
///              "aria-label": "Click me!",
///              "Click me!"
///         }
///         div {
///              "data-testid": "output",
///              {output}
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn clicks_button_by_accessible_name() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_name(eq("Click me!")))
///         .click()
///         .await?;
///
///     tester
///         .query(by_testid("output"))
///         .expect(inner_html(eq("Right button clicked")))
///         .immediately()
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(clicks_button_by_accessible_name()).unwrap();
/// ```
///
/// You can use the following matchers:
///
/// - [`eq`][crate::matchers::eq] for exact equality,
/// - [`contains_substring`][crate::matchers::contains_substring] for string containment,
/// - [`starts_with`][crate::matchers::starts_with] to match the start of the string,
/// - [`ends_with`][crate::matchers::ends_with] to match the end of the string,
/// - [`matches_regex`][crate::matchers::matches_regex] to match names fully satisfying the
///   given regular expression,
/// - [`contains_regex`][crate::matchers::contains_regex] to match names containing a substring
///   satisfying the given regular expression.
///
/// For case-insensitive matching, invoke the method
/// [`ignoring_ascii_case`][crate::matchers::StrMatcherConfigurator::ignoring_ascii_case]. This
/// is available on all matchers above _except_ `matches_regex` and `contains_regex`.
///
/// ```
/// use dioxus::prelude::*;
/// use dioxus_test::{Role, by_name, by_testid, matchers::{eq, inner_html, StrMatcherConfigurator as _}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     let mut output = use_signal(|| "");
///     rsx! {
///         button {
///              onclick: move |_| {
///                  output.set("Button clicked")
///              },
///              "aria-label": "Click me!",
///              "Click me!"
///         }
///         div {
///              "data-testid": "output",
///              {output}
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn matches_accessible_name_ignoring_ascii_case() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_name(eq("click ME!").ignoring_ascii_case()))
///         .click()
///         .await?;
///
///     tester
///         .query(by_testid("output"))
///         .expect(inner_html(eq("Button clicked")))
///         .immediately()
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(matches_accessible_name_ignoring_ascii_case()).unwrap();
/// ```
pub fn by_name(label: impl for<'a> Matcher<&'a str> + 'static) -> QueryByAriaProperties<'static> {
    QueryByAriaProperties {
        name: Some(Rc::new(some(label))),
        hidden: Some(false),
        ..Default::default()
    }
}

/// Returns a query selector matching elements whose placeholder is matched by the given matcher.
///
/// ```ignore
/// # // Ignored until a released Blitz sets the placeholder on accessibility nodes.
/// use dioxus::prelude::*;
/// use dioxus_test::{Role, by_placeholder, by_testid, matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     let mut output = use_signal(|| String::new());
///     rsx! {
///         input {
///              placeholder: "Incorrect placeholder",
///         }
///         input {
///              oninput: move |e| {
///                  output.set(e.value());
///              },
///              placeholder: "Correct placeholder",
///         }
///         div {
///              "data-testid": "output",
///              {output}
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn inputs_text_by_placeholder() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_placeholder(eq("Correct placeholder")))
///         .input("Arbitrary text")
///         .await?;
///
///     tester
///         .query(by_testid("output"))
///         .expect(inner_html(eq("Arbitrary text")))
///         .await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(inputs_text_by_placeholder()).unwrap();
/// ```
///
/// See [`by_name`] for more information on the matchers one can use with this query function.
pub fn by_placeholder(
    label: impl for<'a> Matcher<&'a str> + 'static,
) -> QueryByAriaProperties<'static> {
    QueryByAriaProperties {
        placeholder: Some(Rc::new(some(label))),
        hidden: Some(false),
        ..Default::default()
    }
}

/// Returns a query selector matching elements whose tooltip is matched by the given matcher.
///
///
/// The [tooltip](https://docs.rs/accesskit/latest/accesskit/struct.Node.html#method.tooltip) of
/// an element is normally set from the global
/// [`title` attribute](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Global_attributes/title).
///
/// ```ignore
/// # // Ignored until a released Blitz sets the tooltip (`title`) on accessibility nodes.
/// use dioxus::prelude::*;
/// use dioxus_test::{Role, by_tooltip, by_testid, matchers::{eq, inner_html}, render};
///
/// #[component]
/// fn MyComponent() -> Element {
///     let mut output = use_signal(|| String::new());
///     rsx! {
///         input {
///              title: "Incorrect tooltip",
///         }
///         input {
///              oninput: move |e| {
///                  output.set(e.value());
///              },
///              title: "Correct tooltip",
///         }
///         div {
///              "data-testid": "output",
///              {output}
///         }
///     }
/// }
///
/// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
/// # /* Make sure this also compiles as a doctest.
/// #[dioxus_test::test]
/// # */
/// async fn inputs_text_by_tooltip() -> dioxus_test::Result<()> {
///     let tester = render(MyComponent);
///     tester
///         .query(by_tooltip(eq("Correct tooltip")))
///         .input("Arbitrary text")
///         .await?;
///
///     tester
///         .query(by_testid("output"))
///         .expect(inner_html(eq("Arbitrary text")))
///         .await
/// }
/// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(inputs_text_by_tooltip()).unwrap();
/// ```
///
/// See [`by_name`] for more information on the matchers one can use with this query function.
pub fn by_tooltip(
    label: impl for<'a> Matcher<&'a str> + 'static,
) -> QueryByAriaProperties<'static> {
    QueryByAriaProperties {
        tooltip: Some(Rc::new(some(label))),
        hidden: Some(false),
        ..Default::default()
    }
}

type OptionStringSliceMatcher = dyn for<'a> Matcher<Option<&'a str>>;

/// A query matching elements based on their [ARIA](https://www.w3.org/TR/wai-aria-1.2/) properties.
#[derive(Clone, Default)]
pub struct QueryByAriaProperties<'parent> {
    role: Option<Role>,
    name: Option<Rc<OptionStringSliceMatcher>>,
    description: Option<Rc<OptionStringSliceMatcher>>,
    placeholder: Option<Rc<OptionStringSliceMatcher>>,
    tooltip: Option<Rc<OptionStringSliceMatcher>>,
    level: Option<Rc<dyn Matcher<usize>>>,
    hidden: Option<bool>,
    expanded: Option<bool>,
    disabled: Option<bool>,
    selected: Option<bool>,
    parent: Option<&'parent dyn Query>,
}

impl<'parent> QueryByAriaProperties<'parent> {
    /// Restricts this query to elements having an accessible name matched by the given matcher.
    ///
    /// See [W3C documentation](https://w3c.github.io/accname/#dfn-accessible-name) for information
    /// on the accessible name of an element.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut output = use_signal(|| "");
    ///     rsx! {
    ///         button {
    ///              onclick: move |_| {
    ///                  output.set("Wrong button clicked")
    ///              },
    ///              "aria-label": "Do not click me!",
    ///              "Do not click me!"
    ///         }
    ///         button {
    ///              onclick: move |_| {
    ///                  output.set("Right button clicked")
    ///              },
    ///              "aria-label": "Click me!",
    ///              "Click me!"
    ///         }
    ///         div {
    ///              "data-testid": "output",
    ///              {output}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn clicks_button_by_role_and_accessible_name() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).having_name(eq("Click me!")))
    ///         .click()
    ///         .await?;
    ///
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Right button clicked")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(clicks_button_by_role_and_accessible_name()).unwrap();
    /// ```
    ///
    /// See [`by_name`] for more information about the matchers one can use with this method.
    ///
    /// Hidden elements cannot be matched by name, since the accessible name of a hidden element is
    /// empty, as per the [W3C spec](https://www.w3.org/TR/accname-1.1/#step2A).
    pub fn having_name(self, name: impl for<'a> Matcher<&'a str> + 'static) -> Self {
        Self {
            name: Some(Rc::new(some(name))),
            ..self
        }
    }

    /// Restricts this query to elements having no accessible name as defined by the
    /// [W3C specification](https://w3c.github.io/accname/#dfn-accessible-name).
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         button {}
    ///         button {
    ///              "aria-label": "This button has an accessible name",
    ///              "This button has an accessible name"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn finds_button_with_no_accessible_name() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(by_role(Role::Button).having_no_name())
    ///         .expect(len(eq(1)))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(finds_button_with_no_accessible_name()).unwrap();
    /// ```
    pub fn having_no_name(self) -> Self {
        Self {
            name: Some(Rc::new(none())),
            ..self
        }
    }

    /// Restricts this query to elements having an accessible description matched by the given
    /// matcher.
    ///
    /// See [W3C documentation](https://w3c.github.io/aria/accname/#dfn-accessible-description) for
    /// information on the accessible description of an element.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut output = use_signal(|| "");
    ///     rsx! {
    ///         button {
    ///              onclick: move |_| {
    ///                  output.set("Wrong button clicked")
    ///              },
    ///              "aria-description": "Do not click!",
    ///              "Generic buton"
    ///         }
    ///         button {
    ///              onclick: move |_| {
    ///                  output.set("Right button clicked")
    ///              },
    ///              "aria-description": "Click me!",
    ///              "Generic button"
    ///         }
    ///         div {
    ///              "data-testid": "output",
    ///              {output}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn clicks_button_by_accessible_description() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).having_description(eq("Click me!")))
    ///         .click()
    ///         .await?;
    ///
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Right button clicked")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(clicks_button_by_accessible_description()).unwrap();
    /// ```
    ///
    /// See [`by_name`] for more information about the matchers one can use with this method.
    pub fn having_description(self, description: impl for<'a> Matcher<&'a str> + 'static) -> Self {
        Self {
            description: Some(Rc::new(some(description))),
            ..self
        }
    }

    /// Restricts this query to elements having no accessible description as defined by the
    /// [W3C specification](https://w3c.github.io/accname/#dfn-accessible-description).
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div {}
    ///         div {
    ///              "aria-description": "This div has an accessible description"
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn finds_container_with_no_accessible_description() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(by_role(Role::GenericContainer).having_no_description())
    ///         .expect(len(eq(1)))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(finds_container_with_no_accessible_description()).unwrap();
    /// ```
    pub fn having_no_description(self) -> Self {
        Self {
            description: Some(Rc::new(none())),
            ..self
        }
    }

    /// Restricts this query to elements having a placeholder matched by the given matcher.
    ///
    /// ```ignore
    /// # // Ignored until a released Blitz sets the placeholder on accessibility nodes.
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut output = use_signal(|| String::new());
    ///     rsx! {
    ///         input {
    ///              placeholder: "Incorrect placeholder",
    ///         }
    ///         input {
    ///              oninput: move |e| {
    ///                  output.set(e.value());
    ///              },
    ///              placeholder: "Correct placeholder",
    ///         }
    ///         div {
    ///              "data-testid": "output",
    ///              {output}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn inputs_text_into_input_with_placeholder() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::TextInput).having_placeholder(eq("Correct placeholder")))
    ///         .input("Arbitrary text")
    ///         .await?;
    ///
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Arbitrary text")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(inputs_text_into_input_with_placeholder()).unwrap();
    /// ```
    ///
    /// See [`by_name`] for more information about the matchers one can use with this method.
    pub fn having_placeholder(self, placeholder: impl for<'a> Matcher<&'a str> + 'static) -> Self {
        Self {
            placeholder: Some(Rc::new(some(placeholder))),
            ..self
        }
    }

    /// Restricts this query to elements having no placeholder.
    ///
    /// ```ignore
    /// # // Ignored until a released Blitz sets the placeholder on accessibility nodes.
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         input { placeholder: "This element has a placeholder" }
    ///         input {}
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn finds_input_with_no_placeholder() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(by_role(Role::TextInput).having_no_placeholder())
    ///         .expect(len(eq(1)))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(finds_input_with_no_placeholder()).unwrap();
    /// ```
    pub fn having_no_placeholder(self) -> Self {
        Self {
            placeholder: Some(Rc::new(none())),
            ..self
        }
    }

    /// Restricts this query to elements having a tooltip matched by the given matcher.
    ///
    /// The [tooltip](https://docs.rs/accesskit/latest/accesskit/struct.Node.html#method.tooltip) of
    /// an element is normally set from the global
    /// [`title` attribute](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Global_attributes/title).
    ///
    /// ```ignore
    /// # // Ignored until a released Blitz sets the tooltip (`title`) on accessibility nodes.
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     let mut output = use_signal(|| String::new());
    ///     rsx! {
    ///         input {
    ///              title: "Incorrect tooltip",
    ///         }
    ///         input {
    ///              oninput: move |e| {
    ///                  output.set(e.value());
    ///              },
    ///              title: "Correct tooltip",
    ///         }
    ///         div {
    ///              "data-testid": "output",
    ///              {output}
    ///         }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn inputs_text_into_input_with_tooltip() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::TextInput).having_tooltip(eq("Correct tooltip")))
    ///         .input("Arbitrary text")
    ///         .await?;
    ///
    ///     tester
    ///         .query(by_testid("output"))
    ///         .expect(inner_html(eq("Arbitrary text")))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(inputs_text_into_input_with_tooltip()).unwrap();
    /// ```
    ///
    /// See [`by_name`] for more information about the matchers one can use with this method.
    pub fn having_tooltip(self, tooltip: impl for<'a> Matcher<&'a str> + 'static) -> Self {
        Self {
            tooltip: Some(Rc::new(some(tooltip))),
            ..self
        }
    }

    /// Restricts this query to elements having no tooltip.
    ///
    /// ```ignore
    /// # // Ignored until a released Blitz sets the tooltip (`title`) on accessibility nodes.
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, by_testid, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         input { title: "This element has a tooltip" }
    ///         input {}
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// async fn finds_input_with_no_tooltip() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(by_role(Role::TextInput).having_no_tooltip())
    ///         .expect(len(eq(1)))
    ///         .await
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] dioxus_test::__private::tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(finds_input_with_no_tooltip()).unwrap();
    /// ```
    pub fn having_no_tooltip(self) -> Self {
        Self {
            tooltip: Some(Rc::new(none())),
            ..self
        }
    }

    /// Restricts this query to elements having an ARIA level matched by the given matcher.
    ///
    /// The level is one-based, as in the
    /// [`aria-level`](https://www.w3.org/TR/wai-aria-1.2/#aria-level) attribute, and is read from
    /// the level of the element's accessibility node. Elements which have no level never match.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         h1 { "Title" }
    ///         h2 { "Section" }
    ///         div { role: "heading", "aria-level": "3", "Subsection" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn finds_headings_by_exact_level() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Heading).having_level(eq(2)))
    ///         .expect(inner_html(eq("Section")))
    ///         .immediately()?;
    ///     tester
    ///         .query(by_role(Role::Heading).having_level(eq(3)))
    ///         .expect(inner_html(eq("Subsection")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] finds_headings_by_exact_level().unwrap();
    /// ```
    ///
    /// You can use the following matchers:
    ///
    /// - [`eq`][crate::matchers::eq] for exact equality,
    /// - [`gt`][crate::matchers::gt] for levels strictly greater than the given value,
    /// - [`ge`][crate::matchers::ge] for levels greater than or equal to the given value,
    /// - [`lt`][crate::matchers::lt] for levels strictly less than the given value,
    /// - [`le`][crate::matchers::le] for levels less than or equal to the given value,
    /// - [`in_range`][crate::matchers::in_range] for levels within a range, such as
    ///   `in_range(2..=4)`.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{in_range, le}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         h1 { "One" }
    ///         h2 { "Two" }
    ///         h3 { "Three" }
    ///         h4 { "Four" }
    ///         h5 { "Five" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn filters_headings_by_level_matchers() {
    ///     let tester = render(MyComponent);
    ///     assert_eq!(
    ///         tester.query_all(by_role(Role::Heading).having_level(in_range(2..=4))).immediately().len(),
    ///         3
    ///     );
    ///     assert_eq!(
    ///         tester.query_all(by_role(Role::Heading).having_level(le(2))).immediately().len(),
    ///         2
    ///     );
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] filters_headings_by_level_matchers();
    /// ```
    pub fn having_level(self, level: impl Matcher<usize> + 'static) -> Self {
        Self {
            level: Some(Rc::new(level)),
            ..self
        }
    }

    /// Restricts this query to elements which are hidden from assistive technology by having the
    /// attribute `aria-hidden="true"`.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         button { "Visible button" }
    ///         button { "aria-hidden": "true", "Hidden button" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn finds_only_hidden_button() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).only_hidden())
    ///         .expect(inner_html(eq("Hidden button")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] finds_only_hidden_button().unwrap();
    /// ```
    ///
    /// An element with `aria-hidden="false"` is not hidden. Elements hidden through CSS, such as
    /// with `display: none` or `visibility: hidden`, are not part of the accessibility tree at all,
    /// so no query by role matches them, whatever value is given here.
    ///
    /// Child elements of an element with `aria-hidden="true"` are also hidden.
    pub fn only_hidden(self) -> Self {
        Self {
            hidden: Some(true),
            ..self
        }
    }

    /// Includes in this query elements which are hidden from assistive technology by having the
    /// attribute `aria-hidden="true"`.
    ///
    /// Both hidden and non-hidden elements are matched.
    ///
    /// See the [W3C documentation](https://www.w3.org/TR/wai-aria-1.2/#aria-hidden) for details on
    /// the attribute.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         button { "Visible button" }
    ///         button { "aria-hidden": "true", "Hidden button" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn includes_hidden_buttons_in_query() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query_all(by_role(Role::Button).include_hidden())
    ///         .expect(len(eq(2)))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] includes_hidden_buttons_in_query().unwrap();
    /// ```
    ///
    /// An element with `aria-hidden="false"` is not hidden. Elements hidden through CSS, such as
    /// with `display: none` or `visibility: hidden`, are not part of the accessibility tree at all,
    /// so no query by role matches them, whatever value is given here.
    ///
    /// Hidden elements cannot be matched by name, since the accessible name of a hidden element is
    /// empty, as per the [W3C spec](https://www.w3.org/TR/accname-1.1/#step2A).
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html, len}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         // This element has an empty accessible name
    ///         button { "aria-hidden": "true", "Hidden button" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn hidden_button_has_no_accessible_name() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).having_name(eq("Hidden button")).include_hidden())
    ///         .expect_no_matching_element()
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] hidden_button_has_no_accessible_name().unwrap();
    /// ```
    ///
    /// Child elements of an element with `aria-hidden="true"` are also hidden.
    pub fn include_hidden(self) -> Self {
        Self {
            hidden: None,
            ..self
        }
    }

    /// Restricts this query to elements which are expanded or collapsed, as given by the
    /// attribute `aria-expanded`.
    ///
    /// With `expanded(true)`, the query only matches elements with `aria-expanded="true"`. With
    /// `expanded(false)`, it only matches elements with `aria-expanded="false"`. By default, a
    /// query matches elements regardless of this attribute. See the
    /// [W3C documentation](https://www.w3.org/TR/wai-aria-1.2/#aria-expanded) for details on the
    /// attribute.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         button { "aria-expanded": "false", "Collapsed button" }
    ///         button { "aria-expanded": "true", "Expanded button" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn finds_buttons_by_expanded_state() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).expanded(true))
    ///         .expect(inner_html(eq("Expanded button")))
    ///         .immediately()?;
    ///     tester
    ///         .query(by_role(Role::Button).expanded(false))
    ///         .expect(inner_html(eq("Collapsed button")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] finds_buttons_by_expanded_state().unwrap();
    /// ```
    ///
    /// An element without an `aria-expanded` attribute is neither expanded nor collapsed, so it
    /// is matched by neither `expanded(true)` nor `expanded(false)`.
    pub fn expanded(self, expanded: bool) -> Self {
        Self {
            expanded: Some(expanded),
            ..self
        }
    }

    /// Restricts this query to elements which are, or are not, disabled, as given by the
    /// attribute `aria-disabled`.
    ///
    /// With `disabled(true)`, the query only matches elements with `aria-disabled="true"`. With
    /// `disabled(false)`, it only matches elements which are _not_ disabled, including those
    /// without an `aria-disabled` attribute. By default, a query matches elements regardless of
    /// whether they are disabled. See the
    /// [W3C documentation](https://www.w3.org/TR/wai-aria-1.2/#aria-disabled) for details on the
    /// attribute.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         button { "Enabled button" }
    ///         button { "aria-disabled": "true", "Disabled button" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn finds_buttons_by_disabled_state() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Button).disabled(true))
    ///         .expect(inner_html(eq("Disabled button")))
    ///         .immediately()?;
    ///     tester
    ///         .query(by_role(Role::Button).disabled(false))
    ///         .expect(inner_html(eq("Enabled button")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] finds_buttons_by_disabled_state().unwrap();
    /// ```
    pub fn disabled(self, disabled: bool) -> Self {
        Self {
            disabled: Some(disabled),
            ..self
        }
    }

    /// Restricts this query to elements which are selected or not selected, as given by the
    /// attribute `aria-selected`.
    ///
    /// With `selected(true)`, the query only matches elements with `aria-selected="true"`. With
    /// `selected(false)`, it only matches elements with `aria-selected="false"`. By default, a
    /// query matches elements regardless of this attribute. See the
    /// [W3C documentation](https://www.w3.org/TR/wai-aria-1.2/#aria-selected) for details on the
    /// attribute.
    ///
    /// ```
    /// use dioxus::prelude::*;
    /// use dioxus_test::{Role, by_role, matchers::{eq, inner_html}, render};
    ///
    /// #[component]
    /// fn MyComponent() -> Element {
    ///     rsx! {
    ///         div { role: "tab", "aria-selected": "false", "Unselected tab" }
    ///         div { role: "tab", "aria-selected": "true", "Selected tab" }
    ///     }
    /// }
    ///
    /// # #[cfg_attr(target_arch = "wasm32", dioxus_test::test)]
    /// # /* Make sure this also compiles as a doctest.
    /// #[dioxus_test::test]
    /// # */
    /// fn finds_tabs_by_selected_state() -> dioxus_test::Result<()> {
    ///     let tester = render(MyComponent);
    ///     tester
    ///         .query(by_role(Role::Tab).selected(true))
    ///         .expect(inner_html(eq("Selected tab")))
    ///         .immediately()?;
    ///     tester
    ///         .query(by_role(Role::Tab).selected(false))
    ///         .expect(inner_html(eq("Unselected tab")))
    ///         .immediately()
    /// }
    /// # #[cfg(not(target_arch = "wasm32"))] finds_tabs_by_selected_state().unwrap();
    /// ```
    ///
    /// An element without an `aria-selected` attribute is neither selected nor unselected, so it
    /// is matched by neither `selected(true)` nor `selected(false)`.
    pub fn selected(self, selected: bool) -> Self {
        Self {
            selected: Some(selected),
            ..self
        }
    }
}

impl<'parent> Query for QueryByAriaProperties<'parent> {
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle> {
        let aria_tree = document
            .aria_tree()
            .unwrap_or_else(|error| panic!("{error}"));
        let starting_node_id = aria_tree.id_of(&self.get_starting_node_id(document)?)?;
        self.find_first_element_starting_at(starting_node_id, &aria_tree, false)
    }

    fn get_all_elements(&self, document: &dyn Backend) -> Vec<NodeHandle> {
        let aria_tree = document
            .aria_tree()
            .unwrap_or_else(|error| panic!("{error}"));
        let Some(starting_node_id) = self
            .get_starting_node_id(document)
            .and_then(|handle| aria_tree.id_of(&handle))
        else {
            return vec![];
        };
        self.find_all_elements_starting_at(starting_node_id, &aria_tree, false)
    }

    fn render_parent_dom(&self, document: &dyn Backend) -> String {
        render_parent_dom(self.parent, document)
    }

    fn describe_failure(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.parent
            && parent.get_first_element(document).is_none()
        {
            parent.describe_failure(document)
        } else {
            TesterError::NoSuchElementWithAriaProperties(
                self.describe_self(),
                self.render_parent_dom(document),
            )
        }
    }

    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError {
        if let Some(parent) = self.parent
            && parent.get_first_element(document).is_none()
        {
            parent.describe_unexpected_element(document)
        } else {
            TesterError::UnexpectedElementWithAriaProperties(
                self.describe_self(),
                self.render_parent_dom(document),
            )
        }
    }
}

impl<'parent> QueryByAriaProperties<'parent> {
    fn get_starting_node_id(&self, document: &dyn Backend) -> Option<NodeHandle> {
        if let Some(parent) = &self.parent {
            parent.get_first_element(document)
        } else {
            Some(document.root())
        }
    }

    fn find_first_element_starting_at(
        &self,
        node_id: accesskit::NodeId,
        aria_tree: &AriaTree,
        ancestor_hidden: bool,
    ) -> Option<NodeHandle> {
        let node = aria_tree.get_node(node_id)?;
        if self.element_matches(node, node.is_hidden() || ancestor_hidden) {
            Some(aria_tree.handle_of(node_id))
        } else {
            node.children().iter().find_map(|child_id| {
                self.find_first_element_starting_at(
                    *child_id,
                    aria_tree,
                    ancestor_hidden || node.is_hidden(),
                )
            })
        }
    }

    fn find_all_elements_starting_at(
        &self,
        node_id: accesskit::NodeId,
        aria_tree: &AriaTree,
        ancestor_hidden: bool,
    ) -> Vec<NodeHandle> {
        let Some(node) = aria_tree.get_node(node_id) else {
            return vec![];
        };
        let mut result: Vec<_> = node
            .children()
            .iter()
            .flat_map(|child_id| {
                self.find_all_elements_starting_at(
                    *child_id,
                    aria_tree,
                    ancestor_hidden || node.is_hidden(),
                )
            })
            .collect();
        if self.element_matches(node, node.is_hidden() || ancestor_hidden) {
            result.push(aria_tree.handle_of(node_id))
        }
        result
    }

    fn element_matches(&self, node: &accesskit::Node, is_hidden: bool) -> bool {
        self.role.is_none_or(|role| role == node.role())
            && self.name.as_ref().is_none_or(|name| {
                name.matches(&if is_hidden { None } else { node.label() })
                    .is_match()
            })
            && self
                .description
                .as_ref()
                .is_none_or(|description| description.matches(&node.description()).is_match())
            && self
                .placeholder
                .as_ref()
                .is_none_or(|placeholder| placeholder.matches(&node.placeholder()).is_match())
            && self
                .tooltip
                .as_ref()
                .is_none_or(|tooltip| tooltip.matches(&node.tooltip()).is_match())
            && self.level.as_ref().is_none_or(|level| {
                // accesskit levels are zero-based, while ARIA levels are one-based.
                // See https://docs.rs/accesskit/latest/accesskit/struct.Node.html#method.level
                node.level()
                    .is_some_and(|actual| level.matches(&(actual + 1)).is_match())
            })
            && self.hidden.is_none_or(|hidden| is_hidden == hidden)
            && self
                .expanded
                .is_none_or(|expanded| node.is_expanded() == Some(expanded))
            && self
                .disabled
                .is_none_or(|disabled| node.is_disabled() == disabled)
            && self
                .selected
                .is_none_or(|selected| node.is_selected() == Some(selected))
    }

    fn describe_self(&self) -> String {
        let mut components = Vec::new();
        if let Some(role) = self.role {
            components.push(format!(r#"role="{role:?}""#));
        }
        if let Some(name) = &self.name {
            components.push(format!("name {}", name.describe(MatcherResult::Match)));
        }
        if let Some(description) = &self.description {
            components.push(format!(
                "description {}",
                description.describe(MatcherResult::Match)
            ));
        }
        if let Some(placeholder) = &self.placeholder {
            components.push(format!(
                "placeholder {}",
                placeholder.describe(MatcherResult::Match)
            ));
        }
        if let Some(tooltip) = &self.tooltip {
            components.push(format!(
                "tooltip {}",
                tooltip.describe(MatcherResult::Match)
            ));
        }
        if let Some(level) = &self.level {
            components.push(format!("level {}", level.describe(MatcherResult::Match)));
        }
        match self.hidden {
            Some(true) => components.push("only hidden".to_string()),
            Some(false) => {}
            None => components.push("including hidden".to_string()),
        }
        match self.expanded {
            Some(true) => components.push("expanded".to_string()),
            Some(false) => components.push("collapsed".to_string()),
            None => {}
        }
        match self.disabled {
            Some(true) => components.push("disabled".to_string()),
            Some(false) => components.push("not disabled".to_string()),
            None => {}
        }
        match self.selected {
            Some(true) => components.push("selected".to_string()),
            Some(false) => components.push("unselected".to_string()),
            None => {}
        }
        components.join(", ")
    }
}

impl<'parent> ParentableQuery for QueryByAriaProperties<'parent> {
    fn with_parent(self, parent: &dyn Query) -> impl ParentableQuery + Clone {
        QueryByAriaProperties {
            parent: Some(parent),
            ..self
        }
    }
}

impl<'parent> std::fmt::Display for QueryByAriaProperties<'parent> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.describe_self())
    }
}

impl<'parent> IntoQuery for QueryByAriaProperties<'parent> {
    type Query = Self;

    fn into_query(self) -> Self::Query {
        self
    }
}

#[derive(Clone)]
#[doc(hidden)]
pub struct NthElementQuery<Q: Clone> {
    full_query: Q,
    n: usize,
}

impl<Q: Clone> NthElementQuery<Q> {
    pub(crate) fn new(full_query: Q, n: usize) -> Self {
        Self { full_query, n }
    }
}

impl<Q: Query + Clone + std::fmt::Display> Query for NthElementQuery<Q> {
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle> {
        self.full_query
            .get_all_elements(document)
            .get(self.n)
            .cloned()
    }

    fn get_all_elements(&self, _: &dyn Backend) -> Vec<NodeHandle> {
        unimplemented!("This query type is only for single-element queries")
    }

    fn describe_failure(&self, document: &dyn Backend) -> TesterError {
        let found = self.full_query.get_all_elements(document).len();
        if found <= self.n {
            TesterError::NotEnoughMatchingElements(
                self.to_string(),
                found,
                self.render_parent_dom(document),
            )
        } else {
            self.full_query.describe_failure(document)
        }
    }

    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError {
        let found = self.full_query.get_all_elements(document).len();
        if found > self.n {
            TesterError::TooManyMatchingElements(
                format!(
                    "{}; asserted element #{} does not exist",
                    self.full_query, self.n
                ),
                found,
                self.render_parent_dom(document),
            )
        } else {
            self.full_query.describe_unexpected_element(document)
        }
    }

    fn render_parent_dom(&self, document: &dyn Backend) -> String {
        self.full_query.render_parent_dom(document)
    }
}

impl<Q: std::fmt::Display + Clone> std::fmt::Display for NthElementQuery<Q> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}; requested element #{}", self.full_query, self.n)
    }
}

#[derive(Clone)]
#[doc(hidden)]
pub struct LastElementQuery<Q: Clone> {
    full_query: Q,
}

impl<Q: Clone> LastElementQuery<Q> {
    pub(crate) fn new(full_query: Q) -> Self {
        Self { full_query }
    }
}

impl<Q: Query + Clone + std::fmt::Display> Query for LastElementQuery<Q> {
    fn get_first_element(&self, document: &dyn Backend) -> Option<NodeHandle> {
        self.full_query.get_all_elements(document).last().cloned()
    }

    fn get_all_elements(&self, _: &dyn Backend) -> Vec<NodeHandle> {
        unimplemented!("This query type is only for single-element queries")
    }

    fn describe_failure(&self, document: &dyn Backend) -> TesterError {
        self.full_query.describe_failure(document)
    }

    fn describe_unexpected_element(&self, document: &dyn Backend) -> TesterError {
        self.full_query.describe_unexpected_element(document)
    }

    fn render_parent_dom(&self, document: &dyn Backend) -> String {
        self.full_query.render_parent_dom(document)
    }
}

impl<Q: std::fmt::Display + Clone> std::fmt::Display for LastElementQuery<Q> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (last element)", self.full_query)
    }
}

#[cfg(test)]
mod tests {
    use super::by_role;
    use crate::{by_name, matchers::inner_html, render};
    use accesskit::Role;
    use dioxus::prelude::*;
    use test_that::prelude::*;

    #[dioxus_test::test]
    fn by_role_display_format_contains_name() -> TestResult<()> {
        let query = by_role(Role::Button).having_name(eq("A button"));

        verify_that!(format!("{query}"), contains_substring("A button"))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_description() -> TestResult<()> {
        let query = by_role(Role::Button).having_description(eq("A button"));

        verify_that!(format!("{query}"), contains_substring("A button"))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_name() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).having_name(eq("A button")))
            .immediately();

        verify_that!(result, err(displays_as(contains_substring("A button"))))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_description() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).having_description(eq("A button")))
            .immediately();

        verify_that!(result, err(displays_as(contains_substring("A button"))))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_placeholder() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::TextInput).having_placeholder(eq("Some placeholder")))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring("Some placeholder")))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_tooltip() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::TextInput).having_tooltip(eq("Some tooltip")))
            .immediately();

        verify_that!(result, err(displays_as(contains_substring("Some tooltip"))))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_level() -> TestResult<()> {
        let query = by_role(Role::Heading).having_level(eq(3));

        verify_that!(
            format!("{query}"),
            eq(r#"role="Heading", level is equal to 3"#)
        )
    }

    #[dioxus_test::test]
    fn having_name_with_empty_string_does_not_match_unnamed_element() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button {}
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_name(eq("")))
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_name_with_only_hidden_matches_no_elements() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-hidden": true, "A button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Button)
                    .only_hidden()
                    .having_name(eq("A button")),
            )
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_no_name_does_not_match_named_element() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-label": "A button", "A button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_no_name())
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_name_gets_name_from_aria_label() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-label": "A button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).having_name(eq("A button")))
            .expect(len(eq(1)))
            .immediately()
    }

    #[dioxus_test::test]
    #[ignore = "requires Blitz support for describing elements via aria-describedby (not in 0.3.0-beta.6)"]
    fn having_description_gets_description_from_aria_describedby_target() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-describedby": "description", "A button" }
                span { id: "description", "A description" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).having_description(eq("A description")))
            .expect(len(eq(1)))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_description_gets_description_from_aria_description() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-description": "A description", "A button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).having_description(eq("A description")))
            .expect(len(eq(1)))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_description_selects_element_by_its_own_description() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-description": "Wrong description", "First button" }
                button { "aria-description": "Right description", "Second button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_description(eq("Right description")))
            .expect(inner_html(eq("Second button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_description_with_empty_string_does_not_match_undescribed_element() -> crate::Result<()>
    {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "A button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_description(eq("")))
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_no_description_matches_undescribed_element() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Undescribed button" }
                button { "aria-description": "A description", "Described button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).having_no_description())
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Button).having_no_description())
            .expect(inner_html(eq("Undescribed button")))
            .immediately()
    }

    #[dioxus_test::test]
    #[ignore = "requires Blitz support for describing elements via aria-describedby (not in 0.3.0-beta.6)"]
    fn having_no_description_does_not_match_element_described_by_aria_describedby()
    -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-describedby": "description", "A button" }
                span { id: "description", "A description" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_no_description())
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_description_combines_with_name() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-label": "First button", "aria-description": "Shared description", "First button" }
                button { "aria-label": "Second button", "aria-description": "Shared description", "Second button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Button)
                    .having_name(eq("Second button"))
                    .having_description(eq("Shared description")),
            )
            .expect(inner_html(eq("Second button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_level() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Heading).having_level(eq(3)))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Heading", level is equal to 3"#
            )))
        )
    }

    #[dioxus_test::test]
    fn having_level_matches_heading_by_tag() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                h1 { "One" }
                h2 { "Two" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Heading).having_level(eq(2)))
            .expect(inner_html(eq("Two")))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_level_matches_explicit_aria_level_over_tag() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                h1 { "aria-level": "4", "One" }
                h2 { "Two" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Heading).having_level(eq(4)))
            .expect(inner_html(eq("One")))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_level_does_not_match_element_without_level() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Click" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).having_level(ge(0)))
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_level_combines_with_name() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                h1 { "aria-label": "First Title", "First Title" }
                h2 { "aria-label": "Second Title", "Second Title" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Heading)
                    .having_name(contains_substring("Title"))
                    .having_level(eq(2)),
            )
            .expect(inner_html(eq("Second Title")))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_only_hidden() -> TestResult<()> {
        let query = by_role(Role::Button).only_hidden();

        verify_that!(format!("{query}"), eq(r#"role="Button", only hidden"#))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_include_hidden() -> TestResult<()> {
        let query = by_role(Role::Button).include_hidden();

        verify_that!(format!("{query}"), eq(r#"role="Button", including hidden"#))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_only_hidden() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).only_hidden())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", only hidden"#
            )))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_including_hidden() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).include_hidden())
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", including hidden"#
            )))
        )
    }

    #[dioxus_test::test]
    fn by_role_matches_only_element_with_aria_hidden_true_when_only_hidden_called()
    -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
                button { "aria-hidden": "false", "Not hidden button" }
                button { "aria-hidden": "true", "Hidden button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).only_hidden())
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Button).only_hidden())
            .expect(inner_html(eq("Hidden button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_matches_hidden_and_non_hidden_elements_when_include_hidden_called()
    -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
                button { "aria-hidden": "false", "Not hidden button" }
                button { "aria-hidden": "true", "Hidden button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).include_hidden())
            .expect(len(eq(3)))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_does_not_match_descendant_of_element_with_aria_hidden_true_by_default()
    -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
                div {
                    "aria-hidden": "true",
                    button { "Button inside hidden element" }
                }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button))
            .expect(len(eq(1)))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_matches_descendant_of_element_with_aria_hidden_true_when_only_hidden_called()
    -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
                div {
                    "aria-hidden": "true",
                    button { "Button inside hidden element" }
                }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).only_hidden())
            .expect(inner_html(eq("Button inside hidden element")))
            .immediately()
    }

    #[dioxus_test::test]
    fn hidden_elements_have_no_accessible_name_whatever_its_source() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Visible button" }
                button { "aria-hidden": "true", "Hidden by own attribute" }
                button { "aria-hidden": "true", "aria-label": "Hidden with aria-label", "x" }
                div {
                    "aria-hidden": "true",
                    button { "Hidden by ancestor" }
                }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).only_hidden().having_no_name())
            .expect(len(eq(3)))
            .immediately()
    }

    #[dioxus_test::test]
    fn having_name_does_not_match_hidden_element_with_aria_label() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-hidden": "true", "aria-label": "Hidden with aria-label", "x" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Button)
                    .having_name(eq("Hidden with aria-label"))
                    .include_hidden(),
            )
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn having_name_does_not_match_element_hidden_by_ancestor() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div {
                    "aria-hidden": "true",
                    button { "Hidden by ancestor" }
                }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Button)
                    .having_name(eq("Hidden by ancestor"))
                    .include_hidden(),
            )
            .expect_no_matching_element()
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_expanded_true() -> TestResult<()> {
        let query = by_role(Role::Button).expanded(true);

        verify_that!(format!("{query}"), eq(r#"role="Button", expanded"#))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_expanded_false() -> TestResult<()> {
        let query = by_role(Role::Button).expanded(false);

        verify_that!(format!("{query}"), eq(r#"role="Button", collapsed"#))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_expanded_true() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-expanded": "false", "Collapsed button" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).expanded(true))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", expanded"#
            )))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_expanded_false() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-expanded": "true", "Expanded button" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).expanded(false))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", collapsed"#
            )))
        )
    }

    #[dioxus_test::test]
    fn expanded_true_matches_only_element_with_aria_expanded_true() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-expanded": "false", "Collapsed button" }
                button { "aria-expanded": "true", "Expanded button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).expanded(true))
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Button).expanded(true))
            .expect(inner_html(eq("Expanded button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn expanded_false_matches_only_element_with_aria_expanded_false() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-expanded": "false", "Collapsed button" }
                button { "aria-expanded": "true", "Expanded button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).expanded(false))
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Button).expanded(false))
            .expect(inner_html(eq("Collapsed button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_matches_regardless_of_expanded_by_default() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-expanded": "false", "Collapsed button" }
                button { "aria-expanded": "true", "Expanded button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button))
            .expect(len(eq(3)))
            .immediately()
    }

    #[dioxus_test::test]
    fn expanded_combines_with_only_hidden() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-expanded": "true", "aria-hidden": "true", "Hidden button" }
                button { "aria-expanded": "true", "Visible button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(by_role(Role::Button).expanded(true).only_hidden())
            .expect(inner_html(eq("Hidden button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_disabled_true() -> TestResult<()> {
        let query = by_role(Role::Button).disabled(true);

        verify_that!(format!("{query}"), eq(r#"role="Button", disabled"#))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_disabled_false() -> TestResult<()> {
        let query = by_role(Role::Button).disabled(false);

        verify_that!(format!("{query}"), eq(r#"role="Button", not disabled"#))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_disabled_true() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "Enabled button" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).disabled(true))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", disabled"#
            )))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_disabled_false() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-disabled": "true", "Disabled button" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Button).disabled(false))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Button", not disabled"#
            )))
        )
    }

    #[dioxus_test::test]
    fn disabled_true_matches_only_element_with_aria_disabled_true() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-disabled": "false", "Enabled button" }
                button { "aria-disabled": "true", "Disabled button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).disabled(true))
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Button).disabled(true))
            .expect(inner_html(eq("Disabled button")))
            .immediately()
    }

    #[dioxus_test::test]
    fn disabled_false_matches_elements_without_aria_disabled_true() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-disabled": "false", "Enabled button" }
                button { "aria-disabled": "true", "Disabled button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button).disabled(false))
            .expect(len(eq(2)))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_matches_regardless_of_disabled_by_default() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "No attribute button" }
                button { "aria-disabled": "false", "Enabled button" }
                button { "aria-disabled": "true", "Disabled button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Button))
            .expect(len(eq(3)))
            .immediately()
    }

    #[dioxus_test::test]
    fn disabled_combines_with_name() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button { "aria-label": "First button", "aria-disabled": "true", "First button" }
                button { "aria-label": "Second button", "aria-disabled": "true", "Second button" }
                button { "aria-label": "Second button", "Second button" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(
                by_role(Role::Button)
                    .having_name(eq("Second button"))
                    .disabled(true),
            )
            .expect(len(eq(1)))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_selected_true() -> TestResult<()> {
        let query = by_role(Role::Tab).selected(true);

        verify_that!(format!("{query}"), eq(r#"role="Tab", selected"#))
    }

    #[dioxus_test::test]
    fn by_role_display_format_contains_selected_false() -> TestResult<()> {
        let query = by_role(Role::Tab).selected(false);

        verify_that!(format!("{query}"), eq(r#"role="Tab", unselected"#))
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_selected_true() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "aria-selected": "false", "Unselected tab" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Tab).selected(true))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Tab", selected"#
            )))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_role_includes_selected_false() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "aria-selected": "true", "Selected tab" }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_role(Role::Tab).selected(false))
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with role="Tab", unselected"#
            )))
        )
    }

    #[dioxus_test::test]
    fn selected_true_matches_only_element_with_aria_selected_true() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "No attribute tab" }
                div { role: "tab", "aria-selected": "false", "Unselected tab" }
                div { role: "tab", "aria-selected": "true", "Selected tab" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Tab).selected(true))
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Tab).selected(true))
            .expect(inner_html(eq("Selected tab")))
            .immediately()
    }

    #[dioxus_test::test]
    fn selected_false_matches_only_element_with_aria_selected_false() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "No attribute tab" }
                div { role: "tab", "aria-selected": "false", "Unselected tab" }
                div { role: "tab", "aria-selected": "true", "Selected tab" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Tab).selected(false))
            .expect(len(eq(1)))
            .immediately()?;
        tester
            .query(by_role(Role::Tab).selected(false))
            .expect(inner_html(eq("Unselected tab")))
            .immediately()
    }

    #[dioxus_test::test]
    fn by_role_matches_regardless_of_selected_by_default() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "No attribute tab" }
                div { role: "tab", "aria-selected": "false", "Unselected tab" }
                div { role: "tab", "aria-selected": "true", "Selected tab" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query_all(by_role(Role::Tab))
            .expect(len(eq(3)))
            .immediately()
    }

    #[dioxus_test::test]
    fn selected_combines_with_name() -> crate::Result<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                div { role: "tab", "aria-label": "First tab", "aria-selected": "true", "First tab" }
                div { role: "tab", "aria-label": "Second tab", "aria-selected": "true", "Second tab" }
                div { role: "tab", "aria-label": "Second tab (not selected)", "aria-selected": "false", "Second tab (not selected)" }
            }
        }
        let tester = render(TestComponent);

        tester
            .query(
                by_role(Role::Tab)
                    .having_name(contains_substring("Second tab"))
                    .selected(true),
            )
            .expect(inner_html(eq("Second tab")))
            .immediately()
    }

    #[dioxus_test::test]
    fn failure_message_for_query_by_name_includes_just_name() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {}
        }
        let tester = render(TestComponent);

        let result = tester.query(by_name(eq("A button"))).immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"No such element with name has a value which is equal to "A button""#
            )))
        )
    }

    #[dioxus_test::test]
    fn failure_message_for_unexpected_element_query_by_name_includes_just_name() -> TestResult<()> {
        #[component]
        fn TestComponent() -> Element {
            rsx! {
                button {
                    "aria-label": "A button",
                    "A button"
                }
            }
        }
        let tester = render(TestComponent);

        let result = tester
            .query(by_name(eq("A button")))
            .expect_no_matching_element()
            .immediately();

        verify_that!(
            result,
            err(displays_as(contains_substring(
                r#"Unexpected element with name has a value which is equal to "A button""#
            )))
        )
    }

    #[dioxus_test::test]
    fn by_name_display_format_contains_name() -> TestResult<()> {
        let query = by_name(eq("A button"));

        verify_that!(
            format!("{query}"),
            contains_substring(r#"is equal to "A button""#)
        )
    }
}
