//! The backend which runs a Dioxus app on Blitz, without a window.

use crate::{
    TesterError,
    backend::{AriaTree, Backend, NodeHandle, PointerAction, PointerKind, WheelAction, WheelDelta},
};
use blitz_dom::{BaseDocument, Document as _, Node, Point};
use blitz_traits::events::{
    BlitzFocusEvent, BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta,
    BlitzWheelEvent, BlitzWheelPhase, BlitzWheelSource, KeyState, MouseEventButton,
    MouseEventButtons, PointerCoords, UiEvent,
};
use dioxus::core::{ElementId, Event, VirtualDom};
use dioxus_html::{
    Code, Key, Modifiers, PlatformEventData,
    geometry::{Coordinates, euclid::Point2D},
    input_data::MouseButton,
};
use dioxus_native_dom::{DioxusDocument, synthetic_click_event, synthetic_form_event};
use std::{
    cell::{Cell, Ref, RefCell, RefMut},
    collections::HashMap,
    future::Future,
    ops::Deref,
    pin::Pin,
    rc::Rc,
    time::Duration,
};

/// A [Backend] on a [DioxusDocument].
pub struct NativeBackend {
    document: RefCell<DioxusDocument>,
    /// The buttons currently held, shared by all pointer interactions with the document.
    button_state: Cell<MouseEventButtons>,
    /// The simulated time, in seconds, for CSS animations.
    now: Cell<f64>,
}

impl NativeBackend {
    /// Creates a backend which runs the app on the given [DioxusDocument].
    pub fn new(document: DioxusDocument) -> Self {
        Self {
            document: RefCell::new(document),
            button_state: Default::default(),
            now: Cell::new(0.0),
        }
    }

    pub(crate) fn document(&self) -> Ref<'_, DioxusDocument> {
        self.document.borrow()
    }

    pub(crate) fn document_mut(&self) -> RefMut<'_, DioxusDocument> {
        self.document.borrow_mut()
    }

    pub(crate) fn now(&self) -> f64 {
        self.now.get()
    }

    pub(crate) fn set_now(&self, now: f64) {
        self.now.set(now);
    }

    fn key_event(
        &self,
        ui_event: fn(BlitzKeyEvent) -> UiEvent,
        key: Key,
        modifiers: Modifiers,
        state: KeyState,
    ) {
        let event = BlitzKeyEvent {
            key,
            code: Code::Unidentified,
            modifiers,
            location: dioxus_html::Location::Standard,
            is_auto_repeating: false,
            is_composing: false,
            state,
            text: None,
        };
        let mut document = self.document_mut();
        document.handle_ui_event(ui_event(event));
        resolve_effects_and_styles(document, self.now());
    }

    fn settle(&self, document: RefMut<'_, DioxusDocument>) {
        resolve_effects_and_styles(document, self.now.get());
    }

    fn add_button(&self, button: MouseEventButton) {
        self.button_state.set(
            self.button_state
                .get()
                .union(MouseEventButtons::from(button)),
        );
    }

    fn remove_button(&self, button: MouseEventButton) {
        self.button_state.set(
            self.button_state
                .get()
                .difference(MouseEventButtons::from(button)),
        );
    }

    fn pointer_event(
        &self,
        id: BlitzPointerId,
        action: &PointerAction,
        button: Option<MouseEventButton>,
    ) -> BlitzPointerEvent {
        BlitzPointerEvent {
            id,
            is_primary: true,
            coords: to_pointer_coords(&action.coords),
            mods: action.modifiers,
            button: button.unwrap_or_default(),
            buttons: self.button_state.get(),
            details: Default::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        }
    }
}

/// Processes any effects immediately triggered by an event handler and re-resolves style and
/// layout.
///
/// This must run at the end of any event handler to ensure that any immediate effects of that
/// handler are reflected in the DOM.
pub(crate) fn resolve_effects_and_styles(mut document: RefMut<'_, DioxusDocument>, now: f64) {
    while document.poll(None) {}
    document.inner_mut().resolve(now);
}

impl Backend for NativeBackend {
    fn build(&self, window_size: (u32, u32)) {
        let mut document = self.document_mut();
        document.inner_mut().viewport_mut().window_size = window_size;
        document.initial_build();
        document.inner_mut().resolve(self.now());
        // Process any effects which were triggered but not executed immediately during rendering,
        // and rerender the vdom to reflect any state changes they make.
        while document.poll(None) {}
    }

    fn provide_root_context(&self, provide: &dyn Fn(&VirtualDom)) {
        provide(&self.document().vdom);
    }

    // Carrying the exclusively borrowed reference to DioxusDocument through the await point is
    // unavoidable. We need an exclusive reference to the VirtualDom to invoke wait_for_work(),
    // which is precisely the async method. This should be no problem as long as the test doesn't
    // try multiple concurrent invocations of pump().
    #[allow(clippy::await_holding_refcell_ref)]
    fn pump(&self) -> Pin<Box<dyn Future<Output = ()> + '_>> {
        Box::pin(async move {
            let mut document = self.document_mut();
            document.vdom.wait_for_work().await;
            resolve_effects_and_styles(document, self.now());
        })
    }

    fn advance_time(&self, duration: Duration) -> crate::Result<()> {
        let now = self.now() + duration.as_secs_f64();
        self.set_now(now);
        self.document_mut().inner_mut().resolve(now);
        Ok(())
    }

    fn key_down(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        self.key_event(UiEvent::KeyDown, key, modifiers, KeyState::Pressed);
        Ok(())
    }

    fn key_up(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        self.key_event(UiEvent::KeyUp, key, modifiers, KeyState::Released);
        Ok(())
    }

    fn root(&self) -> NodeHandle {
        NativeNode::Node(self.document().inner().root_node().id).into()
    }

    fn root_element_html(&self) -> String {
        self.document().inner().root_element().outer_html_pretty()
    }

    fn validate_selector(&self, css: &str) -> Result<(), TesterError> {
        self.document()
            .inner()
            .try_parse_selector_list(css)
            .map(|_| ())
            .map_err(|_| TesterError::InvalidCssSelector(format!("Invalid CSS selector `{css}`")))
    }

    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle> {
        let document = self.document();
        let inner = document.inner();
        let selector_list = inner.try_parse_selector_list(css).ok()?;
        inner
            .query_selector_in_raw(raw_id(&inner, scope), &selector_list)
            .map(|id| NativeNode::Node(id).into())
    }

    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle> {
        let document = self.document();
        let inner = document.inner();
        let Ok(selector_list) = inner.try_parse_selector_list(css) else {
            return Vec::new();
        };
        inner
            .query_selector_all_in_raw(raw_id(&inner, scope), &selector_list)
            .into_iter()
            .map(|id| NativeNode::Node(id).into())
            .collect()
    }

    fn aria_tree(&self) -> crate::Result<AriaTree> {
        let tree = self.document().inner().build_accessibility_tree();
        let nodes_by_node_id: HashMap<_, _> = tree.nodes.into_iter().collect();
        let handles = nodes_by_node_id
            .keys()
            .map(|id| {
                (
                    *id,
                    NativeNode::Node(blitz_dom::NodeId::from_u64(id.0)).into(),
                )
            })
            .collect();
        Ok(AriaTree {
            nodes_by_node_id,
            handles,
        })
    }

    fn root_element(&self) -> NodeHandle {
        NativeNode::Root.into()
    }

    fn outer_html(&self, node: &NodeHandle) -> String {
        let document = self.document();
        resolve(&document.inner(), node).outer_html_pretty()
    }

    fn inner_html(&self, node: &NodeHandle) -> String {
        let document = self.document();
        let inner = document.inner();
        resolve(&inner, node)
            .children
            .iter()
            .filter_map(|child_id| inner.get_node(*child_id).map(|child| child.outer_html()))
            .collect::<Vec<_>>()
            .join("")
    }

    fn attribute(&self, node: &NodeHandle, name: &str) -> Option<String> {
        let document = self.document();
        resolve(&document.inner(), node)
            .element_data()?
            .attrs
            .iter()
            .find(|attr| *attr.name.local == *name)
            .map(|attr| attr.value.clone())
    }

    fn value(&self, node: &NodeHandle) -> Option<String> {
        let document = self.document();
        let inner = document.inner();
        let resolved = resolve(&inner, node);
        let element_data = resolved.element_data()?;
        let tag = &*element_data.name.local;

        if !matches!(tag, "input" | "textarea") {
            return None;
        }

        if let Some(control) = element_data.text_input_data() {
            Some(control.editor.text().to_string())
        } else if tag == "textarea" {
            Some(resolved.text_content())
        } else {
            element_data
                .attrs
                .iter()
                .find(|attr| &*attr.name.local == "value")
                .map(|attr| attr.value.clone())
        }
    }

    fn has_focus(&self, node: &NodeHandle) -> bool {
        let document = self.document();
        let inner = document.inner();
        inner.get_focussed_node_id() == Some(raw_id(&inner, node))
    }

    fn focus_node_html(&self) -> Option<String> {
        let document = self.document();
        let inner = document.inner();
        let focus_node = inner.get_node(inner.get_focussed_node_id()?)?;
        Some(focus_node.outer_html_pretty())
    }

    fn is_hovered(&self, node: &NodeHandle) -> bool {
        let document = self.document();
        let inner = document.inner();
        inner
            .get_hover_node_id()
            .is_some_and(|hovered_id| inner.node_chain(hovered_id).contains(&raw_id(&inner, node)))
    }

    fn size(&self, node: &NodeHandle) -> (f32, f32) {
        let document = self.document();
        let size = resolve(&document.inner(), node).final_layout().size;
        (size.width, size.height)
    }

    fn coordinates_of(&self, node: &NodeHandle, x_relative: f32, y_relative: f32) -> Coordinates {
        let document = self.document();
        let inner = document.inner();
        let node = resolve(&inner, node);
        let final_layout = node.final_layout();
        let resolved_point = node.absolute_position(
            x_relative * final_layout.size.width + node.scroll_offset().x as f32,
            y_relative * final_layout.size.height + node.scroll_offset().y as f32,
        );
        Coordinates::new(
            to_point2d(resolved_point),
            to_point2d(resolved_point),
            to_point2d(resolved_point),
            to_point2d(resolved_point),
        )
    }

    fn click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()> {
        let event = self.click_event(node, modifiers);
        self.send_event(node, "click", event)
    }

    fn double_click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()> {
        let event = self.click_event(node, modifiers);
        self.send_event(node, "click", event.clone())?;
        self.send_event(node, "click", event.clone())?;
        self.send_event(node, "dblclick", event)
    }

    fn send_pointer_event(&self, action: PointerAction) -> crate::Result<()> {
        let button = to_blitz_button(action.button);
        let finger = BlitzPointerId::finger(0);
        let mouse = BlitzPointerId::mouse();
        let mut events = Vec::new();
        match action.kind {
            PointerKind::Tap => {
                self.add_button(button);
                let down = self.pointer_event(finger, &action, Some(button));
                self.remove_button(button);
                let up = self.pointer_event(finger, &action, Some(button));
                events.push(UiEvent::PointerDown(down));
                events.push(UiEvent::PointerUp(up));
            }
            PointerKind::FingerDown => {
                self.add_button(button);
                events.push(UiEvent::PointerDown(self.pointer_event(
                    finger,
                    &action,
                    Some(button),
                )));
            }
            PointerKind::FingerUp => {
                self.remove_button(button);
                events.push(UiEvent::PointerUp(self.pointer_event(
                    finger,
                    &action,
                    Some(button),
                )));
            }
            PointerKind::FingerMove => {
                events.push(UiEvent::PointerMove(
                    self.pointer_event(finger, &action, None),
                ));
            }
            PointerKind::FingerCancel => {
                self.remove_button(button);
                events.push(UiEvent::PointerCancel(
                    self.pointer_event(finger, &action, None),
                ));
            }
            PointerKind::MouseDown => {
                self.add_button(button);
                events.push(UiEvent::PointerDown(self.pointer_event(
                    mouse,
                    &action,
                    Some(button),
                )));
            }
            PointerKind::MouseUp => {
                self.remove_button(button);
                events.push(UiEvent::PointerUp(self.pointer_event(
                    mouse,
                    &action,
                    Some(button),
                )));
            }
            PointerKind::MouseMove => {
                events.push(UiEvent::PointerMove(
                    self.pointer_event(mouse, &action, None),
                ));
            }
            PointerKind::MouseLeave => {
                events.push(UiEvent::PointerLeave(
                    self.pointer_event(mouse, &action, None),
                ));
            }
        }
        let mut document = self.document_mut();
        for event in events {
            document.handle_ui_event(event);
        }
        self.settle(document);
        Ok(())
    }

    fn send_wheel_event(&self, action: WheelAction) -> crate::Result<()> {
        // Blitz's convention for the scroll direction is the inverse of the DOM's, which this
        // crate uses. So we negate the input to build the delta.
        let delta = match action.delta {
            WheelDelta::Lines(x, y) => BlitzWheelDelta::Lines(-x, -y),
            WheelDelta::Pixels(x, y) => BlitzWheelDelta::Pixels(-x, -y),
        };
        let event = BlitzWheelEvent {
            delta,
            phase: BlitzWheelPhase::Moved,
            source: BlitzWheelSource::Wheel,
            coords: to_pointer_coords(&action.coords),
            buttons: self.button_state.get(),
            mods: action.modifiers,
            element: Default::default(),
        };
        let mut document = self.document_mut();
        document.handle_ui_event(UiEvent::Wheel(event));
        self.settle(document);
        Ok(())
    }

    fn focus(&self, node: &NodeHandle) -> crate::Result<()> {
        change_focus(self.document_mut(), node);
        Ok(())
    }

    fn input(&self, node: &NodeHandle, text: String) -> crate::Result<()> {
        let is_select = resolve(&self.document().inner(), node)
            .element_data()
            .is_some_and(|element| *element.name.local == *"select");
        // A user who chooses an option fires `change` as well as `input`.
        let names: &[&str] = if is_select {
            &["input", "change"]
        } else {
            &["input"]
        };
        // As in a browser, the app does not render between the two events.
        for name in names {
            let data = synthetic_form_event(text.clone(), vec![]);
            let event = Event::new(Rc::new(PlatformEventData::new(data)), true);
            self.handle_event(node, name, event)?;
        }
        self.settle(self.document_mut());
        Ok(())
    }

    fn send_event(
        &self,
        node: &NodeHandle,
        name: &str,
        event: Event<PlatformEventData>,
    ) -> crate::Result<()> {
        self.handle_event(node, name, event)?;
        self.settle(self.document_mut());
        Ok(())
    }
}

impl NativeBackend {
    /// Runs the app's handlers for an event on `node`, without rendering afterwards.
    fn handle_event(
        &self,
        node: &NodeHandle,
        name: &str,
        event: Event<PlatformEventData>,
    ) -> crate::Result<()> {
        let propagates = event.propagates();
        let Some(element_id) = get_element_id(&self.document().inner(), node) else {
            return Err(TesterError::InteractionWithNonInteractiveElement(
                name.to_string(),
                self.outer_html(node),
            ));
        };
        self.document_mut().vdom.runtime().handle_event(
            name,
            Event::new(event.data, propagates),
            element_id,
        );
        Ok(())
    }
}

impl NativeBackend {
    fn click_event(&self, node: &NodeHandle, modifiers: Modifiers) -> Event<PlatformEventData> {
        let document = self.document();
        Event::new(
            Rc::new(PlatformEventData::new(synthetic_click_event(
                resolve(&document.inner(), node),
                modifiers,
            ))),
            true,
        )
    }
}

/// What a [NodeHandle] of the native backend refers to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NativeNode {
    /// A node of the Blitz document, by its identifier.
    Node(blitz_dom::NodeId),
    /// The root element, as returned by [crate::DocumentTester::root]. This differs from the root
    /// node, which is [Backend::root] and the scope of queries.
    Root,
}

impl From<NativeNode> for NodeHandle {
    fn from(node: NativeNode) -> Self {
        NodeHandle::new(node)
    }
}

fn native_node(handle: &NodeHandle) -> &NativeNode {
    handle
        .downcast_ref()
        .expect("the handle comes from a different backend")
}

/// The identifier of the Blitz node which `handle` refers to, for the purposes of hit and focus
/// state. The root element is represented by the root node.
fn raw_id<T: Deref<Target = BaseDocument>>(document: &T, handle: &NodeHandle) -> blitz_dom::NodeId {
    match native_node(handle) {
        NativeNode::Root => document.root_node().id,
        NativeNode::Node(node_id) => *node_id,
    }
}

fn resolve<'doc, T: Deref<Target = BaseDocument> + 'doc>(
    document: &'doc T,
    handle: &NodeHandle,
) -> &'doc Node {
    match native_node(handle) {
        NativeNode::Root => document.root_element(),
        NativeNode::Node(node_id) => document
            .get_node(*node_id)
            .expect("Element must be attached"),
    }
}

fn get_element_id(
    document: &impl Deref<Target = BaseDocument>,
    handle: &NodeHandle,
) -> Option<ElementId> {
    let element_data = resolve(document, handle).element_data()?;
    let attr = element_data
        .attrs
        .iter()
        .find(|attr| *attr.name.local == *"data-dioxus-id")?;
    Some(ElementId::from_raw(attr.value.parse::<usize>().ok()?))
}

fn change_focus(mut guard: RefMut<DioxusDocument>, new_focus: &NodeHandle) {
    let mut base_document = guard.inner_mut();
    let new_focus_id = raw_id(&base_document, new_focus);
    let old_focus_id = base_document.get_focussed_node_id();
    base_document.set_focus_to(new_focus_id);
    drop(base_document);
    if let Some(old_focus_id) = old_focus_id
        && let Some(element_id) =
            get_element_id(&guard.inner(), &NativeNode::Node(old_focus_id).into())
    {
        guard.vdom.runtime().handle_event(
            "blur",
            Event::new(
                Rc::new(PlatformEventData::new(Box::new(BlitzFocusEvent))),
                false,
            ),
            element_id,
        );
        guard.vdom.runtime().handle_event(
            "focusout",
            Event::new(
                Rc::new(PlatformEventData::new(Box::new(BlitzFocusEvent))),
                true,
            ),
            element_id,
        );
    }
    if let Some(element_id) = get_element_id(&guard.inner(), new_focus) {
        guard.vdom.runtime().handle_event(
            "focus",
            Event::new(
                Rc::new(PlatformEventData::new(Box::new(BlitzFocusEvent))),
                false,
            ),
            element_id,
        );
        guard.vdom.runtime().handle_event(
            "focusin",
            Event::new(
                Rc::new(PlatformEventData::new(Box::new(BlitzFocusEvent))),
                true,
            ),
            element_id,
        );
    }
}

fn to_pointer_coords(coords: &Coordinates) -> PointerCoords {
    PointerCoords {
        page_x: coords.page().x as f32,
        page_y: coords.page().y as f32,
        screen_x: coords.screen().x as f32,
        screen_y: coords.screen().y as f32,
        client_x: coords.client().x as f32,
        client_y: coords.client().y as f32,
    }
}

fn to_point2d<Space>(point: Point<f32>) -> Point2D<f64, Space> {
    Point2D::new(point.x as f64, point.y as f64)
}

/// Converts the given Dioxus [MouseButton] into the corresponding Blitz [MouseEventButton].
///
/// Blitz has no counterpart for [MouseButton::Unknown]. This maps it to
/// [MouseEventButton::Auxiliary], as `blitz-shell` does for mouse buttons it does not recognise.
pub(crate) fn to_blitz_button(button: MouseButton) -> MouseEventButton {
    match button {
        MouseButton::Primary => MouseEventButton::Main,
        MouseButton::Secondary => MouseEventButton::Secondary,
        MouseButton::Auxiliary => MouseEventButton::Auxiliary,
        MouseButton::Fourth => MouseEventButton::Fourth,
        MouseButton::Fifth => MouseEventButton::Fifth,
        MouseButton::Unknown => panic!("to_blitz_button: button must not be Unknown"),
    }
}
