use super::{
    document::{Assets, TestDocument},
    driver::Driver,
    element_handle,
};
use crate::{
    TesterError,
    backend::{AriaTree, Backend, NodeHandle, PointerAction, PointerKind, WheelAction, WheelDelta},
};
use dioxus::core::{Event, VirtualDom};
use dioxus_html::{
    Key, Modifiers, NamedKey, PlatformEventData,
    geometry::{Coordinates, euclid::Point2D},
    input_data::MouseButton,
};
use std::cell::{Cell, RefCell};
use wasm_bindgen::JsCast;
use web_sys::Element;

/// A [Backend] which mounts the app in the page of the browser the test runs in.
pub struct WebBackend {
    driver: Driver,
    /// The element under the (simulated) mouse pointer.
    hovered: RefCell<Option<Element>>,
    /// The scripts and stylesheets the test registered.
    assets: Assets,
    /// The `buttons` bit mask of the held buttons.
    buttons: Cell<u16>,
    /// The time and client position of the previous primary pointer down.
    last_pointer_down: Cell<Option<(f64, f64, f64)>>,
    /// The consecutive primary click count, using Blitz's 500ms/2px rule.
    click_count: Cell<u32>,
}

impl WebBackend {
    /// Creates a backend which mounts the app from `virtual_dom` in the browser test page.
    pub fn new(virtual_dom: VirtualDom) -> Self {
        // `document::eval`, `document::Script` and friends need a document to talk to, which
        // `dioxus-web` provides when it launches an app. Without one they do nothing.
        let assets = Assets::default();
        virtual_dom.provide_root_context(std::rc::Rc::new(TestDocument::new(assets.clone()))
            as std::rc::Rc<dyn dioxus::document::Document>);
        Self {
            assets,
            driver: Driver::new(virtual_dom),
            hovered: RefCell::new(None),
            buttons: Cell::new(0),
            last_pointer_down: Cell::new(None),
            click_count: Cell::new(0),
        }
    }
}

impl Backend for WebBackend {
    fn build(&self, window_size: (u32, u32)) {
        self.driver.build(window_size);
    }

    fn provide_root_context(&self, provide: &dyn Fn(&VirtualDom)) {
        self.driver.with_vdom(provide);
    }

    fn register_asset(&self, name: &str, contents: &str) {
        self.assets.borrow_mut().register(name, contents);
    }

    fn pump(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + '_>> {
        Box::pin(self.driver.wait_and_render())
    }

    fn settle(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + '_>> {
        // Scripts and default actions such as scrolling can complete outside the virtual DOM.
        // Yield through a rendering frame and then a task so their events are delivered before
        // the next simulated action; otherwise the browser can coalesce consecutive scrolls.
        Box::pin(async move {
            gloo_timers::future::sleep(std::time::Duration::ZERO).await;
            let frame = js_sys::Promise::new(&mut |resolve, _reject| {
                web_sys::window()
                    .unwrap()
                    .request_animation_frame(&resolve)
                    .unwrap();
            });
            let _ = wasm_bindgen_futures::JsFuture::from(frame).await;
            gloo_timers::future::sleep(std::time::Duration::ZERO).await;
            self.driver.drain();
        })
    }

    fn advance_time(&self, _duration: std::time::Duration) -> crate::Result<()> {
        Err(TesterError::Unsupported(
            "advance_time: the browser has no simulated clock",
        ))
    }

    fn key_down(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        let not_prevented = self.key_event("keydown", &key, modifiers);
        if not_prevented
            && !modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META)
        {
            match key {
                Key::Named(NamedKey::Tab) => self.move_focus(modifiers.contains(Modifiers::SHIFT)),
                Key::Named(NamedKey::Enter) => self.activate_focused(true),
                _ => {}
            }
        }
        self.driver.drain();
        Ok(())
    }

    fn key_up(&self, key: Key, modifiers: Modifiers) -> crate::Result<()> {
        let not_prevented = self.key_event("keyup", &key, modifiers);
        if not_prevented
            && matches!(&key, Key::Character(c) if c == " ")
            && !modifiers.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::META)
        {
            self.activate_focused(false);
        }
        self.driver.drain();
        Ok(())
    }

    fn root(&self) -> NodeHandle {
        element_handle(self.driver.mount().clone())
    }

    fn root_element_html(&self) -> String {
        super::WebNode::Element(self.driver.mount().clone()).outer_html_pretty()
    }

    fn validate_selector(&self, css: &str) -> Result<(), TesterError> {
        // `querySelector` throws a SyntaxError for an invalid selector.
        self.driver
            .mount()
            .query_selector(css)
            .map(|_| ())
            .map_err(|_| TesterError::InvalidCssSelector(format!("Invalid CSS selector `{css}`")))
    }

    fn select_first(&self, scope: &NodeHandle, css: &str) -> Option<NodeHandle> {
        let found = self.element(scope).query_selector(css).ok().flatten();
        found.map(element_handle)
    }

    fn select_all(&self, scope: &NodeHandle, css: &str) -> Vec<NodeHandle> {
        let Ok(list) = self.element(scope).query_selector_all(css) else {
            return Vec::new();
        };
        (0..list.length())
            .filter_map(|i| list.item(i))
            .filter_map(|node| node.dyn_into::<Element>().ok())
            .map(element_handle)
            .collect()
    }

    fn aria_tree(&self) -> crate::Result<AriaTree> {
        Ok(super::accessibility::build(
            self.driver.mount(),
            self.document().active_element(),
        ))
    }

    fn root_element(&self) -> NodeHandle {
        self.root()
    }

    fn outer_html(&self, node: &NodeHandle) -> String {
        node.downcast_ref::<super::WebNode>()
            .expect("the handle comes from a different backend")
            .outer_html_pretty()
    }

    fn inner_html(&self, node: &NodeHandle) -> String {
        node.downcast_ref::<super::WebNode>()
            .expect("the handle comes from a different backend")
            .inner_html()
    }

    fn attribute(&self, node: &NodeHandle, name: &str) -> Option<String> {
        node.downcast_ref::<super::WebNode>()
            .expect("the handle comes from a different backend")
            .attribute(name)
    }

    fn value(&self, node: &NodeHandle) -> Option<String> {
        let element = node
            .downcast_ref::<super::WebNode>()
            .expect("the handle comes from a different backend")
            .element()?;
        if let Some(input_element) = element.dyn_ref::<web_sys::HtmlInputElement>() {
            Some(input_element.value())
        } else if let Some(textarea_element) = element.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            Some(textarea_element.value())
        } else {
            None
        }
    }

    fn has_focus(&self, node: &NodeHandle) -> bool {
        self.document()
            .active_element()
            .is_some_and(|active| active.is_same_node(Some(self.element(node))))
    }

    fn focus_node_html(&self) -> Option<String> {
        let document = self.document();
        let active = document.active_element()?;
        // With nothing focused, the browser reports <body> as the active element.
        let body = document.body();
        let body: Option<&web_sys::Node> = body.as_ref().map(|body| body.unchecked_ref());
        (!active.is_same_node(body)).then(|| super::WebNode::Element(active).outer_html_pretty())
    }

    fn is_hovered(&self, node: &NodeHandle) -> bool {
        self.hovered
            .borrow()
            .as_ref()
            .is_some_and(|hovered| self.element(node).contains(Some(hovered)))
    }

    fn size(&self, node: &NodeHandle) -> (f32, f32) {
        let rect = self.element(node).get_bounding_client_rect();
        (rect.width() as f32, rect.height() as f32)
    }

    fn coordinates_of(&self, node: &NodeHandle, x_relative: f32, y_relative: f32) -> Coordinates {
        let rect = self.element(node).get_bounding_client_rect();
        let client = Point2D::<f64, ()>::new(
            rect.left() + x_relative as f64 * rect.width(),
            rect.top() + y_relative as f64 * rect.height(),
        );
        let window = web_sys::window().unwrap();
        let page = Point2D::<f64, ()>::new(
            client.x + window.scroll_x().unwrap_or(0.0),
            client.y + window.scroll_y().unwrap_or(0.0),
        );
        Coordinates::new(
            client.cast_unit(),
            client.cast_unit(),
            client.cast_unit(),
            page.cast_unit(),
        )
    }

    fn click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()> {
        self.interactive_id(node, "click")?;
        self.element(node)
            .dispatch_event(&self.click_event(modifiers))
            .unwrap();
        self.driver.drain();
        Ok(())
    }

    fn double_click(&self, node: &NodeHandle, modifiers: Modifiers) -> crate::Result<()> {
        self.interactive_id(node, "click")?;
        let element = self.element(node);
        element
            .dispatch_event(&self.click_event(modifiers))
            .unwrap();
        element
            .dispatch_event(&self.click_event(modifiers))
            .unwrap();
        let init = web_sys::MouseEventInit::new();
        init.set_bubbles(true);
        Self::mods(modifiers, &init);
        let double =
            web_sys::MouseEvent::new_with_mouse_event_init_dict("dblclick", &init).unwrap();
        element.dispatch_event(&double).unwrap();
        self.driver.drain();
        Ok(())
    }

    fn send_pointer_event(&self, action: PointerAction) -> crate::Result<()> {
        let target = self.hit_test(&action.coords);
        let button = Self::button_number(action.button);
        let bit = Self::button_bit(action.button);
        match action.kind {
            PointerKind::Tap => {
                self.enter(&target, &action, true);
                self.record_pointer_down(&action);
                self.buttons.set(self.buttons.get() | bit);
                if self.fire(&target, "pointerdown", &action, true, button) {
                    self.fire_touch(&target, "touchstart", &action);
                }
                self.buttons.set(self.buttons.get() & !bit);
                if self.fire(&target, "pointerup", &action, true, button) {
                    self.fire_touch(&target, "touchend", &action);
                }
                self.fire_click(&target, &action, true, button);
            }
            PointerKind::FingerDown => {
                self.enter(&target, &action, true);
                self.record_pointer_down(&action);
                self.buttons.set(self.buttons.get() | bit);
                if self.fire(&target, "pointerdown", &action, true, button) {
                    self.fire_touch(&target, "touchstart", &action);
                }
            }
            PointerKind::FingerUp => {
                self.buttons.set(self.buttons.get() & !bit);
                if self.fire(&target, "pointerup", &action, true, button) {
                    self.fire_touch(&target, "touchend", &action);
                }
            }
            PointerKind::FingerMove => {
                if self.fire(&target, "pointermove", &action, true, 0) {
                    self.fire_touch(&target, "touchmove", &action);
                }
            }
            PointerKind::FingerCancel => {
                self.buttons.set(self.buttons.get() & !bit);
                if self.fire(&target, "pointercancel", &action, true, 0) {
                    self.fire_touch(&target, "touchcancel", &action);
                }
                self.leave_events(&target, &action, true);
                *self.hovered.borrow_mut() = None;
            }
            PointerKind::MouseDown => {
                self.enter(&target, &action, false);
                self.record_pointer_down(&action);
                self.buttons.set(self.buttons.get() | bit);
                self.fire(&target, "pointerdown", &action, false, button);
                self.fire(&target, "mousedown", &action, false, button);
            }
            PointerKind::MouseUp => {
                self.buttons.set(self.buttons.get() & !bit);
                self.fire(&target, "pointerup", &action, false, button);
                self.fire(&target, "mouseup", &action, false, button);
                self.fire_click(&target, &action, false, button);
            }
            PointerKind::MouseMove => {
                self.enter(&target, &action, false);
                self.fire(&target, "pointermove", &action, false, 0);
                self.fire(&target, "mousemove", &action, false, 0);
            }
            PointerKind::MouseLeave => {
                let hovered = self.hovered.borrow_mut().take();
                if let Some(hovered) = hovered {
                    self.leave_events(&hovered, &action, false);
                }
            }
        }
        self.driver.drain();
        Ok(())
    }

    fn send_wheel_event(&self, action: WheelAction) -> crate::Result<()> {
        let target = self.hit_test(&action.coords);
        let (x, y, mode) = match action.delta {
            WheelDelta::Lines(x, y) => (x, y, 1),
            WheelDelta::Pixels(x, y) => (x, y, 0),
        };
        let client = action.coords.client();
        let init = web_sys::WheelEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        init.set_client_x(client.x.round() as i32);
        init.set_client_y(client.y.round() as i32);
        init.set_buttons(self.buttons.get());
        init.set_delta_x(-x);
        init.set_delta_y(-y);
        init.set_delta_mode(mode);
        init.set_ctrl_key(action.modifiers.contains(Modifiers::CONTROL));
        init.set_shift_key(action.modifiers.contains(Modifiers::SHIFT));
        init.set_alt_key(action.modifiers.contains(Modifiers::ALT));
        init.set_meta_key(action.modifiers.contains(Modifiers::META));
        let event = web_sys::WheelEvent::new_with_event_init_dict("wheel", &init).unwrap();
        let not_prevented = target.dispatch_event(&event).unwrap();
        self.driver.drain();
        if not_prevented {
            Self::scroll_by(&target, action.delta);
        }
        Ok(())
    }

    fn focus(&self, node: &NodeHandle) -> crate::Result<()> {
        if let Some(element) = self.element(node).dyn_ref::<web_sys::HtmlElement>() {
            element.focus().unwrap();
        }
        self.driver.drain();
        Ok(())
    }

    fn input(&self, node: &NodeHandle, text: String) -> crate::Result<()> {
        let element = self.element(node);
        let mut names: &[&str] = &["input"];
        if let Some(input) = element.dyn_ref::<web_sys::HtmlInputElement>() {
            input.set_value(&text);
        } else if let Some(area) = element.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            area.set_value(&text);
        } else if let Some(select) = element.dyn_ref::<web_sys::HtmlSelectElement>() {
            select.set_value(&text);
            // A user who chooses an option fires `change` as well as `input`.
            names = &["input", "change"];
        } else if element
            .dyn_ref::<web_sys::HtmlElement>()
            .is_some_and(|element| element.is_content_editable())
        {
            set_editable_text(element, &text);
        }
        let init = web_sys::EventInit::new();
        init.set_bubbles(true);
        for name in names {
            let event = web_sys::Event::new_with_event_init_dict(name, &init).unwrap();
            element.dispatch_event(&event).unwrap();
        }
        self.driver.drain();
        Ok(())
    }

    fn send_event(
        &self,
        node: &NodeHandle,
        name: &str,
        event: Event<PlatformEventData>,
    ) -> crate::Result<()> {
        let propagates = event.propagates();
        let id = self.interactive_id(node, name)?;
        self.driver.runtime().handle_event(
            name,
            Event::new(event.data, propagates),
            dioxus::core::ElementId::from_raw(id),
        );
        self.driver.drain();
        Ok(())
    }
}

impl WebBackend {
    fn document(&self) -> web_sys::Document {
        web_sys::window().unwrap().document().unwrap()
    }

    fn element<'a>(&self, node: &'a NodeHandle) -> &'a Element {
        node.downcast_ref::<super::WebNode>()
            .and_then(super::WebNode::element)
            .expect("the handle comes from a different backend or is not an element")
    }

    fn interactive_id(&self, node: &NodeHandle, name: &str) -> crate::Result<usize> {
        let element = self.element(node);
        element
            .get_attribute("data-dioxus-id")
            .and_then(|id| id.parse().ok())
            .ok_or_else(|| {
                TesterError::InteractionWithNonInteractiveElement(
                    name.to_string(),
                    super::WebNode::Element(element.clone()).outer_html_pretty(),
                )
            })
    }

    fn mods(modifiers: Modifiers, init: &web_sys::MouseEventInit) {
        init.set_ctrl_key(modifiers.contains(Modifiers::CONTROL));
        init.set_shift_key(modifiers.contains(Modifiers::SHIFT));
        init.set_alt_key(modifiers.contains(Modifiers::ALT));
        init.set_meta_key(modifiers.contains(Modifiers::META));
    }

    /// Dispatches a pointer event, or a plain mouse event, at `target`.
    /// Returns false when a handler prevented the event's default action.
    fn fire(
        &self,
        target: &Element,
        name: &str,
        action: &PointerAction,
        touch: bool,
        button: i16,
    ) -> bool {
        let client = action.coords.client();
        let bubbles = dioxus_html::event_bubbles(name);
        let event: web_sys::Event = if name.starts_with("pointer") {
            let init = web_sys::PointerEventInit::new();
            init.set_bubbles(bubbles);
            init.set_cancelable(true);
            init.set_client_x(client.x.round() as i32);
            init.set_client_y(client.y.round() as i32);
            init.set_button(button);
            init.set_buttons(self.buttons.get());
            init.set_is_primary(true);
            init.set_pointer_type(if touch { "touch" } else { "mouse" });
            Self::mods(action.modifiers, init.unchecked_ref());
            web_sys::PointerEvent::new_with_event_init_dict(name, &init)
                .unwrap()
                .into()
        } else {
            let init = web_sys::MouseEventInit::new();
            init.set_bubbles(bubbles);
            init.set_cancelable(true);
            init.set_client_x(client.x.round() as i32);
            init.set_client_y(client.y.round() as i32);
            init.set_button(button);
            init.set_buttons(self.buttons.get());
            Self::mods(action.modifiers, &init);
            web_sys::MouseEvent::new_with_mouse_event_init_dict(name, &init)
                .unwrap()
                .into()
        };
        target.dispatch_event(&event).unwrap()
    }

    /// Dispatches the touch compatibility event corresponding to a finger pointer event.
    fn fire_touch(&self, target: &Element, name: &str, action: &PointerAction) -> bool {
        let init = web_sys::TouchEventInit::new();
        init.set_bubbles(dioxus_html::event_bubbles(name));
        init.set_cancelable(true);
        init.set_ctrl_key(action.modifiers.contains(Modifiers::CONTROL));
        init.set_shift_key(action.modifiers.contains(Modifiers::SHIFT));
        init.set_alt_key(action.modifiers.contains(Modifiers::ALT));
        init.set_meta_key(action.modifiers.contains(Modifiers::META));

        let touch_init = web_sys::TouchInit::new(0, target.unchecked_ref());
        let client = action.coords.client();
        let page = action.coords.page();
        let screen = action.coords.screen();
        touch_init.set_client_x(client.x.round() as i32);
        touch_init.set_client_y(client.y.round() as i32);
        touch_init.set_page_x(page.x.round() as i32);
        touch_init.set_page_y(page.y.round() as i32);
        touch_init.set_screen_x(screen.x.round() as i32);
        touch_init.set_screen_y(screen.y.round() as i32);
        touch_init.set_force(if name == "touchstart" || name == "touchmove" {
            1.0
        } else {
            0.0
        });
        touch_init.set_radius_x(1.0);
        touch_init.set_radius_y(1.0);
        touch_init.set_rotation_angle(0.0);
        let Ok(touch) = web_sys::Touch::new(&touch_init) else {
            // Desktop Firefox does not expose the Touch constructor. A mouse event with
            // the touch event's name still reaches Dioxus through the serialized fallback.
            return self.fire(target, name, action, true, 0);
        };
        let changed = js_sys::Array::new();
        changed.push(&touch);
        init.set_changed_touches(&changed);
        if name == "touchstart" || name == "touchmove" {
            init.set_touches(&changed);
            init.set_target_touches(&changed);
        } else {
            init.set_touches(&js_sys::Array::new());
            init.set_target_touches(&js_sys::Array::new());
        }
        let Ok(event) = web_sys::TouchEvent::new_with_event_init_dict(name, &init) else {
            return self.fire(target, name, action, true, 0);
        };
        target.dispatch_event(&event.into()).unwrap()
    }

    fn record_pointer_down(&self, action: &PointerAction) {
        if action.button != MouseButton::Primary {
            return;
        }
        let now = web_sys::window().unwrap().performance().unwrap().now();
        let client = action.coords.client();
        let count = match self.last_pointer_down.get() {
            Some((last, x, y))
                if now >= last
                    && now - last < 500.0
                    && (client.x - x).abs() <= 2.0
                    && (client.y - y).abs() <= 2.0 =>
            {
                self.click_count.get() + 1
            }
            _ => 1,
        };
        self.click_count.set(count);
        self.last_pointer_down.set(Some((now, client.x, client.y)));
    }

    /// Fires the click-like default action for a pointer up, including double-click detection.
    fn fire_click(&self, target: &Element, action: &PointerAction, touch: bool, button: i16) {
        match action.button {
            MouseButton::Primary => {
                self.fire(target, "click", action, touch, button);
                if self.click_count.get() == 2 {
                    self.fire(target, "dblclick", action, touch, button);
                }
            }
            MouseButton::Secondary => {
                self.fire(target, "auxclick", action, touch, button);
                self.fire(target, "contextmenu", action, touch, button);
            }
            MouseButton::Auxiliary | MouseButton::Fourth | MouseButton::Fifth => {
                self.fire(target, "auxclick", action, touch, button);
            }
            MouseButton::Unknown => panic!("button must not be Unknown"),
        }
    }

    /// The events a real pointer produces on entering `target`, and on leaving what it was over.
    fn enter(&self, target: &Element, action: &PointerAction, touch: bool) {
        let previous = self.hovered.borrow().clone();
        if previous
            .as_ref()
            .is_some_and(|p| p.is_same_node(Some(target)))
        {
            return;
        }
        if let Some(previous) = &previous {
            self.leave_events(previous, action, touch);
        }
        self.fire(target, "pointerover", action, touch, 0);
        if !touch {
            self.fire(target, "mouseover", action, touch, 0);
        }
        self.fire(target, "pointerenter", action, touch, 0);
        if !touch {
            self.fire(target, "mouseenter", action, touch, 0);
        }
        *self.hovered.borrow_mut() = Some(target.clone());
    }

    fn leave_events(&self, target: &Element, action: &PointerAction, touch: bool) {
        self.fire(target, "pointerout", action, touch, 0);
        if !touch {
            self.fire(target, "mouseout", action, touch, 0);
        }
        self.fire(target, "pointerleave", action, touch, 0);
        if !touch {
            self.fire(target, "mouseleave", action, touch, 0);
        }
    }

    /// The element under the given position. `elementFromPoint` only sees the viewport, so a
    /// position outside it, for example of an element which has been scrolled out of view, has no
    /// element. That is reported loudly: a silent no-op would hide the interaction never landing.
    fn hit_test(&self, coords: &Coordinates) -> Element {
        let client = coords.client();
        self.document()
            .element_from_point(client.x as f32, client.y as f32)
            .unwrap_or_else(|| {
                let window = web_sys::window().unwrap();
                panic!(
                    "no element at client ({}, {}); the viewport is {:?} x {:?}",
                    client.x,
                    client.y,
                    window.inner_width().unwrap().as_f64(),
                    window.inner_height().unwrap().as_f64(),
                )
            })
    }

    fn button_number(button: MouseButton) -> i16 {
        match button {
            MouseButton::Primary => 0,
            MouseButton::Auxiliary => 1,
            MouseButton::Secondary => 2,
            MouseButton::Fourth => 3,
            MouseButton::Fifth => 4,
            MouseButton::Unknown => panic!("button must not be Unknown"),
        }
    }

    fn button_bit(button: MouseButton) -> u16 {
        match button {
            MouseButton::Primary => 1,
            MouseButton::Secondary => 2,
            MouseButton::Auxiliary => 4,
            MouseButton::Fourth => 8,
            MouseButton::Fifth => 16,
            MouseButton::Unknown => panic!("button must not be Unknown"),
        }
    }

    fn click_event(&self, modifiers: Modifiers) -> web_sys::MouseEvent {
        let init = web_sys::MouseEventInit::new();
        init.set_bubbles(true);
        init.set_cancelable(true);
        Self::mods(modifiers, &init);
        web_sys::MouseEvent::new_with_mouse_event_init_dict("click", &init).unwrap()
    }

    /// Dispatches a keyboard event at the focused element, or at <body> with nothing focused.
    /// Returns false if a handler prevented the default action.
    fn key_event(&self, name: &str, key: &Key, modifiers: Modifiers) -> bool {
        let document = self.document();
        let target: Element = match document.active_element() {
            Some(active) => active,
            None => document.body().unwrap().into(),
        };
        let init = web_sys::KeyboardEventInit::new();
        init.set_key(&key.to_string());
        init.set_bubbles(true);
        init.set_cancelable(true);
        init.set_ctrl_key(modifiers.contains(Modifiers::CONTROL));
        init.set_shift_key(modifiers.contains(Modifiers::SHIFT));
        init.set_alt_key(modifiers.contains(Modifiers::ALT));
        init.set_meta_key(modifiers.contains(Modifiers::META));
        let event = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict(name, &init).unwrap();
        target.dispatch_event(&event).unwrap()
    }

    /// What Tab does in a browser, which synthetic events don't trigger: moves focus to the next
    /// (or, with Shift, previous) element in the sequential focus order within the app. Elements
    /// with a positive `tabindex` come first, in ascending order, then the rest in document order.
    /// Elements which refuse focus (disabled, hidden) are skipped, and the order wraps around.
    fn move_focus(&self, backwards: bool) {
        let document = self.document();
        let all = self.driver.mount().query_selector_all("*").unwrap();
        let mut items: Vec<(i32, u32, web_sys::HtmlElement)> = Vec::new();
        for index in 0..all.length() {
            let Some(element) = all
                .item(index)
                .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
            else {
                continue;
            };
            let tab_index = element.tab_index();
            if tab_index >= 0 {
                let rank = if tab_index == 0 { i32::MAX } else { tab_index };
                items.push((rank, index, element));
            }
        }
        items.sort_by_key(|(rank, index, _)| (*rank, *index));
        let count = items.len();
        if count == 0 {
            return;
        }
        let position = document.active_element().and_then(|active| {
            items
                .iter()
                .position(|(_, _, element)| element.is_same_node(Some(&active)))
        });
        let order: Vec<usize> = match (position, backwards) {
            (Some(at), false) => (1..=count).map(|step| (at + step) % count).collect(),
            (Some(at), true) => (1..=count)
                .map(|step| (at + count - step) % count)
                .collect(),
            (None, false) => (0..count).collect(),
            (None, true) => (0..count).rev().collect(),
        };
        for candidate in order {
            let element = &items[candidate].2;
            let _ = element.focus();
            if document
                .active_element()
                .is_some_and(|active| element.is_same_node(Some(&active)))
            {
                return;
            }
        }
    }

    /// What Enter (on key down) or Space (on key up) does to the focused element in a browser:
    /// activates buttons, links, summaries and, for Space, checkboxes and radio buttons.
    fn activate_focused(&self, enter: bool) {
        let Some(active) = self.document().active_element() else {
            return;
        };
        if active.matches(":disabled").unwrap_or(false) {
            return;
        }
        let input_type = active
            .get_attribute("type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_input = active.tag_name().eq_ignore_ascii_case("input");
        let button_like =
            is_input && matches!(input_type.as_str(), "button" | "submit" | "reset" | "image");
        let toggle_like = is_input && matches!(input_type.as_str(), "checkbox" | "radio");
        let tag = active.tag_name().to_ascii_lowercase();
        let activates = tag == "button"
            || tag == "summary"
            || button_like
            || (enter && active.matches("a[href]").unwrap_or(false))
            || (!enter && toggle_like);
        if activates {
            active
                .dispatch_event(&self.click_event(Modifiers::empty()))
                .unwrap();
        }
    }

    /// Scrolls one axis by `delta`, returning the amount consumed by this element.
    fn scroll_axis(element: &Element, delta: f64, horizontal: bool) -> f64 {
        if delta == 0.0 {
            return 0.0;
        }
        let document = web_sys::window().unwrap().document().unwrap();
        let is_document_scroller = document
            .scrolling_element()
            .is_some_and(|scrolling| element.is_same_node(Some(&scrolling)));
        let property = if horizontal {
            "overflow-x"
        } else {
            "overflow-y"
        };
        let overflow = web_sys::window()
            .unwrap()
            .get_computed_style(element)
            .unwrap()
            .and_then(|style| style.get_property_value(property).ok())
            .unwrap_or_default();
        if !is_document_scroller && !matches!(overflow.as_str(), "auto" | "scroll") {
            return 0.0;
        }

        let (old, maximum) = if horizontal {
            (
                element.scroll_left(),
                (element.scroll_width() - element.client_width()).max(0),
            )
        } else {
            (
                element.scroll_top(),
                (element.scroll_height() - element.client_height()).max(0),
            )
        };
        let new = (old as f64 + delta).clamp(0.0, maximum as f64) as i32;
        if horizontal {
            element.set_scroll_left(new);
        } else {
            element.set_scroll_top(new);
        }
        let actual = if horizontal {
            element.scroll_left()
        } else {
            element.scroll_top()
        };
        (actual - old) as f64
    }

    /// Performs the default scrolling which untrusted wheel events do not trigger themselves.
    fn scroll_by(target: &Element, delta: WheelDelta) {
        let (mut x, mut y) = match delta {
            WheelDelta::Lines(x, y) => (x * 20.0, y * 20.0),
            WheelDelta::Pixels(x, y) => (x, y),
        };
        let mut current = Some(target.clone());
        while let Some(element) = current {
            x -= Self::scroll_axis(&element, x, true);
            y -= Self::scroll_axis(&element, y, false);
            if x == 0.0 && y == 0.0 {
                break;
            }
            current = element.parent_element();
        }
    }
}

/// Replaces the text of a `contenteditable` element. Typing edits the text node which is there,
/// and the app updates that node, so it is kept rather than replaced.
fn set_editable_text(element: &Element, text: &str) {
    match element.first_child() {
        Some(child)
            if child.node_type() == web_sys::Node::TEXT_NODE && child.next_sibling().is_none() =>
        {
            child.set_node_value(Some(text));
        }
        _ => element.set_text_content(Some(text)),
    }
}
