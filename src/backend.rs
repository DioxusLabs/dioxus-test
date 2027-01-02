use crate::TesterError;
use dioxus::core::{Event, VirtualDom};
use dioxus_html::{
    Key, Modifiers, PlatformEventData, geometry::Coordinates, input_data::MouseButton,
};
use std::{
    any::Any, collections::HashMap, fmt::Debug, future::Future, pin::Pin, rc::Rc, time::Duration,
};

/// The operations of a document which a `Query` or a
/// [ResolvedElement](crate::ResolvedElement) needs.
pub trait Backend {
    /// Lays out and builds the document for a window of the given size in pixels.
    ///
    /// The tester calls this once, before querying or interacting with the document. Root context
    /// may be provided before the build.
    fn build(&self, window_size: (u32, u32));

    /// Calls `provide` with the app's [VirtualDom], so the tester can provide root context.
    fn provide_root_context(&self, provide: &dyn Fn(&VirtualDom));

    /// Waits until the app has work to do, then does one round of it and applies the result to
    /// the document.
    ///
    /// This may wait forever. The caller adds the timeout, and must be able to drop the future
    /// without losing work.
    fn pump(&self) -> Pin<Box<dyn Future<Output = ()> + '_>>;

    /// Makes the script or stylesheet which the app asks for under `name` (see
    /// [crate::DocumentTester::with_asset]) available with the given contents. A backend which
    /// does not run scripts or load stylesheets from files has nothing to do.
    fn register_asset(&self, _name: &str, _contents: &str) {}

    /// Called after every simulated user action to let work the action started outside of the
    /// virtual DOM, such as JavaScript run through `document::eval`, run before the next step of
    /// the test. A backend whose environment has no such work needs nothing here.
    fn settle(&self) -> Pin<Box<dyn Future<Output = ()> + '_>> {
        Box::pin(std::future::ready(()))
    }

    /// Advances the simulated clock by `duration`, including CSS animations and other
    /// time-dependent state.
    ///
    /// Returns [TesterError::Unsupported] if the backend has no simulated clock.
    fn advance_time(&self, duration: Duration) -> crate::Result<()>;

    /// Dispatches a `keydown` event with `key` and `modifiers`, normally to the focused element.
    ///
    /// If the event is not prevented, the backend also applies the key's normal default action.
    fn key_down(&self, key: Key, modifiers: Modifiers) -> crate::Result<()>;

    /// Dispatches a `keyup` event with `key` and `modifiers`, normally to the focused element.
    ///
    /// If the event is not prevented, the backend also applies any default action associated with
    /// releasing the key.
    fn key_up(&self, key: Key, modifiers: Modifiers) -> crate::Result<()>;

    /// Returns the root node used as the scope for queries which have no parent.
    fn root(&self) -> NodeHandle;

    /// Returns the outer HTML of the root element, for diagnostics when a query has no parent.
    fn root_element_html(&self) -> String;

    /// Checks that `css` is a valid CSS selector list.
    ///
    /// Returns [TesterError::InvalidCssSelector] if it is not.
    fn validate_selector(&self, css: &str) -> Result<(), TesterError>;

    /// Returns the first descendant of `scope` matching `css` in document order, or `None` if
    /// there is no match.
    ///
    /// The selector must have been validated with [Backend::validate_selector]. An invalid
    /// selector returns `None`.
    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle>;

    /// Returns all descendants of `scope` matching `css` in document order.
    ///
    /// The selector must have been validated with [Backend::validate_selector]. An invalid
    /// selector returns an empty vector.
    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle>;

    /// Builds the accessibility tree for the current document, associating each AccessKit node
    /// with its [NodeHandle].
    ///
    /// Returns [TesterError::Unsupported] if the backend has no accessibility tree.
    fn aria_tree(&self) -> crate::Result<AriaTree>;

    /// Returns the root element used for root-level interactions and assertions.
    fn root_element(&self) -> NodeHandle;

    /// Returns the outer HTML of `node`, including the node itself.
    fn outer_html(&self, node: &NodeHandle) -> String;

    /// Returns the HTML contents of `node`, excluding the node itself.
    fn inner_html(&self, node: &NodeHandle) -> String;

    /// Returns the value of `name` on `node`, or `None` if it has no such value.
    ///
    /// A backend may expose a live DOM property as its corresponding logical attribute.
    fn attribute(&self, node: &NodeHandle, name: &str) -> Option<String>;

    /// Returns the current value of an `input` or `textarea` element.
    ///
    /// Returns `None` if the element is not `input` or `textarea`.
    fn value(&self, node: &NodeHandle) -> Option<String>;

    /// Returns whether `node` has keyboard focus.
    fn has_focus(&self, node: &NodeHandle) -> bool;

    /// Returns the outer HTML of the focused element, or `None` if no element has keyboard focus.
    fn focus_node_html(&self) -> Option<String>;

    /// Returns whether the pointer is over `node` or one of its descendants.
    fn is_hovered(&self, node: &NodeHandle) -> bool;

    /// Returns the border-box width and height of `node` as `(width, height)`.
    fn size(&self, node: &NodeHandle) -> (f32, f32);

    /// Converts a fractional position within `node`'s border box to pointer coordinates.
    ///
    /// `(0.0, 0.0)` is the upper-left corner and `(1.0, 1.0)` is the lower-right corner.
    fn coordinates_of(&self, node: &NodeHandle, x_relative: f32, y_relative: f32) -> Coordinates;

    /// Dispatches one `click` event directly to `node` with `modifiers`.
    ///
    /// This does not hit test or dispatch accompanying pointer down and up events.
    fn click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()>;

    /// Dispatches two `click` events followed by one `dblclick` event directly to `node`.
    fn double_click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()>;

    /// Hit-tests the action's coordinates and dispatches the event sequence for its kind,
    /// updating hover and button state.
    fn send_pointer_event(&self, action: PointerAction) -> crate::Result<()>;

    /// Hit-tests the action's coordinates and dispatches a `wheel` event with its delta and
    /// modifiers.
    fn send_wheel_event(&self, action: WheelAction) -> crate::Result<()>;

    /// Requests keyboard focus for `node`.
    fn focus(&self, node: &NodeHandle) -> crate::Result<()>;

    /// Sets the value of a control to `text`, where supported, and dispatches an `input` event
    /// directly to `node`. A `<select>` then also gets a `change` event.
    fn input(&self, node: &NodeHandle, text: String) -> crate::Result<()>;

    /// Delivers `event` to the Dioxus element represented by `node` under `name`.
    ///
    /// The event's propagation flag is preserved. Returns an error if the node has no Dioxus
    /// element ID.
    fn send_event(
        &self,
        node: &NodeHandle,
        name: &str,
        event: Event<PlatformEventData>,
    ) -> crate::Result<()>;
}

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
