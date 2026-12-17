use crate::TesterError;
use dioxus::core::{Event, VirtualDom};
use dioxus_html::{
    Key, Modifiers, PlatformEventData, geometry::Coordinates, input_data::MouseButton,
};
use std::{
    any::Any, collections::HashMap, fmt::Debug, future::Future, pin::Pin, rc::Rc, time::Duration,
};

/// What a [Backend] stores behind a [NodeHandle]. It is implemented for every type which is
/// `Any + Debug + PartialEq`, so a backend does not implement it itself.
pub trait NodeData: Any + Debug {
    fn as_any(&self) -> &dyn Any;
    fn eq_dyn(&self, other: &dyn NodeData) -> bool;
}

impl<T: Any + Debug + PartialEq> NodeData for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn eq_dyn(&self, other: &dyn NodeData) -> bool {
        other
            .as_any()
            .downcast_ref::<T>()
            .is_some_and(|other| self == other)
    }
}

/// An opaque reference to an element of a [Backend]'s document.
///
/// The backend which created a handle is the only one that can read it. Handles of different
/// backends are never equal.
#[derive(Clone, Debug)]
pub struct NodeHandle(Rc<dyn NodeData>);

impl NodeHandle {
    pub fn new<T: Any + Debug + PartialEq>(data: T) -> Self {
        Self(Rc::new(data))
    }

    /// The data this handle was created from, if it is of type `T`.
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.as_any().downcast_ref()
    }
}

impl PartialEq for NodeHandle {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_dyn(&*other.0)
    }
}

impl Eq for NodeHandle {}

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

/// What a pointer interaction does. Each kind is dispatched as one unit by the backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    /// A finger going down and coming back up.
    Tap,
    FingerDown,
    FingerUp,
    FingerMove,
    FingerCancel,
    MouseDown,
    MouseUp,
    MouseMove,
    MouseLeave,
}

/// A pointer interaction at a position. There is no node: the position is hit tested.
pub struct PointerAction {
    pub kind: PointerKind,
    pub coords: Coordinates,
    /// The button which is pressed or released. Not used by moves and leaves.
    pub button: MouseButton,
    pub modifiers: Modifiers,
}

/// A wheel delta in the DOM's convention: positive is right, respectively down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelDelta {
    Lines(f64, f64),
    Pixels(f64, f64),
}

pub struct WheelAction {
    pub delta: WheelDelta,
    pub coords: Coordinates,
    pub modifiers: Modifiers,
}

/// The operations of a document which a `Query` or a
/// [ResolvedElement](crate::ResolvedElement) needs.
pub trait Backend {
    // Lifecycle.
    /// Lays out and builds the document for a window of the given size in pixels. The tester
    /// calls this once, before any other method.
    fn build(&self, window_size: (u32, u32));
    /// Gives `provide` the [VirtualDom] of the app, so that it can provide root context.
    fn provide_root_context(&self, provide: &dyn Fn(&VirtualDom));
    /// Waits until the app has work to do, then does one round of it and applies the result to
    /// the document.
    ///
    /// This may wait forever. The caller adds the timeout, and must be able to drop the future
    /// without losing work.
    fn pump(&self) -> Pin<Box<dyn Future<Output = ()> + '_>>;
    /// Advances the simulated clock, and with it CSS animations.
    fn advance_time(&self, duration: Duration);
    fn key_down(&self, key: Key, modifiers: Modifiers) -> crate::Result<()>;
    fn key_up(&self, key: Key, modifiers: Modifiers) -> crate::Result<()>;

    // Structure, for queries.
    fn root(&self) -> NodeHandle;
    fn root_element_html(&self) -> String;
    fn validate_selector(&self, css: &str) -> Result<(), TesterError>;
    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle>;
    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle>;
    fn aria_tree(&self) -> AriaTree;

    // Reads.
    fn root_element(&self) -> NodeHandle;
    fn outer_html(&self, node: &NodeHandle) -> String;
    fn inner_html(&self, node: &NodeHandle) -> String;
    fn attribute(&self, node: &NodeHandle, name: &str) -> Option<String>;
    fn has_focus(&self, node: &NodeHandle) -> bool;
    fn focus_node_html(&self) -> Option<String>;
    fn is_hovered(&self, node: &NodeHandle) -> bool;
    fn size(&self, node: &NodeHandle) -> (f32, f32);
    fn coordinates_of(&self, node: &NodeHandle, x_relative: f32, y_relative: f32) -> Coordinates;

    // Interaction.
    fn click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()>;
    fn double_click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()>;
    fn pointer(&self, action: PointerAction) -> crate::Result<()>;
    fn wheel(&self, action: WheelAction) -> crate::Result<()>;
    fn focus(&self, node: &NodeHandle) -> crate::Result<()>;
    fn input(&self, node: &NodeHandle, text: String) -> crate::Result<()>;
    fn send_event(
        &self,
        node: &NodeHandle,
        name: &str,
        event: Event<PlatformEventData>,
    ) -> crate::Result<()>;
}
