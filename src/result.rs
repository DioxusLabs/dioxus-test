use test_that::description::Description;

pub type Result<T> = std::result::Result<T, TesterError>;

/// An error during resolution of a DOM element or making an assertion.
///
/// This normally indicates that the test should fail.
#[derive(Clone)]
pub enum TesterError {
    /// The given CSS selector had invalid syntax.
    InvalidCssSelector(String),

    /// No element with the test ID, as given by the HTML attribute `data-testid`, was found in the
    /// DOM.
    NoSuchElementWithTestId(String, String),

    /// An element with the test ID, as given by the HTML attribute `data-testid`, was found in the
    /// DOM even though none was expected.
    UnexpectedElementWithTestId(String, String),

    /// No element with the given ARIA properties was found in the DOM.
    NoSuchElementWithAriaProperties(String, String),

    /// An element with the given ARIA properties was found in the DOM even though none was expected.
    UnexpectedElementWithAriaProperties(String, String),

    /// No element matching the given CSS selector was found in the DOM.
    NoSuchElementWithCssSelector(String, String),

    /// An element has the given CSS selector even though none was expected.
    UnexpectedElementWithCssSelector(String, String),

    /// An nth query was made with a value of n larger than the total number of matching elements.
    NotEnoughMatchingElements(String, usize, String),

    /// An nth query was made with a value of n smaller than the total number of matching elements,
    /// but it was not expected that an element should match.
    TooManyMatchingElements(String, usize, String),

    /// Attempt to interact (e.g., click) with a non-interactive element.
    InteractionWithNonInteractiveElement(String, String),

    /// The backend running the test does not support the requested operation.
    Unsupported(&'static str),

    /// An assertion on a test element failed
    AssertionFailure {
        query: String,
        actual_outer_html: String,
        matcher_description: String,
        failure_explanation: String,
    },
}

impl std::fmt::Display for TesterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TesterError::InvalidCssSelector(selector) => {
                write!(f, "Invalid CSS selector {selector}")
            }
            TesterError::NoSuchElementWithTestId(id, dom) => {
                write!(f, "No such element with test ID `{id}`\nDOM is:\n{dom}")
            }
            TesterError::UnexpectedElementWithTestId(id, dom) => {
                write!(f, "Unexpected element with test ID `{id}`\nDOM is:\n{dom}")
            }
            TesterError::NoSuchElementWithAriaProperties(properties, dom) => {
                write!(f, "No such element with {properties}\nDOM is:\n{dom}")
            }
            TesterError::UnexpectedElementWithAriaProperties(properties, dom) => {
                write!(f, "Unexpected element with {properties}\nDOM is:\n{dom}")
            }
            TesterError::NoSuchElementWithCssSelector(selector, dom) => {
                write!(
                    f,
                    "No such element with CSS selector `{selector}`\nDOM is:\n{dom}"
                )
            }
            TesterError::UnexpectedElementWithCssSelector(selector, dom) => {
                write!(
                    f,
                    "Unexpected element with CSS selector `{selector}`\nDOM is:\n{dom}"
                )
            }
            TesterError::NotEnoughMatchingElements(query, found, dom) => {
                write!(
                    f,
                    "Not enough elements matching {query}, found {found}\nDOM is:\n{dom}"
                )
            }
            TesterError::TooManyMatchingElements(query, found, dom) => {
                write!(
                    f,
                    "Unexpected element matching {query}, found {found}\nDOM is:\n{dom}"
                )
            }
            TesterError::InteractionWithNonInteractiveElement(event, rendered) => {
                let description = Description::new()
                    .text(format!(
                        "Attempted to send `{event}` event to noninteractive element:"
                    ))
                    .nested(Description::new().text(rendered.clone()));
                write!(f, "{description}")
            }
            TesterError::Unsupported(what) => {
                write!(f, "Not supported by this backend: {what}")
            }
            TesterError::AssertionFailure {
                query,
                actual_outer_html,
                matcher_description,
                failure_explanation,
            } => {
                write!(
                    f,
                    "Element: {query}\nExpected: {matcher_description}\nBut was:\n{actual_outer_html}\n{failure_explanation}"
                )
            }
        }
    }
}

impl std::fmt::Debug for TesterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self, f)
    }
}

impl std::error::Error for TesterError {}
