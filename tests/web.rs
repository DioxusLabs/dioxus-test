//! Tests of the web backend through the public API. They run in a browser:
//!
//! ```sh
//! cargo test --target wasm32-unknown-unknown --test web
//! ```
//!
//! `.cargo/config.toml` makes `wasm-bindgen-test-runner` the runner for this target. It needs the
//! `wasm-bindgen-cli` crate at the same version as the `wasm-bindgen` in `Cargo.lock`, and a
//! WebDriver for the browser (for example `GECKODRIVER=/path/to/geckodriver`).
#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use dioxus::prelude::*;
use dioxus_html::{Key, Modifiers, NamedKey};
use dioxus_html::{PlatformEventData, SerializedMouseData};
use dioxus_test::{
    DocumentTester, TesterError,
    matchers::{contains_substring, eq, inner_html},
    render,
};
use std::{rc::Rc, time::Duration};
use wasm_bindgen::JsCast;

wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

fn element(tester: &DocumentTester, css: &str) -> dioxus_test::ResolvedElement {
    tester
        .query(css)
        .immediately()
        .unwrap_or_else(|e| panic!("{e}"))
}

fn log(tester: &DocumentTester) -> String {
    element(tester, "#log").inner_html()
}

fn browser_element(css: &str) -> web_sys::Element {
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .query_selector(css)
        .unwrap()
        .unwrap()
}

#[component]
fn Counter() -> Element {
    let mut count = use_signal(|| 0);
    rsx! { button { id: "b", onclick: move |_| count += 1, span { id: "label", "Clicked {count}" } } }
}

#[component]
fn Events() -> Element {
    let mut log = use_signal(Vec::<String>::new);
    macro_rules! record {
        ($name:literal) => {
            move |_| log.write().push($name.to_string())
        };
    }
    rsx! {
        div {
            id: "box",
            style: "width:100px;height:50px;background:#ccc",
            onpointerover: record!("pointerover"),
            onpointerenter: record!("pointerenter"),
            onpointerdown: record!("pointerdown"),
            onpointermove: record!("pointermove"),
            onpointerup: record!("pointerup"),
            onmouseover: record!("mouseover"),
            onmouseenter: record!("mouseenter"),
            onmousedown: record!("mousedown"),
            onmousemove: record!("mousemove"),
            onmouseup: record!("mouseup"),
            onclick: record!("click"),
        }
        pre { id: "log", "{log.read().join(\",\")}" }
    }
}

#[component]
fn Overlap() -> Element {
    let mut log = use_signal(Vec::<String>::new);
    rsx! {
        div {
            style: "position:relative;width:200px;height:100px",
            div {
                id: "under",
                style: "position:absolute;left:0;top:0;width:100px;height:100px",
                onclick: move |_| log.write().push("under".to_string()),
            }
            div {
                id: "over",
                style: "position:absolute;left:0;top:0;width:100px;height:100px",
                onclick: move |_| log.write().push("over".to_string()),
            }
        }
        pre { id: "log", "{log.read().join(\",\")}" }
    }
}

#[component]
fn Form() -> Element {
    let mut log = use_signal(Vec::<String>::new);
    rsx! {
        input {
            id: "i",
            onfocus: move |_| log.write().push("focus".to_string()),
            oninput: move |_| log.write().push("input".to_string()),
        }
        div { id: "d", "not focusable" }
        pre { id: "log", "{log.read().join(\",\")}" }
    }
}

#[component]
fn ValueEcho() -> Element {
    let mut value = use_signal(String::new);
    rsx! {
        input { id: "i", oninput: move |e: Event<FormData>| value.set(e.value()) }
        pre { id: "echo", "{value}" }
    }
}

#[component]
fn Scroller() -> Element {
    let mut log = use_signal(Vec::<String>::new);
    rsx! {
        div {
            id: "sc",
            style: "width:100px;height:50px;overflow:auto",
            onwheel: move |_| log.write().push("wheel".to_string()),
            onscroll: move |_| log.write().push("scroll".to_string()),
            div { style: "height:500px", "content" }
        }
        pre { id: "log", "{log.read().join(\",\")}" }
    }
}

/// Reads map straight onto the DOM.
#[dioxus_test::test]
fn reads_map_onto_the_dom() {
    let tester = render(Counter);
    let button = element(&tester, "#b");
    assert!(button.inner_html().contains("Clicked 0"));
    assert!(button.outer_html().starts_with("<button"));
    let (width, height) = button.size();
    assert!(width > 0.0 && height > 0.0, "layout: {width} x {height}");
}

/// `click()` is synchronous and leaves the DOM updated.
#[dioxus_test::test]
fn click_leaves_the_dom_updated() {
    let tester = render(Counter);
    element(&tester, "#b").click().unwrap();
    assert!(
        element(&tester, "#label")
            .inner_html()
            .contains("Clicked 1")
    );
}

/// `send_event` works when the payload is the one the web converter reads.
#[dioxus_test::test]
fn send_event_with_a_matching_payload() {
    let tester = render(Counter);
    let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
    let event = dioxus::core::Event::new(Rc::new(data), true);
    element(&tester, "#b").send_event("click", event).unwrap();
    assert!(
        element(&tester, "#label")
            .inner_html()
            .contains("Clicked 1")
    );
}

#[dioxus_test::test]
fn tap_dispatches_the_native_event_sequence() {
    let tester = render(Events);
    element(&tester, "#box").tap().unwrap();
    assert_eq!(
        log(&tester),
        "pointerover,pointerenter,pointerdown,pointerup,click"
    );
}

#[dioxus_test::test]
fn mouse_down_then_up_dispatches_the_native_event_sequence() {
    let tester = render(Events);
    let target = element(&tester, "#box");
    target.mouse_down().unwrap();
    assert_eq!(
        log(&tester),
        "pointerover,mouseover,pointerenter,mouseenter,pointerdown,mousedown"
    );
    target.mouse_up().unwrap();
    assert!(
        log(&tester).ends_with(",pointerup,mouseup,click"),
        "{}",
        log(&tester)
    );
}

/// A synthetic pointer gives the browser no hover state, so the backend sends the enter events.
#[dioxus_test::test]
fn hover_sends_the_enter_and_move_events() {
    let tester = render(Events);
    element(&tester, "#box").hover().unwrap();
    assert_eq!(
        log(&tester),
        "pointerover,mouseover,pointerenter,mouseenter,pointermove,mousemove"
    );
}

/// `click()` goes straight to the element, `tap()` hits the element on top.
#[dioxus_test::test]
fn tap_is_hit_tested_and_click_is_not() {
    let tester = render(Overlap);
    element(&tester, "#under").click().unwrap();
    assert_eq!(log(&tester), "under");
    element(&tester, "#under").tap().unwrap();
    assert_eq!(log(&tester), "under,over");
}

/// Handlers which read the event, unlike the ones above, go through the global event converter.
#[dioxus_test::test]
async fn input_value_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(ValueEcho);
    tester.query("#i").input("hello").await?;
    tester.query("#echo").expect(inner_html(eq("hello"))).await
}

#[dioxus_test::test]
fn focus_and_input() {
    let tester = render(Form);
    element(&tester, "#i").focus().unwrap();
    assert_eq!(
        browser_element("#i").outer_html(),
        web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .active_element()
            .unwrap()
            .outer_html()
    );
    assert_eq!(log(&tester), "focus");
}

/// The browser only focuses focusable elements.
#[dioxus_test::test]
fn focusing_a_non_focusable_element_does_nothing() {
    let tester = render(Form);
    element(&tester, "#d").focus().unwrap();
    assert_eq!(log(&tester), "");
}

/// Untrusted wheel events reach the handler but do not scroll.
#[dioxus_test::test]
fn wheel_dispatches_the_event_but_does_not_scroll() {
    let tester = render(Scroller);
    element(&tester, "#sc").wheel_pixels(0.0, 30.0).unwrap();
    assert!(log(&tester).contains("wheel"), "log was {:?}", log(&tester));
    assert_eq!(browser_element("#sc").scroll_top(), 0);
}

#[component]
fn WithContext() -> Element {
    let name = use_context::<String>();
    rsx! { div { id: "d", "Hello {name}" } }
}

/// Root context has to be there before the app is built.
#[dioxus_test::test]
fn root_context_is_available_to_the_app() {
    let tester = render(WithContext).with_root_context("web".to_string());
    assert_eq!(element(&tester, "#d").inner_html(), "Hello web");
}

/// The app is mounted at the origin of the page, in an element of the window size.
#[dioxus_test::test]
fn window_size_sizes_the_mount() {
    let tester = render(Counter).with_window_size(300, 200);
    assert_eq!(tester.root().size(), (300.0, 200.0));
    let default = render(Counter);
    assert_eq!(default.root().size(), (500.0, 800.0));
}

#[dioxus_test::test]
fn mounts_are_removed_when_the_tester_is_dropped() {
    let count = || {
        web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .query_selector_all("#b")
            .unwrap()
            .length()
    };
    let before = count();
    let tester = render(Counter);
    tester.root();
    assert_eq!(count(), before + 1);
    drop(tester);
    assert_eq!(count(), before);
}

#[dioxus_test::test]
async fn unsupported_operations_fail_with_unsupported() {
    let mut tester = render(Counter);
    assert!(matches!(
        tester.advance_time(Duration::from_millis(1)).await,
        Err(TesterError::Unsupported(_))
    ));
}

#[component]
fn Keys() -> Element {
    let mut log = use_signal(Vec::<String>::new);
    rsx! {
        input {
            id: "first",
            onkeydown: move |e| {
                let shift = if e.modifiers().shift() { "+shift" } else { "" };
                log.write().push(format!("down {}{shift}", e.key()));
            },
            onkeyup: move |e| log.write().push(format!("up {}", e.key())),
        }
        input { id: "disabled", disabled: true }
        div { id: "plain", "not focusable" }
        input { id: "second" }
        button { id: "button", onclick: move |_| log.write().push("button clicked".to_string()), "go" }
        input {
            id: "check",
            r#type: "checkbox",
            onclick: move |_| log.write().push("checkbox clicked".to_string()),
        }
        input {
            id: "stuck",
            onkeydown: move |e| {
                if e.key() == Key::Named(NamedKey::Tab) {
                    e.prevent_default();
                }
            },
        }
        pre { id: "log", "{log.read().join(\",\")}" }
    }
}

#[component]
fn Evaluator() -> Element {
    use_effect(|| {
        document::eval("document.getElementById('out').textContent = 'evaluated';");
    });
    rsx! { div { id: "out", "not yet" } }
}

#[component]
fn LateListener() -> Element {
    let mut armed = use_signal(|| false);
    use_effect(move || {
        if armed() {
            document::eval(
                "document.addEventListener('keydown', (e) => {
                    document.getElementById('out').textContent = e.key;
                });",
            );
        }
    });
    rsx! {
        button { id: "arm", onclick: move |_| armed.set(true), "arm" }
        div { id: "out", "nothing" }
    }
}

#[component]
fn TabOrder() -> Element {
    rsx! {
        input { id: "zero-a" }
        input { id: "two", tabindex: "2" }
        input { id: "zero-b" }
        input { id: "one", tabindex: "1" }
        input { id: "never", tabindex: "-1" }
    }
}

/// Without a document provided to the app, `document::eval` silently does nothing.
#[dioxus_test::test]
async fn document_eval_runs_javascript_in_the_page() -> dioxus_test::Result<()> {
    let tester = render(Evaluator);
    tester
        .query("#out")
        .expect(inner_html(eq("evaluated")))
        .await
}

/// A script started by an action only runs once the test yields to the browser, so actions have
/// to yield before the next step, or this key press would reach a document without the listener.
#[dioxus_test::test]
async fn a_listener_added_by_a_script_is_active_after_the_action_which_added_it()
-> dioxus_test::Result<()> {
    let tester = render(LateListener);
    tester.query("#arm").click().await?;
    tester.key_down(Key::Character("k".into()), Modifiers::empty())?;
    tester
        .query("#out")
        .expect(inner_html(eq("k")))
        .immediately()
}

fn focused_id() -> String {
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .active_element()
        .map(|active| active.id())
        .unwrap_or_default()
}

fn none() -> Modifiers {
    Modifiers::empty()
}

#[dioxus_test::test]
fn key_events_reach_the_focused_handler_with_key_and_modifiers() {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    tester
        .key_down(Key::Character("x".into()), Modifiers::SHIFT)
        .unwrap();
    tester.key_up(Key::Character("x".into()), none()).unwrap();
    assert_eq!(log(&tester), "down x+shift,up x");
}

#[dioxus_test::test]
fn tab_moves_focus_in_order_skipping_what_cannot_take_it() {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    for expected in ["second", "button", "check", "stuck"] {
        tester.key_down(Key::Named(NamedKey::Tab), none()).unwrap();
        assert_eq!(focused_id(), expected);
    }
}

#[dioxus_test::test]
fn tab_wraps_around_and_shift_tab_goes_back() {
    let tester = render(TabOrder);
    // From nothing focused: the positive tabindexes come first, ascending, then the rest.
    for expected in ["one", "two", "zero-a", "zero-b", "one"] {
        tester.key_down(Key::Named(NamedKey::Tab), none()).unwrap();
        assert_eq!(focused_id(), expected);
    }
    tester
        .key_down(Key::Named(NamedKey::Tab), Modifiers::SHIFT)
        .unwrap();
    assert_eq!(focused_id(), "zero-b");
}

#[dioxus_test::test]
fn a_handler_can_prevent_tab_from_moving_focus() {
    let tester = render(Keys);
    element(&tester, "#stuck").focus().unwrap();
    tester.key_down(Key::Named(NamedKey::Tab), none()).unwrap();
    assert_eq!(focused_id(), "stuck");
}

#[dioxus_test::test]
fn enter_activates_a_button_and_space_does_so_on_key_up() {
    let tester = render(Keys);
    element(&tester, "#button").focus().unwrap();
    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();
    assert_eq!(log(&tester), "button clicked");
    tester.key_down(Key::Character(" ".into()), none()).unwrap();
    assert_eq!(log(&tester), "button clicked");
    tester.key_up(Key::Character(" ".into()), none()).unwrap();
    assert_eq!(log(&tester), "button clicked,button clicked");
}

#[dioxus_test::test]
fn space_toggles_a_checkbox_but_enter_does_not() {
    let tester = render(Keys);
    element(&tester, "#check").focus().unwrap();
    let checked = || {
        browser_element("#check")
            .unchecked_into::<web_sys::HtmlInputElement>()
            .checked()
    };
    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();
    assert!(!checked());
    tester.key_up(Key::Character(" ".into()), none()).unwrap();
    assert!(checked());
}

#[component]
fn Idle() -> Element {
    rsx! { div { id: "d", "idle" } }
}

/// With no work pending, `pump()` gives up with `Elapsed`.
#[dioxus_test::test]
async fn pump_times_out_when_nothing_is_pending() {
    let tester = render(Idle);
    tester.query("#d").immediately().unwrap();
    assert_eq!(tester.pump().await, Err(dioxus_test::Elapsed));
}

#[component]
fn Delayed() -> Element {
    let mut state = use_signal(|| "idle");
    rsx! {
        button {
            id: "b",
            onclick: move |_| async move {
                gloo_timers::future::sleep(Duration::from_millis(20)).await;
                state.set("done");
            },
            "{state}"
        }
    }
}

/// An awaited expectation which only becomes true after a browser timer fires goes through
/// `pump()` and sees the update.
#[dioxus_test::test]
async fn awaited_expectation_sees_a_change_made_by_a_browser_timer() {
    let tester = render(Delayed);
    tester.query("#b").immediately().unwrap().click().unwrap();
    tester
        .query("#b")
        .expect(inner_html(eq("done")))
        .await
        .unwrap();
}

#[dioxus_test::test]
async fn awaiting_an_expectation_on_an_existing_element_finishes_at_once() {
    let tester = render(Counter);
    tester
        .query("#label")
        .expect(inner_html(contains_substring("Clicked 0")))
        .await
        .unwrap();
}
