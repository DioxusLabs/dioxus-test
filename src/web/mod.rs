//! The backend which runs a Dioxus app in the page of a browser. It is the default on
//! `wasm32-unknown-unknown`.

mod accessibility;
mod backend;
mod document;
mod driver;
mod events;

use crate::backend::NodeHandle;
use wasm_bindgen::JsCast;
use web_sys::Element;

pub use backend::WebBackend;

/// A DOM node behind a handle. Keeping elements and other nodes in one type makes handles for the
/// same browser node equal regardless of which query produced them.
#[derive(Clone, Debug)]
pub(super) enum WebNode {
    Element(Element),
    Node(web_sys::Node),
}

impl WebNode {
    pub(super) fn element(&self) -> Option<&Element> {
        match self {
            Self::Element(element) => Some(element),
            Self::Node(_) => None,
        }
    }

    fn as_node(&self) -> &web_sys::Node {
        match self {
            Self::Element(element) => element.as_ref(),
            Self::Node(node) => node,
        }
    }

    pub(super) fn outer_html(&self) -> String {
        match self {
            Self::Element(element) => element.outer_html(),
            Self::Node(node) => web_sys::XmlSerializer::new()
                .ok()
                .and_then(|serializer| serializer.serialize_to_string(node).ok())
                .or_else(|| node.text_content())
                .unwrap_or_default(),
        }
    }

    pub(super) fn inner_html(&self) -> String {
        match self {
            Self::Element(element) => element.inner_html(),
            Self::Node(_) => String::new(),
        }
    }

    pub(super) fn attribute(&self, name: &str) -> Option<String> {
        let element = self.element()?;
        if name == "selected"
            && let Some(option) = element.dyn_ref::<web_sys::HtmlOptionElement>()
        {
            // Dioxus's web interpreter implements `selected` as a live property, while Blitz
            // exposes it as an attribute. Present the same logical state to backend-neutral tests.
            return option.selected().then(|| "true".to_string());
        }
        element.get_attribute(name)
    }
}

impl PartialEq for WebNode {
    fn eq(&self, other: &Self) -> bool {
        self.as_node().is_same_node(Some(other.as_node()))
    }
}

impl Eq for WebNode {}

pub(super) fn element_handle(element: Element) -> NodeHandle {
    NodeHandle::new(WebNode::Element(element))
}

pub(super) fn node_handle(node: web_sys::Node) -> NodeHandle {
    match node.dyn_into::<Element>() {
        Ok(element) => element_handle(element),
        Err(node) => NodeHandle::new(WebNode::Node(node)),
    }
}
