use crate::TesterError;
use blitz_dom::Document as _;
use dioxus_native_dom::DioxusDocument;
use std::collections::HashMap;

/// An opaque reference to an element of a [Backend]'s document.
///
/// This is an enum with one variant per backend, so that [Backend] stays dyn-compatible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeHandle {
    Native(blitz_dom::NodeId),
}

impl NodeHandle {
    pub(crate) fn into_native(self) -> blitz_dom::NodeId {
        match self {
            NodeHandle::Native(id) => id,
        }
    }
}

/// The accessibility tree of a document, with the element behind each entry.
pub struct AriaTree {
    pub(crate) nodes_by_node_id: HashMap<accesskit::NodeId, accesskit::Node>,
    pub(crate) handles: HashMap<accesskit::NodeId, NodeHandle>,
}

impl AriaTree {
    pub(crate) fn get_node(&self, node_id: accesskit::NodeId) -> Option<&accesskit::Node> {
        self.nodes_by_node_id.get(&node_id)
    }

    pub(crate) fn handle_of(&self, node_id: accesskit::NodeId) -> NodeHandle {
        self.handles[&node_id].clone()
    }

    pub(crate) fn id_of(&self, handle: &NodeHandle) -> Option<accesskit::NodeId> {
        self.handles
            .iter()
            .find_map(|(id, candidate)| (candidate == handle).then_some(*id))
    }
}

/// The document operations which [Query](crate::query::Query) implementations need.
pub trait Backend {
    fn root(&self) -> NodeHandle;
    fn root_element_html(&self) -> String;
    fn outer_html(&self, node: &NodeHandle) -> String;
    fn validate_selector(&self, css: &str) -> Result<(), TesterError>;
    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle>;
    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle>;
    fn aria_tree(&self) -> AriaTree;
}

impl Backend for DioxusDocument {
    fn root(&self) -> NodeHandle {
        NodeHandle::Native(self.inner().root_node().id)
    }

    fn root_element_html(&self) -> String {
        self.inner().root_element().outer_html_pretty()
    }

    fn outer_html(&self, node: &NodeHandle) -> String {
        self.inner()
            .get_node(node.clone().into_native())
            .expect("Expected to find node")
            .outer_html_pretty()
    }

    fn validate_selector(&self, css: &str) -> Result<(), TesterError> {
        self.inner()
            .try_parse_selector_list(css)
            .map(|_| ())
            .map_err(|_| TesterError::InvalidCssSelector(format!("Invalid CSS selector `{css}`")))
    }

    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle> {
        let selector_list = self.inner().try_parse_selector_list(css).ok()?;
        self.inner()
            .query_selector_in_raw(scope.clone().into_native(), &selector_list)
            .map(NodeHandle::Native)
    }

    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle> {
        let Ok(selector_list) = self.inner().try_parse_selector_list(css) else {
            return Vec::new();
        };
        self.inner()
            .query_selector_all_in_raw(scope.clone().into_native(), &selector_list)
            .into_iter()
            .map(NodeHandle::Native)
            .collect()
    }

    fn aria_tree(&self) -> AriaTree {
        let tree = self.inner.borrow().build_accessibility_tree();
        let nodes_by_node_id: HashMap<_, _> = tree.nodes.into_iter().collect();
        let handles = nodes_by_node_id
            .keys()
            .map(|id| (*id, NodeHandle::Native(blitz_dom::NodeId::from_u64(id.0))))
            .collect();
        AriaTree {
            nodes_by_node_id,
            handles,
        }
    }
}
