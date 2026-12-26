//! The accessibility tree of the page, computed by `html-aam` directly from the browser's DOM.

use super::node_handle;
use crate::{backend::AriaTree, css_content::quoted_content};
use html_aam::{
    Display, DomDocument, DomElement, DomId, DomNode, NodeKind, build_accessibility_tree,
};
use js_sys::Map;
use markup5ever::{LocalName, local_name};
use std::{borrow::Cow, cell::RefCell, collections::HashMap};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CssStyleDeclaration, Element, HtmlElement, HtmlInputElement, HtmlOptionElement,
    HtmlTextAreaElement,
};

pub(super) fn build(mount: &Element, active: Option<Element>) -> AriaTree {
    let document = WebDocument {
        mount,
        active,
        ids: NodeIds::default(),
    };
    let tree = build_accessibility_tree(&document);
    let nodes_by_node_id: HashMap<_, _> = tree.nodes.into_iter().collect();
    let handles = document
        .ids
        .into_nodes()
        .map(|(id, node)| (id.to_accesskit(), node))
        .filter(|(id, _)| nodes_by_node_id.contains_key(id))
        .map(|(id, node)| (id, node_handle(node)))
        .collect();
    AriaTree {
        nodes_by_node_id,
        handles,
    }
}

/// The part of the page below the element in which the app is mounted.
struct WebDocument<'a> {
    mount: &'a Element,
    active: Option<Element>,
    ids: NodeIds,
}

impl DomDocument for WebDocument<'_> {
    type Id = u64;
    type Node<'a>
        = WebNode<'a>
    where
        Self: 'a;

    fn root(&self) -> WebNode<'_> {
        self.wrap(self.mount.clone().into())
    }

    fn focus_id(&self) -> Option<u64> {
        let active = self.active.as_ref()?;
        let is_in_app = self.mount.contains(Some(active)) && !self.mount.is_same_node(Some(active));
        is_in_app.then(|| self.ids.id_of(active))
    }

    fn node(&self, id: u64) -> WebNode<'_> {
        self.wrap(self.ids.node(id))
    }

    fn find_by_id(&self, id: &str) -> Option<WebNode<'_>> {
        if id.is_empty() {
            return None;
        }
        let selector = format!("[id=\"{}\"]", web_sys::css::escape(id));
        let element = self.mount.query_selector(&selector).ok()??;
        Some(self.wrap(element.into()))
    }
}

impl WebDocument<'_> {
    fn wrap(&self, node: web_sys::Node) -> WebNode<'_> {
        WebNode {
            document: self,
            node,
            pseudo: None,
        }
    }
}

/// A node of the page, or the content which a pseudo-element of it generates.
#[derive(Clone)]
struct WebNode<'doc> {
    document: &'doc WebDocument<'doc>,
    node: web_sys::Node,
    pseudo: Option<Pseudo>,
}

impl DomNode for WebNode<'_> {
    type Id = u64;
    type Element = WebElement;

    fn id(&self) -> u64 {
        self.document.ids.id_of(&self.node) + self.pseudo.map_or(0, |pseudo| pseudo as u64)
    }

    fn kind(&self) -> NodeKind {
        if self.pseudo.is_some() {
            NodeKind::Text
        } else if self.is_root() {
            NodeKind::Document
        } else {
            match self.node.node_type() {
                web_sys::Node::ELEMENT_NODE => NodeKind::Element,
                web_sys::Node::TEXT_NODE => NodeKind::Text,
                _ => NodeKind::Comment,
            }
        }
    }

    fn parent(&self) -> Option<Self> {
        if self.pseudo.is_some() {
            Some(self.document.wrap(self.node.clone()))
        } else if self.is_root() {
            None
        } else {
            Some(self.document.wrap(self.node.parent_node()?))
        }
    }

    fn children(&self) -> impl Iterator<Item = Self> {
        let first = match self.pseudo {
            Some(_) => None,
            None => self.node.first_child(),
        };
        std::iter::successors(first, web_sys::Node::next_sibling)
            .map(|child| self.document.wrap(child))
            // Dioxus leaves comments in the page as placeholders.
            .filter(|child| child.kind() != NodeKind::Comment)
    }

    fn before(&self) -> Option<Self> {
        self.generated(Pseudo::Before)
    }

    fn after(&self) -> Option<Self> {
        self.generated(Pseudo::After)
    }

    fn element(&self) -> Option<WebElement> {
        (self.kind() == NodeKind::Element)
            .then(|| WebElement::new(self.node.clone().unchecked_into()))
    }

    fn text(&self) -> Option<String> {
        if self.pseudo.is_some() {
            quoted_content(&property(&self.style()?, "content"))
        } else if self.kind() == NodeKind::Text {
            self.node.node_value()
        } else {
            None
        }
    }

    fn display_style(&self) -> Option<Display> {
        Some(Display::from_css(&property(&self.style()?, "display")))
    }

    fn hidden(&self) -> bool {
        self.style().is_some_and(|style| {
            property(&style, "display") == "none" || property(&style, "visibility") != "visible"
        })
    }

    /// Whether this element is focusable or otherwise interactive for HTML-AAM's presentational-role
    /// conflict resolution.
    ///
    /// This follows HTML's focusable-area and interactive-content definitions rather than sequential
    /// Tab order. Every valid `tabindex` value counts, including negative values. The browser supplies
    /// default focusability for native controls, and editable regions are included. Actually disabled,
    /// inert, hidden, and hidden-input elements are excluded.
    ///
    /// <https://html.spec.whatwg.org/multipage/interaction.html#focusable-area>
    /// <https://html.spec.whatwg.org/multipage/dom.html#interactive-content>
    ///
    /// Browsers have no side-effect-free `isFocusable` query, so native defaults come from
    /// `tabIndex` and the interactive-content categories below.
    fn is_focussable(&self) -> bool {
        let Some(element) = self.element() else {
            return false;
        };
        let raw = &element.element;
        let hidden_input = &**element.local_name() == "input"
            && element
                .attr(local_name!("type"))
                .as_deref()
                .is_some_and(|ty| ty.eq_ignore_ascii_case("hidden"));
        if self.hidden()
            || hidden_input
            || raw.matches(":disabled").unwrap_or(false)
            || raw.closest("[inert]").ok().flatten().is_some()
        {
            return false;
        }
        if element
            .attr(local_name!("tabindex"))
            .and_then(|value| value.trim().parse::<i64>().ok())
            .is_some()
        {
            return true;
        }
        if raw
            .dyn_ref::<HtmlElement>()
            .is_some_and(|html| html.is_content_editable() || html.tab_index() >= 0)
        {
            return true;
        }
        is_interactive_content(&element)
    }
}

impl WebNode<'_> {
    fn is_root(&self) -> bool {
        self.node.is_same_node(Some(self.document.mount))
    }

    fn generated(&self, pseudo: Pseudo) -> Option<Self> {
        if self.kind() != NodeKind::Element {
            return None;
        }
        let generated = Self {
            pseudo: Some(pseudo),
            ..self.clone()
        };
        generated.text().is_some().then_some(generated)
    }

    /// The computed style of this element or pseudo-element. Text nodes and the root have none.
    fn style(&self) -> Option<CssStyleDeclaration> {
        let window = web_sys::window()?;
        match self.pseudo {
            Some(pseudo) => window.get_computed_style_with_pseudo_elt(
                self.node.unchecked_ref(),
                match pseudo {
                    Pseudo::Before => "::before",
                    Pseudo::After => "::after",
                },
            ),
            None if self.kind() == NodeKind::Element => {
                window.get_computed_style(self.node.unchecked_ref())
            }
            None => return None,
        }
        .ok()
        .flatten()
    }
}

/// A pseudo-element with generated content. The discriminant is the distance of its ID from the ID
/// of the element.
#[derive(Clone, Copy)]
enum Pseudo {
    Before = 1,
    After = 2,
}

struct WebElement {
    element: Element,
    local_name: LocalName,
}

impl WebElement {
    fn new(element: Element) -> Self {
        Self {
            local_name: LocalName::from(element.local_name()),
            element,
        }
    }
}

impl DomElement for WebElement {
    type Str = String;

    fn local_name(&self) -> &LocalName {
        &self.local_name
    }

    fn attr(&self, name: LocalName) -> Option<String> {
        // The browser keeps the current state of a control in properties. The attributes only have
        // its initial state.
        if name == local_name!("selected")
            && let Some(option) = self.element.dyn_ref::<HtmlOptionElement>()
        {
            return option.selected().then(String::new);
        }
        if name == local_name!("value")
            && let Some(input) = self.element.dyn_ref::<HtmlInputElement>()
        {
            return Some(input.value());
        }
        let attributes = self.element.attributes();
        (0..attributes.length())
            .filter_map(|index| attributes.item(index))
            .find(|attribute| *attribute.local_name() == *name)
            .map(|attribute| attribute.value())
    }

    fn control_value(&self) -> Option<Cow<'_, str>> {
        let value = if let Some(input) = self.element.dyn_ref::<HtmlInputElement>() {
            input.value()
        } else {
            self.element.dyn_ref::<HtmlTextAreaElement>()?.value()
        };
        Some(Cow::Owned(value))
    }
}

/// Whether this element belongs to HTML's interactive-content categories.
///
/// <https://html.spec.whatwg.org/multipage/dom.html#interactive-content>
fn is_interactive_content(element: &WebElement) -> bool {
    let has_attribute = |name| element.attr(name).is_some();
    match &**element.local_name() {
        "a" => has_attribute(local_name!("href")),
        "audio" | "video" => has_attribute(local_name!("controls")),
        "button" | "details" | "embed" | "iframe" | "label" | "select" | "textarea" => true,
        "img" => has_attribute(local_name!("usemap")) || has_attribute(local_name!("controls")),
        "input" => element
            .attr(local_name!("type"))
            .as_deref()
            .is_none_or(|ty| !ty.eq_ignore_ascii_case("hidden")),
        _ => false,
    }
}

fn property(style: &CssStyleDeclaration, name: &str) -> String {
    style.get_property_value(name).unwrap_or_default()
}

/// Numbers the nodes of the page as they are encountered.
///
/// Browser nodes can be compared but have no ID, which AccessKit requires.
#[derive(Default)]
struct NodeIds {
    indices: Map,
    nodes: RefCell<Vec<web_sys::Node>>,
}

impl NodeIds {
    /// The IDs after that of a node are reserved for its [pseudo-elements](Pseudo).
    const STRIDE: u64 = 3;

    fn id_of(&self, node: &web_sys::Node) -> u64 {
        let index = self.indices.get(node).as_f64().unwrap_or_else(|| {
            let mut nodes = self.nodes.borrow_mut();
            let index = nodes.len() as f64;
            nodes.push(node.clone());
            self.indices.set(node, &JsValue::from(index));
            index
        });
        index as u64 * Self::STRIDE
    }

    fn node(&self, id: u64) -> web_sys::Node {
        self.nodes.borrow()[(id / Self::STRIDE) as usize].clone()
    }

    fn into_nodes(self) -> impl Iterator<Item = (u64, web_sys::Node)> {
        (0..)
            .step_by(Self::STRIDE as usize)
            .zip(self.nodes.into_inner())
    }
}
