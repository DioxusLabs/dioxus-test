//! A driver which owns the `VirtualDom` and the render loop, instead of handing both to
//! `dioxus_web::run`. This gives the same semantics as the native backend: a synchronous build,
//! and a `pump()` which performs exactly one round of work.
//!
//! The mutation writer and the event handler are adapted from `dioxus-web` 0.8.0-alpha.4
//! (`mutations.rs`, `dom.rs`), because `WebsysDom` is private to that crate.

use super::events::platform_data;
use dioxus::core::{BorrowedAttributeValue, ElementId, Event, VirtualDom, WriteMutations};
use dioxus_html::event_bubbles;
use dioxus_interpreter_js::unified_bindings::Interpreter;
use futures_util::FutureExt;
use std::{
    any::Any,
    cell::{OnceCell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::Element as DomElement;

pub(super) struct Driver {
    vdom: RefCell<VirtualDom>,
    mounted: OnceCell<Mounted>,
}

impl Driver {
    pub(super) fn new(vdom: VirtualDom) -> Self {
        // Handlers convert the payload of every event they receive through the global converter.
        // Without one, reading an event in a handler panics.
        dioxus_html::set_event_converter(Box::new(dioxus_html::SerializedHtmlEventConverter));
        Self {
            vdom: RefCell::new(vdom),
            mounted: OnceCell::new(),
        }
    }

    /// Mounts the app in an element of the given size at the top left of the page, so that the
    /// coordinates of the page and of the app agree, and builds it. The browser page is shared
    /// between tests, so reset any scroll left by the previous test first.
    pub(super) fn build(&self, window_size: (u32, u32)) {
        if self.mounted.get().is_some() {
            return;
        }
        let window = web_sys::window().unwrap();
        window.scroll_to_with_x_and_y(0.0, 0.0);
        let document = window.document().unwrap();
        let mount = document.create_element("div").unwrap();
        let style = mount.unchecked_ref::<web_sys::HtmlElement>().style();
        for (property, value) in [
            ("position", "absolute".to_string()),
            ("left", "0".to_string()),
            ("top", "0".to_string()),
            ("width", format!("{}px", window_size.0)),
            ("height", format!("{}px", window_size.1)),
        ] {
            style.set_property(property, &value).unwrap();
        }
        document.body().unwrap().append_child(&mount).unwrap();

        let runtime = self.vdom.borrow().runtime();
        let handler: Closure<dyn Fn(&web_sys::Event)> =
            Closure::wrap(Box::new(move |event: &web_sys::Event| {
                let name = event.type_();
                let Some(element) = walk_event_for_id(event) else {
                    return;
                };
                let data = platform_data(name.as_str(), event);
                let dioxus_event = Event::new(Rc::new(data) as Rc<dyn Any>, event.bubbles());
                runtime.handle_event(name.as_str(), dioxus_event.clone(), element);
                if !dioxus_event.default_action_enabled() {
                    event.prevent_default();
                }
            }));
        let interpreter = Interpreter::default();
        interpreter.base().initialize(
            mount.clone().unchecked_into(),
            handler.as_ref().unchecked_ref(),
        );
        let mut writer = Writer { interpreter };
        self.vdom.borrow_mut().rebuild(&mut writer);
        writer.interpreter.flush();
        let _ = self.mounted.set(Mounted {
            mount,
            writer: RefCell::new(writer),
            _handler: handler,
        });
        self.drain();
    }

    pub(super) fn mount(&self) -> &DomElement {
        &self.mounted().mount
    }

    pub(super) fn with_vdom(&self, f: &dyn Fn(&VirtualDom)) {
        f(&self.vdom.borrow());
    }

    pub(super) fn runtime(&self) -> Rc<dioxus::core::Runtime> {
        self.vdom.borrow().runtime()
    }

    /// Waits until there is work and does one round of it. Holding the `RefCell` across the await
    /// mirrors the native implementation.
    #[allow(clippy::await_holding_refcell_ref)]
    pub(super) async fn wait_and_render(&self) {
        let mut vdom = self.vdom.borrow_mut();
        vdom.wait_for_work().await;
        self.render(&mut vdom);
    }

    /// Runs, without yielding to the browser, every round of work which is ready *right now*.
    /// Counterpart of the native `while document.poll(None) {}`.
    pub(super) fn drain(&self) {
        let mut vdom = self.vdom.borrow_mut();
        while vdom.wait_for_work().now_or_never().is_some() {
            self.render(&mut vdom);
        }
    }

    fn mounted(&self) -> &Mounted {
        self.mounted
            .get()
            .expect("the document has not been built yet")
    }

    fn render(&self, vdom: &mut VirtualDom) {
        let mut writer = self.mounted().writer.borrow_mut();
        vdom.render_immediate(&mut *writer);
        writer.interpreter.flush();
    }
}

fn walk_event_for_id(event: &web_sys::Event) -> Option<ElementId> {
    let mut current = event.target()?.dyn_into::<web_sys::Node>().ok()?;
    loop {
        if let Some(element) = current.dyn_ref::<DomElement>()
            && let Some(id) = element.get_attribute("data-dioxus-id")
        {
            return Some(ElementId::from_raw(id.parse().ok()?));
        }
        current = current.parent_node()?;
    }
}

/// What exists once the app is mounted in the page.
struct Mounted {
    mount: DomElement,
    writer: RefCell<Writer>,
    _handler: Closure<dyn Fn(&web_sys::Event)>,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        self.mount.remove();
    }
}

struct Writer {
    interpreter: Interpreter,
}

impl WriteMutations for Writer {
    fn push_id(&mut self, id: ElementId) {
        self.interpreter.push_id(id.raw() as u32)
    }

    fn set_id(&mut self, id: ElementId) {
        self.interpreter.set_id(id.raw() as u32)
    }

    fn child(&mut self, index: usize) {
        self.interpreter.child(index as u32)
    }

    fn pop(&mut self) {
        self.interpreter.pop()
    }

    fn create_element(&mut self, tag: &str, ns: Option<&str>) {
        self.interpreter
            .create_element_top(tag, ns.unwrap_or_default())
    }

    fn create_text(&mut self, value: &str) {
        self.interpreter.create_text(value)
    }

    fn clone(&mut self) {
        self.interpreter.clone_node()
    }

    fn append_children(&mut self, m: usize) {
        self.interpreter.append_children_top(m as u16)
    }

    fn replace_with(&mut self, m: usize) {
        self.interpreter.replace_top_with(m as u16)
    }

    fn insert_after(&mut self, m: usize) {
        self.interpreter.insert_after_top(m as u16)
    }

    fn insert_before(&mut self, m: usize) {
        self.interpreter.insert_before_top(m as u16)
    }

    fn set_attribute(&mut self, name: &str, ns: Option<&str>, value: BorrowedAttributeValue<'_>) {
        let ns = ns.unwrap_or_default();
        let owned;
        let text = match value {
            BorrowedAttributeValue::Text(t) => t,
            BorrowedAttributeValue::Float(f) => {
                owned = f.to_string();
                owned.as_str()
            }
            BorrowedAttributeValue::Int(n) => {
                owned = n.to_string();
                owned.as_str()
            }
            BorrowedAttributeValue::Bool(b) => {
                if b {
                    "true"
                } else {
                    "false"
                }
            }
            BorrowedAttributeValue::None => {
                return self.interpreter.remove_current_attribute(name, ns);
            }
            BorrowedAttributeValue::Any(_) => unreachable!(),
        };
        self.interpreter.set_current_attribute(name, text, ns)
    }

    fn set_text(&mut self, value: &str) {
        self.interpreter.set_top_text(value)
    }

    fn add_event_listener(&mut self, name: &str) {
        // `mounted` is not supported by this spike.
        if name != "mounted" {
            self.interpreter
                .new_top_event_listener(name, event_bubbles(name) as u8);
        }
    }

    fn remove_event_listener(&mut self, name: &str) {
        if name != "mounted" {
            self.interpreter
                .remove_top_event_listener(name, event_bubbles(name) as u8);
        }
    }

    fn remove(&mut self) {
        self.interpreter.remove_top()
    }
}
