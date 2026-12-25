//! Borrowed HTML-AAM inputs from the browser DOM.
//!
//! Browser values are cached in a small arena because `web_sys` returns owned JS strings and
//! handles. The HTML-AAM algorithms borrow this arena directly; unlike the Blitz implementation,
//! this adapter is allowed to pay for browser conversions and cached values.

use super::{element_handle, node_handle};
use crate::{
    backend::{AriaTree, NodeHandle},
    css_content::quoted_content,
};
use accesskit::TreeUpdate;
use html_aam::{
    Attribute, Display, DomDocument, DomElement, DomNode, NodeId, NodeKind,
    build_accessibility_tree,
};
use markup5ever::{LocalName, QualName, local_name, ns};
use std::{borrow::Cow, collections::HashMap};
use wasm_bindgen::JsCast;
use web_sys::{
    CssStyleDeclaration, Element, HtmlInputElement, HtmlOptionElement, HtmlTextAreaElement,
};

pub(super) fn build(mount: &Element, active: Option<Element>) -> AriaTree {
    let mut document = WebDocument::new(mount, active);
    let root = document.root;
    document.append_children(root, mount.as_ref());
    let tree = build_accessibility_tree(&document);
    document.finish(tree)
}

struct WebDocument {
    entries: Vec<WebEntry>,
    indices: HashMap<NodeId, usize>,
    ids: HashMap<String, NodeId>,
    root: NodeId,
    focus: Option<NodeId>,
    active: Option<Element>,
}

impl WebDocument {
    fn new(mount: &Element, active: Option<Element>) -> Self {
        let root = NodeId(0);
        let mut indices = HashMap::new();
        indices.insert(root, 0);
        Self {
            entries: vec![WebEntry {
                id: root,
                parent: None,
                children: Vec::new(),
                data: WebData::Document,
                hidden: false,
                display: Display::OTHER,
                handle: Some(element_handle(mount.clone())),
            }],
            indices,
            ids: HashMap::new(),
            root,
            focus: None,
            active,
        }
    }

    fn append_children(&mut self, parent: NodeId, node: &web_sys::Node) {
        let children = node.child_nodes();
        for index in 0..children.length() {
            let Some(child) = children.item(index) else {
                continue;
            };
            match child.node_type() {
                1 => {
                    let element = child.unchecked_into::<Element>();
                    self.append_element(parent, &element);
                }
                3 => {
                    self.push_child(
                        parent,
                        child.clone(),
                        WebData::Text(child.text_content().unwrap_or_default()),
                        false,
                        Display::OTHER,
                    );
                }
                _ => {}
            }
        }
    }

    fn finish(self, tree: TreeUpdate) -> AriaTree {
        let nodes_by_node_id: HashMap<_, _> = tree.nodes.into_iter().collect();
        let handles = self
            .entries
            .iter()
            .filter_map(|entry| {
                let id = accesskit::NodeId(entry.id.0);
                let handle = entry.handle.clone()?;
                nodes_by_node_id.contains_key(&id).then_some((id, handle))
            })
            .collect();
        AriaTree {
            nodes_by_node_id,
            handles,
        }
    }

    fn append_element(&mut self, parent: NodeId, element: &Element) {
        let style = computed_style(element, None);
        let (hidden, display) = style
            .as_ref()
            .map(style_inputs)
            .unwrap_or((false, Display::OTHER));
        let value = control_value(element);
        let attributes = attributes(element, value.as_deref());
        let focusable = is_focusable(element, &attributes);
        let name = QualName::new(
            None,
            ns!(html),
            LocalName::from(element.tag_name().to_ascii_lowercase()),
        );
        let id = self.push_child(
            parent,
            element.clone().into(),
            WebData::Element(WebElement {
                name,
                attrs: attributes,
                before: None,
                after: None,
                focusable,
                control_value: value,
            }),
            hidden,
            display,
        );

        if self
            .active
            .as_ref()
            .is_some_and(|active| element.is_same_node(Some(active)))
        {
            self.focus = Some(id);
        }

        if style.is_some() {
            self.push_generated(element, id, "::before", true);
            self.push_generated(element, id, "::after", false);
        }
        self.append_children(id, element.as_ref());
    }

    fn push_generated(&mut self, element: &Element, owner: NodeId, pseudo: &str, before: bool) {
        let Some(pseudo_style) = computed_style(element, Some(pseudo)) else {
            return;
        };
        let content = property(&pseudo_style, "content");
        let Some(content) = quoted_content(&content) else {
            return;
        };
        let (hidden, display) = style_inputs(&pseudo_style);
        let id = self.allocate_id();
        let index = self.entries.len();
        self.entries.push(WebEntry {
            id,
            parent: Some(owner),
            children: Vec::new(),
            data: WebData::Text(content),
            hidden,
            display,
            handle: None,
        });
        self.indices.insert(id, index);
        let owner_index = self.indices[&owner];
        let WebData::Element(element) = &mut self.entries[owner_index].data else {
            unreachable!("generated content belongs to an element")
        };
        if before {
            element.before = Some(id);
        } else {
            element.after = Some(id);
        }
    }

    fn push_child(
        &mut self,
        parent: NodeId,
        node: web_sys::Node,
        data: WebData,
        hidden: bool,
        display: Display,
    ) -> NodeId {
        let id = self.allocate_id();
        if let WebData::Element(element) = &data {
            self.register_ids(id, element);
        }
        let index = self.entries.len();
        self.entries.push(WebEntry {
            id,
            parent: Some(parent),
            children: Vec::new(),
            data,
            hidden,
            display,
            handle: Some(node_handle(node)),
        });
        self.indices.insert(id, index);
        let parent_index = self.indices[&parent];
        self.entries[parent_index].children.push(id);
        id
    }

    fn register_ids(&mut self, id: NodeId, element: &WebElement) {
        for attribute in &element.attrs {
            if attribute.name == local_name!("id")
                && attribute.namespace.is_none()
                && !attribute.value.is_empty()
            {
                // As in Blitz, the first element in tree order wins for duplicate IDs.
                self.ids.entry(attribute.value.clone()).or_insert(id);
            }
        }
    }

    fn allocate_id(&self) -> NodeId {
        NodeId(
            u64::try_from(self.entries.len())
                .expect("browser accessibility node ID space exhausted"),
        )
    }
}

impl DomDocument for WebDocument {
    type Id = NodeId;
    type Node<'a> = WebNode<'a>;

    fn root_id(&self) -> Self::Id {
        self.root
    }

    fn focus_id(&self) -> Option<Self::Id> {
        self.focus
    }

    fn node(&self, id: Self::Id) -> Self::Node<'_> {
        WebNode { document: self, id }
    }

    fn find_by_id(&self, id: &str) -> Option<Self::Id> {
        if id.is_empty() {
            None
        } else {
            self.ids.get(id).copied()
        }
    }
}

#[derive(Clone, Copy)]
struct WebNode<'doc> {
    document: &'doc WebDocument,
    id: NodeId,
}

impl<'doc> WebNode<'doc> {
    fn entry(&self) -> &'doc WebEntry {
        &self.document.entries[self.document.indices[&self.id]]
    }
}

impl DomNode for WebNode<'_> {
    type Id = NodeId;
    type Element = WebElement;

    fn id(&self) -> Self::Id {
        self.id
    }

    fn with(&self, id: Self::Id) -> Self {
        Self {
            document: self.document,
            id,
        }
    }

    fn parent(&self) -> Option<Self::Id> {
        self.entry().parent
    }

    fn children(&self) -> &[Self::Id] {
        self.entry().children.as_slice()
    }

    fn before(&self) -> Option<Self::Id> {
        self.entry().element().and_then(|element| element.before)
    }

    fn after(&self) -> Option<Self::Id> {
        self.entry().element().and_then(|element| element.after)
    }

    fn kind(&self) -> NodeKind {
        match &self.entry().data {
            WebData::Document => NodeKind::Document,
            WebData::Element(_) => NodeKind::Element,
            WebData::Text(_) => NodeKind::Text,
        }
    }

    fn element_data(&self) -> Option<&Self::Element> {
        self.entry().element()
    }

    fn text(&self) -> Option<&str> {
        match &self.entry().data {
            WebData::Text(text) => Some(text),
            _ => None,
        }
    }

    fn display_style(&self) -> Option<Display> {
        Some(self.entry().display)
    }

    fn hidden(&self) -> bool {
        self.entry().hidden
    }

    fn is_focussable(&self) -> bool {
        self.entry()
            .element()
            .is_some_and(|element| element.focusable)
    }
}

struct WebEntry {
    id: NodeId,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    data: WebData,
    hidden: bool,
    display: Display,
    handle: Option<NodeHandle>,
}

impl WebEntry {
    fn element(&self) -> Option<&WebElement> {
        match &self.data {
            WebData::Element(element) => Some(element),
            _ => None,
        }
    }
}

enum WebData {
    Document,
    Element(WebElement),
    Text(String),
}

struct WebElement {
    name: QualName,
    attrs: Vec<Attribute>,
    before: Option<NodeId>,
    after: Option<NodeId>,
    focusable: bool,
    control_value: Option<String>,
}

impl DomElement for WebElement {
    fn name(&self) -> &QualName {
        &self.name
    }

    fn attr(&self, name: impl PartialEq<LocalName>) -> Option<&str> {
        self.attrs
            .iter()
            .find(|attribute| name == attribute.name)
            .map(|attribute| attribute.value.as_str())
    }

    fn control_value(&self) -> Option<Cow<'_, str>> {
        self.control_value.as_deref().map(Cow::Borrowed)
    }
}

fn computed_style(element: &Element, pseudo: Option<&str>) -> Option<CssStyleDeclaration> {
    let window = web_sys::window()?;
    match pseudo {
        Some(pseudo) => window.get_computed_style_with_pseudo_elt(element, pseudo),
        None => window.get_computed_style(element),
    }
    .ok()
    .flatten()
}

fn style_inputs(style: &CssStyleDeclaration) -> (bool, Display) {
    let display = property(style, "display");
    let visibility = property(style, "visibility");
    let display = Display::from_css(&display);
    let hidden = display == Display::NONE || visibility != "visible";
    (hidden, display)
}

fn property(style: &CssStyleDeclaration, name: &str) -> String {
    style.get_property_value(name).unwrap_or_default()
}

fn control_value(element: &Element) -> Option<String> {
    if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
        Some(input.value())
    } else {
        element
            .dyn_ref::<HtmlTextAreaElement>()
            .map(|area| area.value())
    }
}

fn attributes(element: &Element, live_value: Option<&str>) -> Vec<Attribute> {
    let attributes = element.attributes();
    let mut result: Vec<Attribute> = (0..attributes.length())
        .filter_map(|index| attributes.item(index))
        .map(|attribute| Attribute {
            name: LocalName::from(attribute.local_name().to_ascii_lowercase()),
            namespace: attribute.namespace_uri(),
            value: attribute.value(),
        })
        .collect();
    if let Some(option) = element.dyn_ref::<HtmlOptionElement>() {
        // `selected` is a live property in a browser. Reflect it into the adapter so the
        // embedded-control rule sees the current choice rather than only the initial markup.
        result.retain(|attribute| attribute.name != local_name!("selected"));
        if option.selected() {
            result.push(Attribute {
                name: local_name!("selected"),
                namespace: None,
                value: String::new(),
            });
        }
    }
    if element.dyn_ref::<HtmlInputElement>().is_some()
        && let Some(value) = live_value
    {
        // The embedded-control rule reads `value`. In a browser the live property can differ from
        // the content attribute, notably for number and range inputs.
        result.retain(|attribute| attribute.name != local_name!("value"));
        result.push(Attribute {
            name: local_name!("value"),
            namespace: None,
            value: value.to_string(),
        });
    }
    result
}

/// Matches Blitz's definition used for presentational-role conflict resolution. In particular,
/// `tabindex="-1"` is not focusable for this purpose, and disabled controls are excluded.
fn is_focusable(element: &Element, attributes: &[Attribute]) -> bool {
    let attribute = |name: &str| {
        attributes
            .iter()
            .find(|candidate| <LocalName as AsRef<str>>::as_ref(&candidate.name) == name)
            .map(|attribute| attribute.value.as_str())
    };
    if attribute("disabled").is_some() {
        return false;
    }
    if let Some(index) = attribute("tabindex").and_then(|value| value.parse::<i32>().ok()) {
        return index >= 0;
    }
    let tag = element.tag_name().to_ascii_lowercase();
    match tag.as_str() {
        "a" | "area" => attribute("href").is_some(),
        "button" | "input" | "select" | "textarea" | "frame" | "iframe" | "summary" => true,
        _ => false,
    }
}
