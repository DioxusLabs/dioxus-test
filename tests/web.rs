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
use dioxus_test::{DocumentTester, TesterError, matchers::inner_html, render};
use std::{rc::Rc, time::Duration};
use test_that::prelude::*;
use wasm_bindgen::JsCast;

/// Reads map straight onto the DOM.
#[dioxus_test::test]
fn reads_inner_html_from_the_dom() -> TestResult<()> {
    let tester = render(Counter);
    let button = element(&tester, "#b");

    verify_that!(button.inner_html(), contains_substring("Clicked 0"))
}

#[dioxus_test::test]
fn reads_outer_html_from_the_dom() -> TestResult<()> {
    let tester = render(Counter);
    let button = element(&tester, "#b");

    verify_that!(button.outer_html(), starts_with("<button"))
}

#[dioxus_test::test]
fn reads_positive_layout_size_from_the_dom() -> TestResult<()> {
    let tester = render(Counter);
    let button = element(&tester, "#b");

    let size = button.size();

    verify_that!(size, (gt(0.0), gt(0.0)))
}

/// `click()` is synchronous and leaves the DOM updated.
#[dioxus_test::test]
fn click_leaves_the_dom_updated() -> TestResult<()> {
    let tester = render(Counter);

    element(&tester, "#b").click().unwrap();

    verify_that!(
        element(&tester, "#label").inner_html(),
        contains_substring("Clicked 1")
    )
}

/// `send_event` works when the payload is the one the web converter reads.
#[dioxus_test::test]
fn send_event_with_a_matching_payload() -> TestResult<()> {
    let tester = render(Counter);
    let data = PlatformEventData::new(Box::new(SerializedMouseData::default()));
    let event = dioxus::core::Event::new(Rc::new(data), true);

    element(&tester, "#b").send_event("click", event).unwrap();

    verify_that!(
        element(&tester, "#label").inner_html(),
        contains_substring("Clicked 1")
    )
}

#[dioxus_test::test]
fn tap_dispatches_the_native_event_sequence() -> TestResult<()> {
    let tester = render(Events);

    element(&tester, "#box").tap().unwrap();

    verify_that!(
        log(&tester),
        eq("pointerover,pointerenter,pointerdown,pointerup,click")
    )
}

#[dioxus_test::test]
fn mouse_down_dispatches_the_native_event_sequence() -> TestResult<()> {
    let tester = render(Events);
    let target = element(&tester, "#box");

    target.mouse_down().unwrap();

    verify_that!(
        log(&tester),
        eq("pointerover,mouseover,pointerenter,mouseenter,pointerdown,mousedown")
    )
}

#[dioxus_test::test]
fn mouse_up_dispatches_the_native_event_sequence() -> TestResult<()> {
    let tester = render(Events);
    let target = element(&tester, "#box");
    target.mouse_down().unwrap();

    target.mouse_up().unwrap();

    verify_that!(log(&tester), ends_with(",pointerup,mouseup,click"))
}

/// A synthetic pointer gives the browser no hover state, so the backend sends the enter events.
#[dioxus_test::test]
fn hover_sends_the_enter_and_move_events() -> TestResult<()> {
    let tester = render(Events);

    element(&tester, "#box").hover().unwrap();

    verify_that!(
        log(&tester),
        eq("pointerover,mouseover,pointerenter,mouseenter,pointermove,mousemove")
    )
}

/// `click()` goes straight to the element.
#[dioxus_test::test]
fn direct_click_is_not_hit_tested() -> TestResult<()> {
    let tester = render(Overlap);

    element(&tester, "#under").click().unwrap();

    verify_that!(log(&tester), eq("under"))
}

/// `tap()` hits the element on top.
#[dioxus_test::test]
fn tap_is_hit_tested() -> TestResult<()> {
    let tester = render(Overlap);
    element(&tester, "#under").click().unwrap();

    element(&tester, "#under").tap().unwrap();

    verify_that!(log(&tester), eq("under,over"))
}

/// Handlers which read the event, unlike the ones above, go through the global event converter.
#[dioxus_test::test]
async fn input_value_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(ValueEcho);

    tester.query("#i").input("hello").await?;

    tester.query("#echo").expect(inner_html(eq("hello"))).await
}

#[dioxus_test::test]
fn focus_sets_the_browser_active_element() -> TestResult<()> {
    let tester = render(Form);

    element(&tester, "#i").focus().unwrap();

    verify_that!(
        browser_element("#i").outer_html(),
        eq(web_sys::window()
            .unwrap()
            .document()
            .unwrap()
            .active_element()
            .unwrap()
            .outer_html())
    )
}

#[dioxus_test::test]
fn focus_dispatches_the_focus_event() -> TestResult<()> {
    let tester = render(Form);

    element(&tester, "#i").focus().unwrap();

    verify_that!(log(&tester), eq("focus"))
}

/// The browser only focuses focusable elements.
#[dioxus_test::test]
fn focusing_a_non_focusable_element_does_nothing() -> TestResult<()> {
    let tester = render(Form);

    element(&tester, "#d").focus().unwrap();

    verify_that!(log(&tester), eq(""))
}

#[dioxus_test::test]
fn wheel_dispatches_the_event() -> TestResult<()> {
    let tester = render(Scroller);

    element(&tester, "#sc").wheel_pixels(0.0, 30.0).unwrap();

    verify_that!(log(&tester), contains_substring("wheel"))
}

/// Simulated wheel actions perform the browser's default scrolling.
#[dioxus_test::test]
fn wheel_scrolls_the_element() -> TestResult<()> {
    let tester = render(Scroller);

    element(&tester, "#sc").wheel_pixels(0.0, 30.0).unwrap();

    verify_that!(browser_element("#sc").scroll_top(), eq(30))
}

/// Root context has to be there before the app is built.
#[dioxus_test::test]
fn root_context_is_available_to_the_app() -> TestResult<()> {
    let tester = render(WithContext).with_root_context("web".to_string());

    verify_that!(element(&tester, "#d").inner_html(), eq("Hello web"))
}

#[dioxus_test::test]
fn custom_window_size_sizes_the_mount() -> TestResult<()> {
    let tester = render(Counter).with_window_size(300, 200);

    let size = tester.root().size();

    verify_that!(size, eq((300.0, 200.0)))
}

/// The app is mounted at the origin of the page, in an element of the window size.
#[dioxus_test::test]
fn default_window_size_sizes_the_mount() -> TestResult<()> {
    let tester = render(Counter);

    let size = tester.root().size();

    verify_that!(size, eq((500.0, 800.0)))
}

#[dioxus_test::test]
fn mounts_are_added_when_the_root_is_accessed() -> TestResult<()> {
    let before = mount_count();
    let tester = render(Counter);

    tester.root();

    verify_that!(mount_count(), eq(before + 1))
}

#[dioxus_test::test]
fn mounts_are_removed_when_the_tester_is_dropped() -> TestResult<()> {
    let before = mount_count();
    let tester = render(Counter);
    tester.root();

    drop(tester);

    verify_that!(mount_count(), eq(before))
}

#[dioxus_test::test]
async fn unsupported_operations_fail_with_unsupported() -> TestResult<()> {
    let mut tester = render(Counter);

    let result = tester.advance_time(Duration::from_millis(1)).await;

    verify_that!(
        result,
        err(matches_pattern!(TesterError::Unsupported(anything())))
    )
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

#[dioxus_test::test]
fn key_down_reaches_the_focused_handler_with_key_and_modifiers() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();

    tester
        .key_down(Key::Character("x".into()), Modifiers::SHIFT)
        .unwrap();

    verify_that!(log(&tester), eq("down x+shift"))
}

#[dioxus_test::test]
fn key_up_reaches_the_focused_handler_with_key() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    tester
        .key_down(Key::Character("x".into()), Modifiers::SHIFT)
        .unwrap();

    tester.key_up(Key::Character("x".into()), none()).unwrap();

    verify_that!(log(&tester), eq("down x+shift,up x"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_second() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();

    tab(&tester);

    verify_that!(focused_id(), eq("second"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_button() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("button"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_check() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    tab(&tester);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("check"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_stuck() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#first").focus().unwrap();
    tab(&tester);
    tab(&tester);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("stuck"))
}

/// From nothing focused: the positive tabindexes come first, ascending, then the rest.
#[dioxus_test::test]
fn tab_moves_focus_to_one_first() -> TestResult<()> {
    let tester = render(TabOrder);

    tab(&tester);

    verify_that!(focused_id(), eq("one"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_two_second() -> TestResult<()> {
    let tester = render(TabOrder);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("two"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_zero_a() -> TestResult<()> {
    let tester = render(TabOrder);
    tab(&tester);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("zero-a"))
}

#[dioxus_test::test]
fn tab_moves_focus_to_zero_b() -> TestResult<()> {
    let tester = render(TabOrder);
    tab(&tester);
    tab(&tester);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("zero-b"))
}

#[dioxus_test::test]
fn tab_wraps_around_to_one() -> TestResult<()> {
    let tester = render(TabOrder);
    tab(&tester);
    tab(&tester);
    tab(&tester);
    tab(&tester);

    tab(&tester);

    verify_that!(focused_id(), eq("one"))
}

#[dioxus_test::test]
fn shift_tab_goes_back_to_zero_b() -> TestResult<()> {
    let tester = render(TabOrder);
    tab(&tester);
    tab(&tester);
    tab(&tester);
    tab(&tester);
    tab(&tester);

    shift_tab(&tester);

    verify_that!(focused_id(), eq("zero-b"))
}

#[dioxus_test::test]
fn a_handler_can_prevent_tab_from_moving_focus() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#stuck").focus().unwrap();

    tab(&tester);

    verify_that!(focused_id(), eq("stuck"))
}

#[dioxus_test::test]
fn enter_activates_a_button() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#button").focus().unwrap();

    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();

    verify_that!(log(&tester), eq("button clicked"))
}

#[dioxus_test::test]
fn space_key_down_does_not_activate_a_button() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#button").focus().unwrap();
    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();

    tester.key_down(Key::Character(" ".into()), none()).unwrap();

    verify_that!(log(&tester), eq("button clicked"))
}

#[dioxus_test::test]
fn space_key_up_activates_a_button() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#button").focus().unwrap();
    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();
    tester.key_down(Key::Character(" ".into()), none()).unwrap();

    tester.key_up(Key::Character(" ".into()), none()).unwrap();

    verify_that!(log(&tester), eq("button clicked,button clicked"))
}

#[dioxus_test::test]
fn enter_does_not_toggle_a_checkbox() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#check").focus().unwrap();

    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();

    verify_that!(checkbox_checked(), eq(false))
}

#[dioxus_test::test]
fn space_key_up_toggles_a_checkbox() -> TestResult<()> {
    let tester = render(Keys);
    element(&tester, "#check").focus().unwrap();
    tester
        .key_down(Key::Named(NamedKey::Enter), none())
        .unwrap();

    tester.key_up(Key::Character(" ".into()), none()).unwrap();

    verify_that!(checkbox_checked(), eq(true))
}

/// With no work pending, `pump()` gives up with `Elapsed`.
#[dioxus_test::test]
async fn pump_times_out_when_nothing_is_pending() -> TestResult<()> {
    let tester = render(Idle);
    tester.query("#d").immediately().unwrap();

    let result = tester.pump().await;

    verify_that!(result, eq(Err(dioxus_test::Elapsed)))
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

#[dioxus_test::test]
fn a_registered_script_runs_when_the_component_loads_it() -> TestResult<()> {
    let tester =
        render(LoadsAScript).with_asset("probe-script.js", include_str!("assets/probe-script.js"));

    tester.query("#loads-a-script").immediately().unwrap();

    let document = web_sys::window().unwrap().document().unwrap();

    verify_that!(document.get_element_by_id("asset-probe"), some(anything()))
}

#[dioxus_test::test]
fn a_registered_stylesheet_becomes_a_style_element() -> TestResult<()> {
    let tester = render(LoadsAStylesheet)
        .with_asset("probe-style.css", include_str!("assets/probe-style.css"));

    tester.query("#loads-a-stylesheet").immediately().unwrap();

    let document = web_sys::window().unwrap().document().unwrap();
    let element = document.get_element_by_id("probe-style").unwrap();

    verify_that!(element.tag_name(), eq("STYLE"))
}

#[dioxus_test::test]
fn a_registered_stylesheet_preserves_its_contents() -> TestResult<()> {
    let tester = render(LoadsAStylesheet)
        .with_asset("probe-style.css", include_str!("assets/probe-style.css"));

    tester.query("#loads-a-stylesheet").immediately().unwrap();

    let document = web_sys::window().unwrap().document().unwrap();
    let element = document.get_element_by_id("probe-style").unwrap();

    verify_that!(
        element.text_content().as_deref(),
        eq(Some("#probe { color: red }\n"))
    )
}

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

#[component]
fn WithContext() -> Element {
    let name = use_context::<String>();
    rsx! { div { id: "d", "Hello {name}" } }
}

fn mount_count() -> u32 {
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .query_selector_all("#b")
        .unwrap()
        .length()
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

fn tab(tester: &DocumentTester) {
    tester.key_down(Key::Named(NamedKey::Tab), none()).unwrap();
}

fn shift_tab(tester: &DocumentTester) {
    tester
        .key_down(Key::Named(NamedKey::Tab), Modifiers::SHIFT)
        .unwrap();
}

fn checkbox_checked() -> bool {
    browser_element("#check")
        .unchecked_into::<web_sys::HtmlInputElement>()
        .checked()
}

#[component]
fn Idle() -> Element {
    rsx! { div { id: "d", "idle" } }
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

const PROBE_SCRIPT: Asset = asset!("/tests/assets/probe-script.js");
const PROBE_STYLE: Asset = asset!("/tests/assets/probe-style.css");

#[component]
fn LoadsAScript() -> Element {
    rsx! {
        document::Script { src: PROBE_SCRIPT }
        div { id: "loads-a-script" }
    }
}

#[component]
fn LoadsAStylesheet() -> Element {
    rsx! {
        document::Link {
            rel: "stylesheet",
            href: PROBE_STYLE,
            id: "probe-style",
        }
        div { id: "loads-a-stylesheet" }
    }
}
