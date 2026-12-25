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

    pub(super) fn inner_html(&self) -> String {
        match self {
            Self::Element(element) => element.inner_html(),
            Self::Node(_) => String::new(),
        }
    }

    /// Serializes this node using the same human-readable layout as Blitz's
    /// `outer_html_pretty`, which is used in native failure messages.
    pub(super) fn outer_html_pretty(&self) -> String {
        let mut output = String::new();
        write_pretty(self.as_node(), 0, &mut output);
        output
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

fn write_indent(output: &mut String, nesting: usize) {
    for _ in 0..nesting {
        output.push_str("  ");
    }
}

fn escape_text(text: &str, attribute: bool) -> String {
    let mut escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if attribute {
        escaped = escaped.replace('"', "&quot;");
    }
    escaped
}

fn write_pretty(node: &web_sys::Node, nesting: usize, output: &mut String) {
    match node.node_type() {
        1 => {
            let element = node.dyn_ref::<Element>().unwrap();
            let namespace = element.namespace_uri();
            let tag = if namespace.as_deref() == Some("http://www.w3.org/1999/xhtml") {
                element.tag_name().to_ascii_lowercase()
            } else {
                element.tag_name()
            };
            write_indent(output, nesting);
            output.push('<');
            output.push_str(&tag);
            let attributes = element.attributes();
            for index in 0..attributes.length() {
                let Some(attribute) = attributes.item(index) else {
                    continue;
                };
                if attribute.name() == "data-dioxus-id" {
                    continue;
                }
                output.push(' ');
                output.push_str(&attribute.name());
                output.push_str("=\"");
                output.push_str(&escape_text(&attribute.value(), true));
                output.push('"');
            }
            let children = element.child_nodes();
            if children.length() == 0 {
                output.push_str(" />\n");
                return;
            }
            output.push_str(">\n");
            for index in 0..children.length() {
                if let Some(child) = children.item(index) {
                    write_pretty(&child, nesting + 1, output);
                }
            }
            write_indent(output, nesting);
            output.push_str("</");
            output.push_str(&tag);
            output.push_str(">\n");
        }
        3 => {
            let text = node.text_content().unwrap_or_default();
            write_indent(output, nesting);
            let parent_tag = node
                .parent_element()
                .map(|parent| parent.tag_name().to_ascii_lowercase());
            let raw = parent_tag.as_deref().is_some_and(|tag| {
                matches!(
                    tag,
                    "style" | "script" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext"
                )
            });
            if raw {
                output.push_str(&text);
            } else {
                output.push_str(&escape_text(&text, false));
            }
            if nesting > 0 {
                output.push('\n');
            }
        }
        _ => {}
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
