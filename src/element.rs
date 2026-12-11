use crate::{DocumentTester, TesterError, condition::ElementFraction};
use blitz_dom::{BaseDocument, Document as _, Node, Point};
use blitz_traits::events::{
    BlitzFocusEvent, BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent,
    BlitzWheelPhase, BlitzWheelSource, MouseEventButton, MouseEventButtons, PointerCoords,
};
use dioxus::core::{ElementId, Event};
use dioxus_html::{
    Modifiers, PlatformEventData,
    geometry::{Coordinates, euclid::Point2D},
    input_data::MouseButton,
};
use dioxus_native_dom::{DioxusDocument, synthetic_click_event, synthetic_form_event};
use std::{
    cell::{Cell, RefCell, RefMut},
    ops::Deref,
    rc::Rc,
};

/// A reference to DOM node managed by a [crate::DocumentTester].
///
/// This provides facilities for interacting with the node, querying its layout properties, and
/// obtaining its content.
pub struct ResolvedElement {
    document: Rc<RefCell<DioxusDocument>>,
    button_state: Rc<Cell<MouseEventButtons>>,
    node_id: NodeId,
    now: f64,
    /// The coordinates at which a pointer action will take place on this element. If not present,
    /// then these are taken to be the centre of the element.
    action_coords: Option<Coordinates>,
    /// The button to be used for any pointer down/up events dispatched on this event.
    trigger_button: MouseEventButton,
    /// The keyboard modifiers to be used for any pointer down/up events dispatched on this event.
    modifiers: Modifiers,
}

impl ResolvedElement {
    pub(crate) fn new(
        document: Rc<RefCell<DioxusDocument>>,
        button_state: Rc<Cell<MouseEventButtons>>,
        node_id: NodeId,
        now: f64,
        action_position: Option<Point2D<f32, ElementFraction>>,
        trigger_button: Option<MouseButton>,
        modifiers: Modifiers,
    ) -> Self {
        let action_coords = action_position
            .map(|position| Self::to_coordinates(document.clone(), node_id, position));
        Self {
            document,
            button_state,
            node_id,
            now,
            action_coords,
            trigger_button: to_blitz_button(trigger_button.unwrap_or_default()),
            modifiers,
        }
    }

    /// Dispatches a `click` event on this element.
    ///
    /// The click lands at the centre of the element. The methods [`at()`](Self::at) and
    /// [`with_button()`](Self::with_button) have no effect: this is always a click with the
    /// primary button. Use [`tap()`](Self::tap) with [`at()`](Self::at) to direct the event to a
    /// specific point.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) _are_ respected.
    ///
    /// This dispatches the event directly to the resolved element. There is no hit testing. If
    /// another element obscures the resolved element, the resolved element still receives the
    /// event. Use [`tap()`](Self::tap) to have full hit testing.
    ///
    /// The framework then invokes the `onclick` handler on the next opportunity (see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump)), if present. The other events
    /// associated with dispatching a click event, including `pointerdown` and `pointerup` are _not_
    /// dispatched. To dispatch all such events, use [`tap()`][ResolvedElement::tap].
    pub fn click(&self) -> crate::Result<()> {
        let guard = self.document.borrow();
        let event = Event::new(
            Rc::new(PlatformEventData::new(synthetic_click_event(
                self.node_id.resolve(&guard.inner()),
                self.modifiers,
            ))),
            true,
        );
        drop(guard);
        self.send_event("click", event)
    }

    /// Dispatches the events associated with tapping the element.
    ///
    /// The exact location of the tap is specified by [`at()`](Self::at), or the centre of the
    /// element by default.
    ///
    /// This results in the runtime dispatching the following events:
    ///
    /// - `pointerover`
    /// - `pointerenter`
    /// - `pointerdown`
    /// - `pointerup`
    /// - `click`
    ///
    /// This instructs the underlying runtime to perform hit testing. If another element obscures
    /// the resolved element, the resolved element does _not_ receive any events.
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn tap(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .union(MouseEventButtons::from(self.trigger_button)),
        );
        let down_event =
            self.create_pointer_event(BlitzPointerId::finger(0), Some(self.trigger_button));
        self.button_state.set(
            self.button_state
                .get()
                .difference(MouseEventButtons::from(self.trigger_button)),
        );
        let up_event =
            self.create_pointer_event(BlitzPointerId::finger(0), Some(self.trigger_button));
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerDown(down_event));
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerUp(up_event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a double click, i.e., two `click` events followed by a `dblclick` event on this
    /// element.
    ///
    /// The click lands at the centre of the element. The methods [`at()`](Self::at) and
    /// [`with_button()`](Self::with_button) have no effect: this is always a click with the
    /// primary button.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) _are_ respected.
    ///
    /// This dispatches the event directly to the resolved element. There is no hit testing. If
    /// another element obscures the resolved element, the resolved element still receives the
    /// event.
    ///
    /// The framework then invokes the `onclick` handler twice and the `ondoubleclick` handler once
    /// on the next opportunity (see [`DocumentTester::crate`](crate::DocumentTester::pump)), if
    /// present. The other events associated with dispatching a click event, including
    /// `pointerdown` and `pointerup` are _not_ dispatched. To dispatch all such events, use
    /// [`tap()`][ResolvedElement::tap].
    pub fn double_click(&self) -> crate::Result<()> {
        let guard = self.document.borrow();
        let event = Event::new(
            Rc::new(PlatformEventData::new(synthetic_click_event(
                self.node_id.resolve(&guard.inner()),
                self.modifiers,
            ))),
            true,
        );
        drop(guard);
        self.send_event("click", event.clone())?;
        self.send_event("click", event.clone())?;
        self.send_event("dblclick", event)
    }

    /// Dispatches a double tap on this element.
    ///
    /// This has exactly the same effect as invoking [`tap()`](Self::tap) twice. If there is an
    /// `ondoubleclick` handler on the element, then the underlying platform will invoke it.
    ///
    /// The platform counts consecutive taps to recognise a double click. It does so using the
    /// real clock, not simulated time: a tap counts as part of the same sequence if it lands within
    /// 500 ms and 2 pixels of the previous one. The `ondoubleclick` handler is invoked only on the
    /// second tap of a sequence. Thus it is _not_ invoked if another tap on the same spot
    /// precedes the double tap within 500 ms, for example from a previous `tap()` or
    /// `double_tap()`.
    pub fn double_tap(&self) -> crate::Result<()> {
        self.tap()?;
        self.tap()
    }

    /// Dispatches a pointer down event on the element.
    ///
    /// This results in the runtime dispatching the following events:
    ///
    /// - `pointerover`
    /// - `pointerenter`
    /// - `pointerdown`
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn pointer_down(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .union(MouseEventButtons::from(self.trigger_button)),
        );
        let event = self.create_pointer_event(BlitzPointerId::finger(0), Some(self.trigger_button));
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerDown(event.clone()));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a pointer up event on the element.
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn pointer_up(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .difference(MouseEventButtons::from(self.trigger_button)),
        );
        let event = self.create_pointer_event(BlitzPointerId::finger(0), Some(self.trigger_button));
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerUp(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a pointer move event on the element.
    ///
    /// The event moves the pointer to the coordinates given by `destination`. The buttons reported
    /// as held are those pressed since the last release, for example by
    /// [`pointer_down()`](ResolvedElement::pointer_down). None are held otherwise.
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn move_pointer_to(&self, destination: Coordinates) -> crate::Result<()> {
        let event = self.create_pointer_event_at(BlitzPointerId::finger(0), destination, None);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerMove(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a pointer cancel event on the element.
    ///
    /// This simulates the system aborting a touch interaction, for example because it takes the
    /// gesture over for scrolling. This results in the runtime dispatching the following events:
    ///
    /// - `pointerover` and `pointerenter`, if the pointer was not already over the element
    /// - `pointercancel`
    /// - `touchcancel`
    /// - `pointerout` and `pointerleave`, since a cancelled touch no longer hovers the element
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn pointer_cancel(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .difference(MouseEventButtons::from(self.trigger_button)),
        );
        let event = self.create_pointer_event(BlitzPointerId::finger(0), None);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerCancel(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a pointer leave event, moving the mouse pointer out of the document.
    ///
    /// This results in the runtime dispatching the following events to the element currently
    /// under the mouse pointer and its ancestors:
    ///
    /// - `pointerout`
    /// - `mouseout`
    /// - `pointerleave`
    /// - `mouseleave`
    ///
    /// This acts on the document's hover state, not specifically on this element. If no element is
    /// hovered, for example because [`hover()`](ResolvedElement::hover) has not been called, then
    /// no events are dispatched. The element only determines the coordinates carried by the
    /// events.
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn pointer_leave(&self) -> crate::Result<()> {
        let event = self.create_pointer_event(BlitzPointerId::mouse(), None);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerLeave(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a mouse down event on the element.
    ///
    /// Unlike [`pointer_down()`](ResolvedElement::pointer_down), which simulates a finger, this
    /// simulates a mouse and so also dispatches the mouse events. This results in the runtime
    /// dispatching the following events:
    ///
    /// - `pointerover`
    /// - `mouseover`
    /// - `pointerenter`
    /// - `mouseenter`
    /// - `pointerdown`
    /// - `mousedown`
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn mouse_down(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .union(MouseEventButtons::from(self.trigger_button)),
        );
        let event = self.create_pointer_event(BlitzPointerId::mouse(), Some(self.trigger_button));
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerDown(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a mouse up event on the element.
    ///
    /// Unlike [`pointer_up()`](ResolvedElement::pointer_up), which simulates a finger, this
    /// simulates a mouse and so also dispatches the mouse events. This results in the runtime
    /// dispatching the following events:
    ///
    /// - `pointerup`
    /// - `mouseup`
    /// - `click`, as when releasing the primary button after pressing it
    ///
    /// These are invoked at the next opportunity; see
    /// [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn mouse_up(&self) -> crate::Result<()> {
        self.button_state.set(
            self.button_state
                .get()
                .difference(MouseEventButtons::from(self.trigger_button)),
        );
        let event = self.create_pointer_event(BlitzPointerId::mouse(), Some(self.trigger_button));
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerUp(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches a mouse move event on the element.
    ///
    /// The event moves the mouse pointer to the coordinates given by `destination`. The buttons
    /// reported as held are those pressed since the last release, for example by
    /// [`mouse_down()`](ResolvedElement::mouse_down). None are held otherwise.
    ///
    /// This results in the runtime dispatching `pointermove` and `mousemove`, preceded by the
    /// events for entering the element if the pointer was not already over it. These are invoked
    /// at the next opportunity; see [`DocumentTester::crate`](crate::DocumentTester::pump).
    pub fn move_mouse_to(&self, destination: Coordinates) -> crate::Result<()> {
        let event = self.create_pointer_event_at(BlitzPointerId::mouse(), destination, None);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerMove(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Dispatches an event to simulate the pointer moving over this element, to the position given
    /// by [`at()`](Self::at) or, by default, the centre of the element.
    ///
    /// This causes the runtime to dispatch the following events, as applicable:
    ///
    /// - `pointerover`, `mouseover`, `pointerenter` and `mouseenter`, on each element which the
    ///   mouse pointer newly enters,
    /// - `pointerout`, `mouseout`, `pointerleave` and `mouseleave`, on each element which the
    ///   mouse pointer leaves, and
    /// - `pointermove` and `mousemove`.
    ///
    /// The runtime then invokes the associated event handlers, if present, on the next
    /// opportunity.
    pub fn hover(&self) -> crate::Result<()> {
        let event = self.create_pointer_event(BlitzPointerId::mouse(), None);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::PointerMove(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    fn create_pointer_event(
        &self,
        id: BlitzPointerId,
        button: Option<MouseEventButton>,
    ) -> BlitzPointerEvent {
        let coords = self.action_coords();
        self.create_pointer_event_at(id, coords, button)
    }

    fn create_pointer_event_at(
        &self,
        id: BlitzPointerId,
        coords: Coordinates,
        button: Option<MouseEventButton>,
    ) -> BlitzPointerEvent {
        BlitzPointerEvent {
            id,
            is_primary: true,
            coords: Self::to_pointer_coords(coords),
            mods: self.modifiers,
            button: button.unwrap_or_default(),
            buttons: self.button_state.get(),
            details: Default::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        }
    }

    /// Dispatches an event to simulate mouse wheel scrolling by the given numbers of horizontal and
    /// vertical lines.
    ///
    /// On the native backend, each line corresponds to 20 pixels; this may differ on other
    /// backends.
    ///
    /// Positive numbers correspond to scrolling right, respectively downwards. Negative numbers
    /// correspond to scrolling left, respectively upwards.
    ///
    /// This dispatches a `wheel` event, which bubbles from the element under the mouse pointer.
    /// If this scrolls anything, a `scroll` event is also dispatched on each element which
    /// scrolled. The runtime then invokes the `onwheel` and `onscroll` event handlers on the next
    /// opportunity, if present.
    ///
    /// Scrolling starts at the element under the mouse pointer. Any part of the scroll which an
    /// element cannot consume is passed on to its nearest scrollable ancestor, and finally to the
    /// document. A scrolling element needs scrollable `overflow` and may be an ancestor of this
    /// element. If nothing can scroll, for example because the content is already at its limit,
    /// no `scroll` event is dispatched.
    ///
    /// The event is positioned at [`at()`](Self::at), or the centre of the element by default. If
    /// the mouse is not already over this element or one of its descendants, it is first moved to
    /// that position, as [`hover()`](Self::hover) does, and remains there afterwards. Otherwise it
    /// is not moved. Hit testing applies: an element obscuring this one at that position receives
    /// the event instead.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) are applied.
    /// [`with_button()`](Self::with_button) has no effect.
    pub fn wheel_lines(&self, horizontal_lines: f64, vertical_lines: f64) -> crate::Result<()> {
        // Blitz's convention for the scroll direction is the inverse of the DOM's, which this
        // crate uses. So we negate the input to build the delta.
        self.send_wheel_event(BlitzWheelDelta::Lines(-horizontal_lines, -vertical_lines))
    }

    /// Dispatches an event to simulate mouse wheel scrolling by the given numbers of horizontal and
    /// vertical pixels.
    ///
    /// Positive numbers correspond to scrolling right, respectively downwards. Negative numbers
    /// correspond to scrolling left, respectively upwards.
    ///
    /// This dispatches a `wheel` event, which bubbles from the element under the mouse pointer.
    /// If this scrolls anything, a `scroll` event is also dispatched on each element which
    /// scrolled. The runtime then invokes the `onwheel` and `onscroll` event handlers on the next
    /// opportunity, if present.
    ///
    /// Scrolling starts at the element under the mouse pointer. Any part of the scroll which an
    /// element cannot consume is passed on to its nearest scrollable ancestor, and finally to the
    /// document. A scrolling element needs scrollable `overflow` and may be an ancestor of this
    /// element. If nothing can scroll, for example because the content is already at its limit,
    /// no `scroll` event is dispatched.
    ///
    /// The event is positioned at [`at()`](Self::at), or the centre of the element by default. If
    /// the mouse is not already over this element or one of its descendants, it is first moved to
    /// that position, as [`hover()`](Self::hover) does, and remains there afterwards. Otherwise it
    /// is not moved. Hit testing applies: an element obscuring this one at that position receives
    /// the event instead.
    ///
    /// Keyboard modifiers set by [`with_modifiers()`](Self::with_modifiers) are applied.
    /// [`with_button()`](Self::with_button) has no effect.
    pub fn wheel_pixels(&self, horizontal_pixels: f64, vertical_pixels: f64) -> crate::Result<()> {
        // Blitz's convention for the scroll direction is the inverse of the DOM's, which this
        // crate uses. So we negate the input to build the delta.
        self.send_wheel_event(BlitzWheelDelta::Pixels(
            -horizontal_pixels,
            -vertical_pixels,
        ))
    }

    fn send_wheel_event(&self, delta: BlitzWheelDelta) -> crate::Result<()> {
        if self.action_coords.is_some() || !self.is_hovered() {
            self.hover()?; // Blitz sends the wheel event to the currently hovered element.
        }
        let event = self.create_wheel_event(delta);
        let mut document = self.document.borrow_mut();
        document.handle_ui_event(blitz_traits::events::UiEvent::Wheel(event));
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    fn create_wheel_event(&self, delta: BlitzWheelDelta) -> BlitzWheelEvent {
        BlitzWheelEvent {
            delta,
            phase: BlitzWheelPhase::Moved,
            source: BlitzWheelSource::Wheel,
            coords: Self::to_pointer_coords(self.action_coords()),
            buttons: self.button_state.get(),
            mods: self.modifiers,
            element: Default::default(),
        }
    }

    fn is_hovered(&self) -> bool {
        let guard = self.document.borrow();
        let inner = guard.inner();
        let hovered_id = inner.get_hover_node_id();
        hovered_id.is_some_and(|hovered_id| {
            inner
                .node_chain(hovered_id)
                .contains(&self.node_id.into_raw_id(&inner))
        })
    }

    fn to_pointer_coords(coords: Coordinates) -> PointerCoords {
        PointerCoords {
            page_x: coords.page().x as f32,
            page_y: coords.page().y as f32,
            screen_x: coords.screen().x as f32,
            screen_y: coords.screen().y as f32,
            client_x: coords.client().x as f32,
            client_y: coords.client().y as f32,
        }
    }

    /// Dispatches an `input` event on this element with the given `text`.
    ///
    /// If this element accepts keyboard input (e.g., if it is an `<input>` or `<textarea>`
    /// element), then the text input will be processed by the `oninput` event handler.
    ///
    /// This does not respect the keyboard focus.
    pub(crate) fn input(&self, text: impl Into<String>) -> Result<(), TesterError> {
        let guard = self.document.borrow();
        let event = Event::new(
            Rc::new(PlatformEventData::new(synthetic_form_event(text, vec![]))),
            true,
        );
        drop(guard);
        self.send_event("input", event)
    }

    /// Sets the keyboard focus to this element.
    ///
    /// This means that keyboard focus events triggered through
    /// [DocumentTester::key_down][crate::DocumentTester::key_down] and
    /// [DocumentTester::key_up][crate::DocumentTester::key_up] will be routed through this element.
    pub fn focus(&self) -> crate::Result<()> {
        change_focus(self.document.borrow_mut(), self.node_id);
        Ok(())
    }

    /// Sends an event with the given `name` to this element.
    ///
    /// The event is registered with the Dioxus runtime. A subsequent call to
    /// [crate::DocumentTester::pump] causes the event handler to be invoked, if one is present.
    ///
    /// If no event handler is registered corresponding to the event `name`, then this method has no
    /// effect.
    ///
    /// This operates directly on the element, so that is is guaranteed to receive the event. This
    /// might not reflect how the element would respond in reality. For example, a click at the
    /// coordinates of a button which is behind a frost element will not reach the button. But this
    /// method behaves as though it would.
    ///
    /// The `event` parameter must contain a [PlatformEventData] with a payload corresponding to the
    /// specific event type. This method panics if the event payload has the wrong type.
    pub fn send_event(&self, name: &str, event: Event<PlatformEventData>) -> crate::Result<()> {
        let propagates = event.propagates();
        let Some(element_id) = self.get_element_id() else {
            return Err(TesterError::InteractionWithNonInteractiveElement(
                name.to_string(),
                self.outer_html(),
            ));
        };
        let document = self.document.borrow_mut();
        document
            .vdom
            .runtime()
            .handle_event(name, Event::new(event.data, propagates), element_id);
        DocumentTester::resolve_effects_and_styles(document, self.now);
        Ok(())
    }

    /// Returns a `String` consisting of the HTML of this element and all of its children.
    pub fn outer_html(&self) -> String {
        let guard = self.document.borrow();
        self.node_id.resolve(&guard.inner()).outer_html_pretty()
    }

    /// Returns a `String` consisting of the HTML of this element's children, not including this
    /// element itself.
    pub fn inner_html(&self) -> String {
        let guard = self.document.borrow();
        let inner_html_parts: Vec<_> = self
            .node_id
            .resolve(&guard.inner())
            .children
            .iter()
            .filter_map(|child_id| {
                guard
                    .inner()
                    .get_node(*child_id)
                    .map(|child| child.outer_html())
            })
            .collect();
        inner_html_parts.join("")
    }

    /// Returns the calculated [Coordinates] of the centre of this element.
    pub fn center(&self) -> Coordinates {
        self.coordinates_of(0.5, 0.5)
    }

    /// Returns the calculated [Coordinates] of the upper-left corner of this element.
    pub fn upper_left(&self) -> Coordinates {
        self.coordinates_of(0.0, 0.0)
    }

    /// Returns the calculated [Coordinates] of the upper-right corner of this element.
    pub fn upper_right(&self) -> Coordinates {
        self.coordinates_of(1.0, 0.0)
    }

    /// Returns the calculated [Coordinates] of the lower-left corner of this element.
    pub fn lower_left(&self) -> Coordinates {
        self.coordinates_of(0.0, 1.0)
    }

    /// Returns the calculated [Coordinates] of the lower-right corner of this element.
    pub fn lower_right(&self) -> Coordinates {
        self.coordinates_of(1.0, 1.0)
    }

    /// Returns the calculated [Coordinates] of the position given by `x_relative, y_relative`.
    ///
    /// The two parameters are in a coordinate system which places (0.0, 0.0) at the upper left of
    /// the element and (1.0, 1.0) at the lower right of the element. So, for example, (0.5, 0.5) is
    /// the centre and (0.1, 0.9) is near the lower left corner of the element.
    pub fn coordinates_of(&self, x_relative: f32, y_relative: f32) -> Coordinates {
        Self::to_coordinates(
            self.document.clone(),
            self.node_id,
            Point2D::new(x_relative, y_relative),
        )
    }

    fn to_coordinates(
        document: Rc<RefCell<DioxusDocument>>,
        node_id: NodeId,
        position: Point2D<f32, ElementFraction>,
    ) -> Coordinates {
        let guard = document.borrow();
        let document = guard.inner();
        let node = node_id.resolve(&document);
        let final_layout = node.final_layout();
        let resolved_point = node.absolute_position(
            position.x * final_layout.size.width + node.scroll_offset().x as f32,
            position.y * final_layout.size.height + node.scroll_offset().y as f32,
        );
        Coordinates::new(
            Self::to_point2d(resolved_point),
            Self::to_point2d(resolved_point),
            Self::to_point2d(resolved_point),
            Self::to_point2d(resolved_point),
        )
    }

    fn to_point2d<Space>(point: Point<f32>) -> Point2D<f64, Space> {
        Point2D::new(point.x as f64, point.y as f64)
    }

    /// Returns the calculated size of the border box of this element as a tuple (width, height) in
    /// screen pixels.
    ///
    /// The border box includes the element's padding and border. This is the same box which
    /// [`upper_left()`](Self::upper_left) and [`lower_right()`](Self::lower_right) span.
    pub fn size(&self) -> (f32, f32) {
        let guard = self.document.borrow();
        let document = guard.inner();
        let node = self.node_id.resolve(&document);
        let size = node.final_layout().size;
        (size.width, size.height)
    }

    fn get_element_id(&self) -> Option<ElementId> {
        let guard = self.document.borrow();
        get_element_id(&guard.inner(), self.node_id)
    }

    pub(crate) fn attribute(&self, arg: &str) -> Option<String> {
        let guard = self.document.borrow();
        self.node_id
            .resolve(&guard.inner())
            .element_data()?
            .attrs
            .iter()
            .find(|attr| *attr.name.local == *arg)
            .map(|attr| attr.value.clone())
    }

    pub(crate) fn has_focus(&self) -> bool {
        let document = self.document.borrow();
        let base_document = document.inner();
        let focus_node_id = base_document.get_focussed_node_id();
        let this_node_id = self.node_id.into_raw_id(&base_document);
        focus_node_id == Some(this_node_id)
    }

    pub(crate) fn focus_node_html(&self) -> Option<String> {
        let document = self.document.borrow();
        let base_document = document.inner();
        let focus_node_id = base_document.get_focussed_node_id()?;
        let focus_node = base_document.get_node(focus_node_id)?;
        Some(focus_node.outer_html_pretty())
    }

    fn action_coords(&self) -> Coordinates {
        if let Some(action_coords) = &self.action_coords {
            // Coordinates does not implement Clone, so we clone by hand.
            Coordinates::new(
                action_coords.screen(),
                action_coords.client(),
                action_coords.element(),
                action_coords.page(),
            )
        } else {
            self.center()
        }
    }

    /// Specifies that any pointer action on this element should occur at the given [Coordinates].
    pub fn at(self, coordinates: Coordinates) -> Self {
        Self {
            action_coords: Some(coordinates),
            ..self
        }
    }

    /// Specifies that any pointer action on this element, such as [`tap()`](Self::tap),
    /// [`pointer_down()`](Self::pointer_down) or [`mouse_down()`](Self::mouse_down), should use
    /// the given [MouseButton].
    ///
    /// By default, pointer actions use [MouseButton::Primary]. The value [MouseButton::Unknown] is
    /// not permitted.
    ///
    /// This has no effect on [`click()`](Self::click), which always dispatches a click with the
    /// primary button directly to the element.
    pub fn with_button(self, button: MouseButton) -> Self {
        assert_ne!(
            button,
            MouseButton::Unknown,
            "with_button: button must not be Unknown"
        );
        Self {
            trigger_button: to_blitz_button(button),
            ..self
        }
    }

    /// Specifies that any pointer action on this element, such as [`tap()`](Self::tap),
    /// [`pointer_down()`](Self::pointer_down) or [`mouse_down()`](Self::mouse_down), should occur
    /// with the given keyboard [Modifiers] applied.
    ///
    /// This replaces any existing modifiers. By default, no keyboard modifiers are applied.
    ///
    /// This does affect [`click()`](Self::click) and [`double_click()`][Self::double_click] as
    /// well.
    pub fn with_modifiers(self, modifiers: Modifiers) -> Self {
        Self { modifiers, ..self }
    }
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

impl std::fmt::Debug for ResolvedElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedElement")
            .field("node_id", &self.node_id)
            .finish()
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum NodeId {
    Root,
    Node(blitz_dom::NodeId),
}

impl NodeId {
    pub(crate) fn into_raw_id<T: Deref<Target = BaseDocument>>(
        self,
        document: &T,
    ) -> blitz_dom::NodeId {
        match self {
            NodeId::Root => document.root_node().id,
            NodeId::Node(node_id) => node_id,
        }
    }

    fn resolve<'doc, T: Deref<Target = BaseDocument> + 'doc>(
        self,
        document: &'doc T,
    ) -> &'doc Node {
        match self {
            NodeId::Root => document.root_element(),
            NodeId::Node(node_id) => document
                .get_node(node_id)
                .expect("Element must be attached"),
        }
    }
}

fn change_focus(mut guard: RefMut<DioxusDocument>, new_focus_node_id: NodeId) {
    let mut base_document = guard.inner_mut();
    let new_focus_id = new_focus_node_id.into_raw_id(&base_document);
    let old_focus_id = base_document.get_focussed_node_id();
    base_document.set_focus_to(new_focus_id);
    drop(base_document);
    if let Some(old_focus_id) = old_focus_id
        && let Some(element_id) = get_element_id(&guard.inner(), NodeId::Node(old_focus_id))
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
    if let Some(element_id) = get_element_id(&guard.inner(), new_focus_node_id) {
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

fn get_element_id(guard: &impl Deref<Target = BaseDocument>, node_id: NodeId) -> Option<ElementId> {
    let element_data = node_id.resolve(guard).element_data()?;
    let attr = element_data
        .attrs
        .iter()
        .find(|attr| *attr.name.local == *"data-dioxus-id")?;
    Some(ElementId::from_raw(attr.value.parse::<usize>().ok()?))
}

#[cfg(test)]
mod tests {
    use super::to_blitz_button;
    use crate::{
        MouseButton, Result, by_testid,
        matchers::{eq, inner_html},
        render,
    };
    use blitz_traits::events::MouseEventButton;
    use dioxus::html::{PointerInteraction, input_data::encode_mouse_button_set};
    use dioxus::prelude::*;
    use test_that::{matchers::containers::container_eq, prelude::TestResult, verify_that};

    #[tokio::test]
    async fn tap_invokes_each_event_handler() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut events = use_signal(Vec::<String>::new);
            rsx! {
                div {
                    "data-testid": "element",
                    onpointerover: move |_| events.write().push("pointerover".into()),
                    onpointerenter: move |_| events.write().push("pointerenter".into()),
                    onpointerdown: move |_| events.write().push("pointerdown".into()),
                    onpointerup: move |_| events.write().push("pointerup".into()),
                    onclick: move |_| events.write().push("click".into()),
                    {events.read().join(",")}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("element")).tap().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq(
                "pointerover,pointerenter,pointerdown,pointerup,click",
            )))
            .await
    }

    #[tokio::test]
    async fn tap_hits_element_offset_from_the_document_origin() -> Result<()> {
        // Regression test: pointer actions must hit-test at the element's absolute page
        // position (`Node::absolute_position`), not at its containing-block-relative
        // `final_layout().location`. The spacer pushes the target away from the document
        // origin (body margin), so the two coordinates differ; the 1px-tall target makes
        // the relative coordinates miss it entirely, so no handler fires.
        #[component]
        fn MyComponent() -> Element {
            let mut tapped = use_signal(|| false);
            rsx! {
                div { style: "height: 20px; width: 20px;" }
                div {
                    "data-testid": "target",
                    style: "height: 1px; width: 100px;",
                    onpointerdown: move |_| tapped.set(true),
                    {if tapped() { "tapped" } else { "" }}
                }
            }
        }
        let tester = render(MyComponent);

        tester.query(by_testid("target")).tap().await?;

        tester
            .query(by_testid("target"))
            .expect(inner_html(eq("tapped")))
            .await
    }

    #[tokio::test]
    async fn tap_at_dispatches_pointer_event_at_the_given_fraction_of_the_element() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut x = use_signal(|| 0.0f64);
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 200px; height: 20px;",
                    onpointerdown: move |evt| x.set(evt.client_coordinates().x),
                }
                div { "data-testid": "result", {format!("{:.0}", x())} }
            }
        }
        let tester = render(MyComponent);
        let expected_x = {
            let target = tester.query(by_testid("target")).immediately()?;
            target.upper_left().client().x + 0.9 * target.size().0 as f64
        };

        tester.query(by_testid("target")).at(0.9, 0.5).tap().await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq(format!("{:.0}", expected_x))))
            .await
    }

    /// Builds a component whose element records the names of the given events in the order in
    /// which they are dispatched.
    macro_rules! recording_component {
        ($($handler:ident => $name:literal),+ $(,)?) => {{
            #[component]
            fn MyComponent() -> Element {
                let mut events = use_signal(Vec::<String>::new);
                rsx! {
                    div {
                        "data-testid": "element",
                        style: "width: 100px; height: 100px",
                        $($handler: move |_| events.write().push($name.into()),)+
                        {events.read().join(",")}
                    }
                }
            }
            MyComponent
        }};
    }

    #[tokio::test]
    async fn pointer_cancel_dispatches_pointercancel_then_touchcancel() -> Result<()> {
        let tester = render(recording_component!(
            onpointercancel => "pointercancel",
            ontouchcancel => "touchcancel",
        ));
        tester.query(by_testid("element")).pointer_down().await?;

        tester.query(by_testid("element")).pointer_cancel().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointercancel,touchcancel")))
            .await
    }

    #[tokio::test]
    async fn pointer_cancel_ends_hover_of_the_touch() -> Result<()> {
        let tester = render(recording_component!(
            onpointerout => "pointerout",
            onpointerleave => "pointerleave",
        ));
        tester.query(by_testid("element")).pointer_down().await?;

        tester.query(by_testid("element")).pointer_cancel().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerout,pointerleave")))
            .await
    }

    #[tokio::test]
    async fn pointer_leave_dispatches_out_and_leave_events_after_hover() -> Result<()> {
        let tester = render(recording_component!(
            onpointerout => "pointerout",
            onmouseout => "mouseout",
            onpointerleave => "pointerleave",
            onmouseleave => "mouseleave",
        ));
        tester.query(by_testid("element")).hover().await?;

        tester.query(by_testid("element")).pointer_leave().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq(
                "pointerout,mouseout,pointerleave,mouseleave",
            )))
            .await
    }

    #[tokio::test]
    async fn pointer_leave_without_prior_hover_dispatches_nothing() -> Result<()> {
        let tester = render(recording_component!(
            onpointerout => "pointerout",
            onpointerleave => "pointerleave",
        ));

        tester.query(by_testid("element")).pointer_leave().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("")))
            .await
    }

    #[tokio::test]
    async fn mouse_down_dispatches_pointerdown_then_mousedown() -> Result<()> {
        let tester = render(recording_component!(
            onpointerdown => "pointerdown",
            onmousedown => "mousedown",
        ));

        tester.query(by_testid("element")).mouse_down().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown,mousedown")))
            .await
    }

    #[tokio::test]
    async fn pointer_down_does_not_dispatch_mousedown() -> Result<()> {
        let tester = render(recording_component!(
            onpointerdown => "pointerdown",
            onmousedown => "mousedown",
            ontouchstart => "touchstart",
        ));

        tester.query(by_testid("element")).pointer_down().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown,touchstart")))
            .await
    }

    #[tokio::test]
    async fn mouse_up_dispatches_pointerup_mouseup_then_click() -> Result<()> {
        let tester = render(recording_component!(
            onpointerup => "pointerup",
            onmouseup => "mouseup",
            onclick => "click",
        ));
        tester.query(by_testid("element")).mouse_down().await?;

        tester.query(by_testid("element")).mouse_up().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerup,mouseup,click")))
            .await
    }

    #[tokio::test]
    async fn double_click_dispatches_click_twice_then_dblclick_once() -> Result<()> {
        let tester = render(recording_component!(
            onclick => "click",
            ondoubleclick => "doubleclick",
        ));

        tester.query(by_testid("element")).double_click().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("click,click,doubleclick")))
            .await
    }

    #[tokio::test]
    async fn double_tap_dispatches_two_full_taps_then_doubleclick() -> Result<()> {
        let tester = render(recording_component!(
            onpointerdown => "pointerdown",
            onpointerup => "pointerup",
            onclick => "click",
            ondoubleclick => "doubleclick",
        ));

        tester.query(by_testid("element")).double_tap().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq(
                "pointerdown,pointerup,click,pointerdown,pointerup,click,doubleclick",
            )))
            .await
    }

    #[tokio::test]
    async fn move_mouse_to_dispatches_mousemove_at_the_given_fraction_of_the_element() -> Result<()>
    {
        #[component]
        fn MyComponent() -> Element {
            let mut x = use_signal(|| 0.0f64);
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 200px; height: 20px;",
                    onmousemove: move |evt| x.set(evt.client_coordinates().x),
                }
                div { "data-testid": "result", {format!("{:.0}", x())} }
            }
        }
        let tester = render(MyComponent);
        let expected_x = {
            let target = tester.query(by_testid("target")).immediately()?;
            target.upper_left().client().x + 0.9 * target.size().0 as f64
        };

        tester
            .query(by_testid("target"))
            .move_mouse_to(0.9, 0.5)
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq(format!("{:.0}", expected_x))))
            .await
    }

    /// Builds a component whose element records each given event as `name:bits`, where `bits` is
    /// the `MouseEvent.buttons` bitmask the handler observes (1 = primary, 2 = secondary).
    macro_rules! held_buttons_component {
        ($($handler:ident => $name:literal),+ $(,)?) => {{
            #[component]
            fn MyComponent() -> Element {
                let mut events = use_signal(Vec::<String>::new);
                rsx! {
                    div {
                        "data-testid": "element",
                        style: "width: 100px; height: 100px",
                        $($handler: move |e| {
                            let bits = encode_mouse_button_set(e.held_buttons());
                            events.write().push(format!("{}:{}", $name, bits))
                        },)+
                        {events.read().join(",")}
                    }
                }
            }
            MyComponent
        }};
    }

    #[tokio::test]
    async fn mouse_down_reports_primary_button_held() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerdown => "pointerdown",
            onmousedown => "mousedown",
        ));

        tester.query(by_testid("element")).mouse_down().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown:1,mousedown:1")))
            .await
    }

    #[tokio::test]
    async fn mouse_up_reports_no_button_held() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerup => "pointerup",
            onmouseup => "mouseup",
        ));
        tester.query(by_testid("element")).mouse_down().await?;

        tester.query(by_testid("element")).mouse_up().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerup:0,mouseup:0")))
            .await
    }

    #[tokio::test]
    async fn pointer_down_and_pointer_up_report_primary_button_held_then_released() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerdown => "pointerdown",
            onpointerup => "pointerup",
        ));
        let element = tester.query(by_testid("element"));

        element.pointer_down().await?;
        element.pointer_up().await?;

        element
            .expect(inner_html(eq("pointerdown:1,pointerup:0")))
            .await
    }

    #[tokio::test]
    async fn tap_reports_primary_button_held_on_down_and_none_on_up() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerdown => "pointerdown",
            onpointerup => "pointerup",
        ));

        tester.query(by_testid("element")).tap().await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown:1,pointerup:0")))
            .await
    }

    #[tokio::test]
    async fn move_mouse_to_reports_primary_button_held_after_mouse_down() -> Result<()> {
        let tester = render(held_buttons_component!(onmousemove => "mousemove"));
        let element = tester.query(by_testid("element"));
        element.mouse_down().await?;

        element.move_mouse_to(0.9, 0.5).await?;

        element.expect(inner_html(eq("mousemove:1"))).await
    }

    #[tokio::test]
    async fn move_mouse_to_reports_no_button_held_without_mouse_down() -> Result<()> {
        let tester = render(held_buttons_component!(onmousemove => "mousemove"));

        tester
            .query(by_testid("element"))
            .move_mouse_to(0.9, 0.5)
            .await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("mousemove:0")))
            .await
    }

    #[tokio::test]
    async fn hover_reports_no_button_held_after_mouse_up() -> Result<()> {
        let tester = render(held_buttons_component!(onmousemove => "mousemove"));
        let element = tester.query(by_testid("element"));
        element.mouse_down().await?;
        element.mouse_up().await?;

        element.hover().await?;

        element.expect(inner_html(eq("mousemove:0"))).await
    }

    #[tokio::test]
    async fn button_state_is_shared_between_elements_of_the_same_document() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut bits = use_signal(|| u16::MAX);
            rsx! {
                div { "data-testid": "source", style: "width: 100px; height: 100px" }
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onmousemove: move |e| bits.set(encode_mouse_button_set(e.held_buttons())),
                }
                div { "data-testid": "result", {bits().to_string()} }
            }
        }
        let tester = render(MyComponent);
        tester.query(by_testid("source")).mouse_down().await?;

        tester
            .query(by_testid("target"))
            .move_mouse_to(0.5, 0.5)
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("1")))
            .await
    }

    #[tokio::test]
    async fn finger_pointer_down_on_one_element_is_seen_by_pointer_move_on_another() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut bits = use_signal(|| u16::MAX);
            rsx! {
                div { "data-testid": "source", style: "width: 100px; height: 100px" }
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onpointermove: move |e| bits.set(encode_mouse_button_set(e.held_buttons())),
                }
                div { "data-testid": "result", {bits().to_string()} }
            }
        }
        let tester = render(MyComponent);
        tester.query(by_testid("source")).pointer_down().await?;

        tester
            .query(by_testid("target"))
            .move_pointer_to(0.5, 0.5)
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("1")))
            .await
    }

    #[tokio::test]
    async fn pointer_up_on_one_element_releases_pointer_down_on_another() -> Result<()> {
        // The release on the target must clear the button pressed on the source: when the source
        // is next hovered, it must report no button held.
        #[component]
        fn MyComponent() -> Element {
            let mut events = use_signal(Vec::<String>::new);
            rsx! {
                div {
                    "data-testid": "source",
                    style: "width: 100px; height: 100px",
                    onmousemove: move |e| {
                        let bits = encode_mouse_button_set(e.held_buttons());
                        events.write().push(format!("source-mousemove:{bits}"))
                    },
                }
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onpointerup: move |e| {
                        let bits = encode_mouse_button_set(e.held_buttons());
                        events.write().push(format!("target-pointerup:{bits}"))
                    },
                }
                div { "data-testid": "result", {events.read().join(",")} }
            }
        }
        let tester = render(MyComponent);
        tester.query(by_testid("source")).pointer_down().await?;
        tester.query(by_testid("target")).pointer_up().await?;

        tester.query(by_testid("source")).hover().await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("target-pointerup:0,source-mousemove:0")))
            .await
    }

    #[tokio::test]
    async fn pointer_cancel_reports_and_leaves_no_button_held() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointercancel => "pointercancel",
            onmousemove => "mousemove",
        ));
        let element = tester.query(by_testid("element"));
        element.pointer_down().await?;
        element.pointer_cancel().await?;

        element.hover().await?;

        element
            .expect(inner_html(eq("pointercancel:0,mousemove:0")))
            .await
    }

    #[tokio::test]
    async fn trigger_button_can_be_set_for_pointer_down_using_with_button_method() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut trigger_button = use_signal(String::new);
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onpointerdown: move |e| {
                        trigger_button.set(format!("{:?}", e.trigger_button()));
                    },
                }
                div { "data-testid": "result", {trigger_button} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_button(MouseButton::Secondary)
            .pointer_down()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("Some(Secondary)")))
            .await
    }

    #[tokio::test]
    async fn trigger_button_can_be_set_for_pointer_up_using_with_button_method() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut trigger_button = use_signal(String::new);
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onpointerup: move |e| {
                        trigger_button.set(format!("{:?}", e.trigger_button()));
                    },
                }
                div { "data-testid": "result", {trigger_button} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_button(MouseButton::Secondary)
            .pointer_up()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("Some(Secondary)")))
            .await
    }

    #[tokio::test]
    async fn contextmenu_should_fire_on_tap_with_secondary_button() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut result = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    oncontextmenu: move |_| {
                        result.set("oncontextmenu fired");
                    },
                }
                div { "data-testid": "result", {result} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_button(MouseButton::Secondary)
            .tap()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("oncontextmenu fired")))
            .await
    }

    #[tokio::test]
    async fn mouse_down_with_secondary_button_reports_secondary_button_held() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerdown => "pointerdown",
            onmousedown => "mousedown",
        ));

        tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary)
            .mouse_down()
            .await?;

        // `MouseEvent.buttons`: 2 is the secondary button, 1 the primary button.
        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown:2,mousedown:2")))
            .await
    }

    #[tokio::test]
    async fn move_mouse_to_after_secondary_mouse_down_reports_secondary_button_held() -> Result<()>
    {
        let tester = render(held_buttons_component!(onmousemove => "mousemove"));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.mouse_down().await?;

        element.move_mouse_to(0.9, 0.5).await?;

        element.expect(inner_html(eq("mousemove:2"))).await
    }

    #[tokio::test]
    async fn releasing_secondary_button_keeps_primary_button_held() -> Result<()> {
        let tester = render(held_buttons_component!(
            onpointerdown => "pointerdown",
            onpointerup => "pointerup",
        ));
        let primary = tester.query(by_testid("element"));
        let secondary = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);

        primary.mouse_down().await?;
        secondary.mouse_down().await?;
        secondary.mouse_up().await?;

        // Both buttons are held after the second press (1 | 2 = 3). Releasing the secondary
        // button leaves only the primary button held.
        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("pointerdown:1,pointerdown:3,pointerup:1")))
            .await
    }

    /// Builds a component whose element records each given event as `name:button`, where `button`
    /// is the `trigger_button()` the handler observes.
    macro_rules! trigger_button_component {
        ($($handler:ident => $name:literal),+ $(,)?) => {{
            #[component]
            fn MyComponent() -> Element {
                let mut events = use_signal(Vec::<String>::new);
                rsx! {
                    div {
                        "data-testid": "element",
                        style: "width: 100px; height: 100px",
                        $($handler: move |e| {
                            events.write().push(format!("{}:{:?}", $name, e.trigger_button()))
                        },)+
                        {events.read().join(",")}
                    }
                }
            }
            MyComponent
        }};
    }

    // On a real device, `button` identifies the button which changed state, so only presses and
    // releases carry a non-primary button. Other events report `Primary`, the default, as the
    // pointer events from `blitz-shell` do.

    #[tokio::test]
    async fn hover_with_secondary_button_reports_primary_trigger_button() -> Result<()> {
        let tester = render(trigger_button_component!(onmousemove => "mousemove"));

        tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary)
            .hover()
            .await?;

        tester
            .query(by_testid("element"))
            .expect(inner_html(eq("mousemove:Some(Primary)")))
            .await
    }

    #[tokio::test]
    async fn move_mouse_to_with_secondary_button_reports_primary_trigger_button_on_move()
    -> Result<()> {
        let tester = render(trigger_button_component!(
            onmousedown => "mousedown",
            onmousemove => "mousemove",
        ));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.mouse_down().await?;

        element.move_mouse_to(0.9, 0.5).await?;

        element
            .expect(inner_html(eq(
                "mousedown:Some(Secondary),mousemove:Some(Primary)",
            )))
            .await
    }

    #[tokio::test]
    async fn move_pointer_to_with_secondary_button_reports_primary_trigger_button_on_move()
    -> Result<()> {
        let tester = render(trigger_button_component!(
            onpointerdown => "pointerdown",
            onpointermove => "pointermove",
        ));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.pointer_down().await?;

        element.move_pointer_to(0.9, 0.5).await?;

        element
            .expect(inner_html(eq(
                "pointerdown:Some(Secondary),pointermove:Some(Primary)",
            )))
            .await
    }

    #[tokio::test]
    async fn pointer_leave_with_secondary_button_reports_primary_trigger_button() -> Result<()> {
        let tester = render(trigger_button_component!(
            onpointerleave => "pointerleave",
            onmouseleave => "mouseleave",
        ));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.hover().await?;

        element.pointer_leave().await?;

        element
            .expect(inner_html(eq(
                "pointerleave:Some(Primary),mouseleave:Some(Primary)",
            )))
            .await
    }

    #[tokio::test]
    async fn pointer_cancel_with_secondary_button_reports_primary_trigger_button() -> Result<()> {
        let tester = render(trigger_button_component!(onpointercancel => "pointercancel"));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.pointer_down().await?;

        element.pointer_cancel().await?;

        element
            .expect(inner_html(eq("pointercancel:Some(Primary)")))
            .await
    }

    #[test]
    fn to_blitz_button_maps_each_dioxus_button_to_its_blitz_counterpart() -> TestResult<()> {
        let converted: Vec<_> = [
            MouseButton::Primary,
            MouseButton::Secondary,
            MouseButton::Auxiliary,
            MouseButton::Fourth,
            MouseButton::Fifth,
        ]
        .into_iter()
        .map(to_blitz_button)
        .collect();

        verify_that!(
            converted,
            container_eq(vec![
                MouseEventButton::Main,
                MouseEventButton::Secondary,
                MouseEventButton::Auxiliary,
                MouseEventButton::Fourth,
                MouseEventButton::Fifth,
            ])
        )
    }

    #[test]
    #[should_panic(expected = "to_blitz_button: button must not be Unknown")]
    fn to_blitz_button_panics_when_button_is_unknown() {
        to_blitz_button(MouseButton::Unknown);
    }

    #[tokio::test]
    async fn modifiers_can_be_set_for_pointer_down_using_with_modifiers_method() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut result = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onpointerdown: move |e| {
                        if e.modifiers().shift() {
                            result.set("shift held");
                        }
                    },
                }
                div { "data-testid": "result", {result} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_modifiers(Modifiers::SHIFT)
            .pointer_down()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("shift held")))
            .await
    }

    #[tokio::test]
    async fn modifiers_can_be_set_for_click_using_with_modifiers_method() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut result = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    onclick: move |e| {
                        if e.modifiers().shift() {
                            result.set("shift held");
                        }
                    },
                }
                div { "data-testid": "result", {result} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_modifiers(Modifiers::SHIFT)
            .click()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("shift held")))
            .await
    }

    #[tokio::test]
    async fn modifiers_can_be_set_for_double_click_using_with_modifiers_method() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut result = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "target",
                    style: "width: 100px; height: 100px",
                    ondoubleclick: move |e| {
                        if e.modifiers().shift() {
                            result.set("shift held");
                        }
                    },
                }
                div { "data-testid": "result", {result} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("target"))
            .with_modifiers(Modifiers::SHIFT)
            .double_click()
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("shift held")))
            .await
    }

    // Wheel tests. Wheel deltas given to `wheel_lines` and `wheel_pixels` use the DOM convention:
    // positive `y` scrolls down and positive `x` scrolls right. The underlying runtime uses the
    // opposite sign, so handlers observe the negated delta, as they do on a real device.

    fn describe_delta(delta: dioxus::html::geometry::WheelDelta) -> String {
        use dioxus::html::geometry::WheelDelta;
        // Adding 0.0 turns a negated zero (-0.0) into 0.0 so that it formats as "0".
        match delta {
            WheelDelta::Lines(v) => format!("lines({},{})", v.x + 0.0, v.y + 0.0),
            WheelDelta::Pixels(v) => format!("pixels({},{})", v.x + 0.0, v.y + 0.0),
            WheelDelta::Pages(v) => format!("pages({},{})", v.x + 0.0, v.y + 0.0),
        }
    }

    /// A 100x100 scroll container with 1000x1000 of content. It records its `wheel` and `scroll`
    /// events in the element `log` and counts its `mousemove` events in the element `moves`.
    #[component]
    fn Scroller() -> Element {
        let mut log = use_signal(Vec::<String>::new);
        let mut moves = use_signal(|| 0);
        rsx! {
            div {
                "data-testid": "scroller",
                style: "width: 100px; height: 100px; overflow: scroll;",
                onmousemove: move |_| moves += 1,
                onwheel: move |e| log.write().push(format!("wheel:{}", describe_delta(e.delta()))),
                onscroll: move |e| {
                    log.write().push(format!("scroll:{},{}", e.scroll_top(), e.scroll_left()))
                },
                div { style: "width: 1000px; height: 1000px;" }
            }
            div { "data-testid": "log", {log.read().join(" ")} }
            div { "data-testid": "moves", {moves.to_string()} }
        }
    }

    #[tokio::test]
    async fn wheel_lines_dispatches_wheel_then_scroll_events_scrolling_down_20px_per_line()
    -> Result<()> {
        let tester = render(Scroller);

        tester
            .query(by_testid("scroller"))
            .wheel_lines(0.0, 3.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:lines(0,-3) scroll:60,0")))
            .await
    }

    #[tokio::test]
    async fn wheel_pixels_scrolls_down_by_the_given_number_of_pixels() -> Result<()> {
        let tester = render(Scroller);

        tester
            .query(by_testid("scroller"))
            .wheel_pixels(0.0, 50.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:pixels(0,-50) scroll:50,0")))
            .await
    }

    #[tokio::test]
    async fn wheel_with_negative_y_scrolls_back_up() -> Result<()> {
        let tester = render(Scroller);
        let scroller = tester.query(by_testid("scroller"));
        scroller.wheel_lines(0.0, 3.0).await?;

        scroller.wheel_lines(0.0, -1.0).await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq(
                "wheel:lines(0,-3) scroll:60,0 wheel:lines(0,1) scroll:40,0",
            )))
            .await
    }

    #[tokio::test]
    async fn wheel_with_positive_x_scrolls_right() -> Result<()> {
        let tester = render(Scroller);

        tester
            .query(by_testid("scroller"))
            .wheel_lines(2.0, 0.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:lines(-2,0) scroll:0,40")))
            .await
    }

    #[tokio::test]
    async fn wheel_at_the_scroll_limit_dispatches_wheel_but_not_scroll() -> Result<()> {
        let tester = render(Scroller);

        // The container is already scrolled to the top, so scrolling up cannot move it.
        tester
            .query(by_testid("scroller"))
            .wheel_lines(0.0, -3.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:lines(0,3)")))
            .await
    }

    #[tokio::test]
    async fn wheel_on_non_scrollable_child_scrolls_scrollable_ancestor() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut log = use_signal(String::new);
            rsx! {
                div {
                    style: "width: 100px; height: 100px; overflow-y: scroll;",
                    onscroll: move |e| log.set(format!("scroll:{}", e.scroll_top())),
                    div { "data-testid": "child", style: "height: 50px;" }
                    div { style: "height: 1000px;" }
                }
                div { "data-testid": "log", {log} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("child"))
            .wheel_lines(0.0, 3.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("scroll:60")))
            .await
    }

    #[tokio::test]
    async fn wheel_moves_the_mouse_over_the_element_first() -> Result<()> {
        let tester = render(Scroller);

        tester
            .query(by_testid("scroller"))
            .wheel_lines(0.0, 3.0)
            .await?;

        tester
            .query(by_testid("moves"))
            .expect(inner_html(eq("1")))
            .await
    }

    #[tokio::test]
    async fn wheel_does_not_move_the_mouse_again_when_it_is_already_over_the_element() -> Result<()>
    {
        let tester = render(Scroller);
        let scroller = tester.query(by_testid("scroller"));
        scroller.hover().await?;

        scroller.wheel_lines(0.0, 3.0).await?;

        tester
            .query(by_testid("moves"))
            .expect(inner_html(eq("1")))
            .await?;
        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:lines(0,-3) scroll:60,0")))
            .await
    }

    #[tokio::test]
    async fn wheel_respects_modifiers_set_with_with_modifiers() -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut result = use_signal(|| "");
            rsx! {
                div {
                    "data-testid": "scroller",
                    style: "width: 100px; height: 100px; overflow-y: scroll;",
                    onwheel: move |e| {
                        if e.modifiers().ctrl() {
                            result.set("ctrl held");
                        }
                    },
                    div { style: "height: 1000px;" }
                }
                div { "data-testid": "result", {result} }
            }
        }
        let tester = render(MyComponent);

        tester
            .query(by_testid("scroller"))
            .with_modifiers(Modifiers::CONTROL)
            .wheel_lines(0.0, 3.0)
            .await?;

        tester
            .query(by_testid("result"))
            .expect(inner_html(eq("ctrl held")))
            .await
    }

    #[tokio::test]
    async fn coordinates_of_a_scrolled_element_do_not_depend_on_its_own_scroll_offset()
    -> TestResult<()> {
        let tester = render(Scroller);
        let scroller = tester.query(by_testid("scroller"));
        let corners_and_centre = |element: &super::ResolvedElement| {
            [
                element.upper_left(),
                element.center(),
                element.lower_right(),
            ]
            .map(|c| (c.page().x, c.page().y))
        };
        let before = corners_and_centre(&scroller.immediately()?);

        scroller.wheel_lines(0.0, 3.0).await?;

        // Verify that the element did scroll, so that the comparison below is meaningful.
        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("wheel:lines(0,-3) scroll:60,0")))
            .await?;
        let after = corners_and_centre(&scroller.immediately()?);
        verify_that!(after, eq(before))
    }

    #[tokio::test]
    async fn wheel_with_at_is_dispatched_to_the_element_at_that_position_when_a_descendant_is_hovered()
    -> Result<()> {
        #[component]
        fn MyComponent() -> Element {
            let mut log = use_signal(Vec::<&'static str>::new);
            rsx! {
                div {
                    "data-testid": "scroller",
                    style: "width: 100px; height: 100px; overflow: scroll;",
                    div {
                        "data-testid": "top",
                        style: "height: 50px;",
                        onwheel: move |_| log.write().push("top"),
                    }
                    div {
                        "data-testid": "bottom",
                        style: "height: 950px;",
                        onwheel: move |_| log.write().push("bottom"),
                    }
                }
                div { "data-testid": "log", {log.read().join(",")} }
            }
        }
        let tester = render(MyComponent);
        // The mouse is over a descendant of the scroller, but not at the position given below.
        tester.query(by_testid("top")).hover().await?;

        tester
            .query(by_testid("scroller"))
            .at(0.5, 0.9)
            .wheel_lines(0.0, 3.0)
            .await?;

        tester
            .query(by_testid("log"))
            .expect(inner_html(eq("bottom")))
            .await
    }

    #[tokio::test]
    async fn wheel_reports_primary_button_held_after_mouse_down() -> Result<()> {
        let tester = render(held_buttons_component!(onwheel => "wheel"));
        let element = tester.query(by_testid("element"));
        element.mouse_down().await?;

        element.wheel_lines(0.0, 3.0).await?;

        element.expect(inner_html(eq("wheel:1"))).await
    }

    #[tokio::test]
    async fn wheel_reports_secondary_button_held_after_secondary_mouse_down() -> Result<()> {
        let tester = render(held_buttons_component!(onwheel => "wheel"));
        let element = tester
            .query(by_testid("element"))
            .with_button(MouseButton::Secondary);
        element.mouse_down().await?;

        element.wheel_lines(0.0, 3.0).await?;

        element.expect(inner_html(eq("wheel:2"))).await
    }

    #[tokio::test]
    async fn size_of_element_with_padding_and_border_spans_from_upper_left_to_lower_right()
    -> TestResult<()> {
        // The border box is 160x160: 100 content + 2 * 20 padding + 2 * 10 border.
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "element",
                    style: "box-sizing: content-box; width: 100px; height: 100px; \
                            padding: 20px; border: 10px solid black;",
                }
            }
        }
        let tester = render(MyComponent);
        let element = tester.query(by_testid("element")).immediately()?;
        let upper_left = element.upper_left().page();
        let lower_right = element.lower_right().page();

        let (width, height) = element.size();

        verify_that!(
            (width, height),
            eq((
                (lower_right.x - upper_left.x) as f32,
                (lower_right.y - upper_left.y) as f32
            ))
        )?;
        verify_that!((width, height), eq((160.0, 160.0)))
    }

    #[tokio::test]
    async fn center_and_lower_right_of_element_with_padding_and_border_span_the_border_box()
    -> TestResult<()> {
        // The border box is 160x160: 100 content + 2 * 20 padding + 2 * 10 border.
        #[component]
        fn MyComponent() -> Element {
            rsx! {
                div {
                    "data-testid": "element",
                    style: "box-sizing: content-box; width: 100px; height: 100px; \
                            padding: 20px; border: 10px solid black;",
                }
            }
        }
        let tester = render(MyComponent);
        let element = tester.query(by_testid("element")).immediately()?;
        let upper_left = element.upper_left().page();

        let center = element.center().page();
        let lower_right = element.lower_right().page();

        verify_that!(
            (
                center.x - upper_left.x,
                center.y - upper_left.y,
                lower_right.x - upper_left.x,
                lower_right.y - upper_left.y
            ),
            eq((80.0, 80.0, 160.0, 160.0))
        )
    }
}
