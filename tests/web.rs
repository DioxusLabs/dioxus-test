//! Tests of the web backend through the public API. They run in a browser:
//!
//! ```sh
//! cargo test --target wasm32-unknown-unknown --test web
//! ```
//!
//! `.cargo/config.toml` selects `wasm-bindgen-test-runner`; see `docs/browser-testing.md` for setup.
#![cfg(all(target_arch = "wasm32", target_os = "unknown"))]

use dioxus::prelude::*;
use dioxus_html::HasTransitionData;
use dioxus_html::{
    AnimationData, BeforeInputData, CancelData, ClipboardData, CompositionData, DragData,
    FormValue, ImageData, InteractionLocation, Key, MediaData, Modifiers, NamedKey, PointerData,
    ResizeData, ScrollData, SelectionData, SerializedFormData, SerializedTransitionData,
    ToggleData, TransitionData, VisibleData,
};
use dioxus_html::{PlatformEventData, SerializedMouseData};
use dioxus_test::{
    DocumentTester, Role, TesterError, by_name, by_role, matchers::inner_html, render,
};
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
async fn checking_a_checkbox_reports_it_as_checked_to_a_handler() -> dioxus_test::Result<()> {
    let tester = render(CheckboxEcho);

    tester.query("#unchecked").click().await?;

    tester
        .query("#echo")
        .expect(inner_html(eq("true true")))
        .await
}

#[dioxus_test::test]
async fn unchecking_a_checkbox_reports_it_as_unchecked_to_a_handler() -> dioxus_test::Result<()> {
    let tester = render(CheckboxEcho);

    tester.query("#checked").click().await?;

    tester
        .query("#echo")
        .expect(inner_html(eq("false false")))
        .await
}

#[dioxus_test::test]
async fn every_selected_option_of_a_multiple_select_is_readable_in_a_handler()
-> dioxus_test::Result<()> {
    let tester = render(MultipleSelectEcho);

    dispatch(&tester, "#s", &plain_event("change"));

    tester
        .query("#echo")
        .expect(inner_html(eq("fruit=apple fruit=cherry")))
        .await
}

/// The browser fires `error` itself when an image cannot be decoded. The handler reads it as image
/// data.
#[dioxus_test::test]
async fn image_error_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(BrokenImage);

    tester
        .query("#status")
        .expect(inner_html(eq("error:true")))
        .await
}

#[dioxus_test::test]
async fn image_load_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(ValidImage);

    tester
        .query("#status")
        .expect(inner_html(eq("load:false")))
        .await
}

#[dioxus_test::test]
async fn animation_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &animation_event());

    tester
        .query("#last")
        .expect(inner_html(eq("animationstart:fade:0.5")))
        .await
}

#[dioxus_test::test]
async fn transition_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &transition_event());

    tester
        .query("#last")
        .expect(inner_html(eq("transitionend:opacity:0.25")))
        .await
}

#[dioxus_test::test]
async fn composition_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &composition_event());

    tester
        .query("#last")
        .expect(inner_html(eq("compositionstart:ab")))
        .await
}

#[dioxus_test::test]
async fn before_input_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);
    mounted(&tester, "#i")
        .unchecked_into::<web_sys::HtmlInputElement>()
        .set_value("xy");

    dispatch(&tester, "#i", &before_input_event());

    tester
        .query("#last")
        .expect(inner_html(eq(r#"beforeinput:InsertText:Some("a"):xy"#)))
        .await
}

#[dioxus_test::test]
async fn clipboard_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &clipboard_event());

    tester
        .query("#last")
        .expect(inner_html(eq(r#"paste:Some("hello")"#)))
        .await
}

#[dioxus_test::test]
async fn drag_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &drag_event());

    tester
        .query("#last")
        .expect(inner_html(eq(r#"dragstart:5,7:Some("dragged")"#)))
        .await
}

#[dioxus_test::test]
async fn media_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &plain_event("play"));

    tester.query("#last").expect(inner_html(eq("play"))).await
}

#[dioxus_test::test]
async fn cancel_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &plain_event("cancel"));

    tester.query("#last").expect(inner_html(eq("cancel"))).await
}

#[dioxus_test::test]
async fn toggle_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &plain_event("toggle"));

    tester.query("#last").expect(inner_html(eq("toggle"))).await
}

/// `auxclick` carries pointer data although its name does not contain `pointer`.
#[dioxus_test::test]
async fn auxclick_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &auxclick_event());

    tester
        .query("#last")
        .expect(inner_html(eq("auxclick:7")))
        .await
}

#[dioxus_test::test]
async fn scroll_end_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);

    dispatch(&tester, "#t", &plain_event("scrollend"));

    tester
        .query("#last")
        .expect(inner_html(eq("scrollend:0")))
        .await
}

#[dioxus_test::test]
async fn select_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(EventProbe);
    let input = mounted(&tester, "#i").unchecked_into::<web_sys::HtmlInputElement>();
    input.set_value("hello");
    input
        .set_selection_range_with_direction(1, 3, "forward")
        .unwrap();

    dispatch(&tester, "#i", &plain_event("select"));

    tester
        .query("#last")
        .expect(inner_html(eq("select:Some((1..3, Forward))")))
        .await
}

/// The interpreter observes the element with a `ResizeObserver`, which reports as soon as it is
/// attached.
#[dioxus_test::test]
async fn resize_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(ResizeProbe);

    tester
        .query("#last")
        .expect(inner_html(eq("resize:124x74:100x50")))
        .await
}

/// The interpreter observes the element with an `IntersectionObserver`, which reports as soon as it
/// is attached.
#[dioxus_test::test]
async fn visible_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(VisibleProbe);

    tester
        .query("#last")
        .expect(inner_html(eq("visible:true:1:100")))
        .await
}

#[dioxus_test::test]
async fn submit_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(FormProbe);

    dispatch(&tester, "#f", &plain_event("submit"));

    tester
        .query("#last")
        .expect(inner_html(eq(r#"submit:[Text("1")]:true"#)))
        .await
}

#[dioxus_test::test]
async fn invalid_event_is_readable_in_a_handler() -> dioxus_test::Result<()> {
    let tester = render(FormProbe);

    dispatch(&tester, "#r", &plain_event("invalid"));

    tester
        .query("#last")
        .expect(inner_html(eq("invalid:false")))
        .await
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

#[dioxus_test::test]
fn aria_query_finds_content_button_by_role_and_name() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("Click me")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"content\"")
    )
}

#[dioxus_test::test]
fn aria_query_finds_labelled_button_by_external_label() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_name(eq("External label")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"labelled\"")
    )
}

#[dioxus_test::test]
fn aria_query_finds_input_by_label_and_placeholder() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(
                by_role(Role::TextInput)
                    .having_name(eq("Your name"))
                    .having_placeholder(eq("Placeholder")),
            )
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"field\"")
    )
}

#[dioxus_test::test]
fn aria_query_finds_heading_by_role_and_level() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Heading).having_level(eq(2)))
            .immediately()
            .unwrap()
            .inner_html(),
        eq("Heading")
    )
}

#[dioxus_test::test]
fn aria_query_reads_description() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).having_description(eq("Description")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"described\"")
    )
}

#[dioxus_test::test]
fn aria_query_reads_tooltip() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::TextInput).having_tooltip(eq("Input tooltip")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"tooltip\"")
    )
}

#[dioxus_test::test]
fn aria_query_reads_states() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(
                by_role(Role::Button)
                    .expanded(true)
                    .disabled(true)
                    .selected(true),
            )
            .immediately()
            .unwrap()
            .inner_html(),
        eq("State")
    )
}

#[dioxus_test::test]
fn aria_query_excludes_css_hidden_content() -> dioxus_test::Result<()> {
    let tester = render(Accessibility);

    tester
        .query(by_role(Role::Button).having_name(eq("CSS hidden")))
        .expect_no_matching_element()
        .immediately()
}

#[dioxus_test::test]
fn aria_query_finds_only_hidden_aria_hidden_content() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).only_hidden())
            .immediately()
            .unwrap()
            .inner_html(),
        eq("ARIA hidden")
    )
}

#[dioxus_test::test]
fn aria_query_excludes_presentational_heading() -> dioxus_test::Result<()> {
    let tester = render(Accessibility);

    tester
        .query(by_role(Role::Heading).having_name(eq("Presentational")))
        .expect_no_matching_element()
        .immediately()
}

#[dioxus_test::test]
fn aria_query_exposes_presentational_heading_as_generic_container() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query_all(by_role(Role::GenericContainer))
            .immediately()
            .iter()
            .any(|element| element.outer_html().contains("id=\"presentational\"")),
        eq(true)
    )
}

#[dioxus_test::test]
fn aria_query_preserves_heading_with_negative_tabindex() -> TestResult<()> {
    let tester = render(Accessibility);

    let element = tester
        .query(by_role(Role::Heading).having_name(eq("Negative tabindex")))
        .immediately()
        .unwrap();

    verify_that!(
        element.outer_html(),
        contains_substring("id=\"presentational-negative\"")
    )
}

#[dioxus_test::test]
fn aria_query_preserves_contenteditable_heading() -> TestResult<()> {
    let tester = render(Accessibility);

    let element = tester
        .query(by_role(Role::Heading).having_name(eq("Editable")))
        .immediately()
        .unwrap();

    verify_that!(
        element.outer_html(),
        contains_substring("id=\"presentational-editable\"")
    )
}

#[dioxus_test::test]
fn aria_query_ignores_disabled_attribute_on_non_control() -> TestResult<()> {
    let tester = render(Accessibility);

    let element = tester
        .query(by_role(Role::Heading).having_name(eq("Disabled attribute")))
        .immediately()
        .unwrap();

    verify_that!(
        element.outer_html(),
        contains_substring("id=\"presentational-disabled\"")
    )
}

#[dioxus_test::test]
fn aria_query_excludes_inert_heading() -> dioxus_test::Result<()> {
    let tester = render(Accessibility);

    tester
        .query(by_role(Role::Heading).having_name(eq("Inert")))
        .expect_no_matching_element()
        .immediately()
}

#[dioxus_test::test]
fn aria_query_preserves_otherwise_interactive_label() -> TestResult<()> {
    let tester = render(Accessibility);

    let labels = tester.query_all(by_role(Role::Label)).immediately();

    verify_that!(
        labels
            .iter()
            .any(|element| element.outer_html().contains("id=\"presentational-label\"")),
        eq(true)
    )
}

#[dioxus_test::test]
fn aria_query_preserves_interactive_presentation_role() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_name(eq("Still button")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"presentational-button\"")
    )
}

#[dioxus_test::test]
fn aria_name_includes_generated_content() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq(">Save !")))
            .immediately()
            .unwrap()
            .inner_html(),
        eq("Save")
    )
}

#[dioxus_test::test]
fn aria_name_uses_changed_live_input_value() -> TestResult<()> {
    let tester = render(Accessibility);
    tester.query("#live-input").immediately().unwrap();

    browser_element("#live-input")
        .unchecked_into::<web_sys::HtmlInputElement>()
        .set_value("changed");

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("Value: changed")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"live-target\"")
    )
}

#[dioxus_test::test]
fn aria_name_uses_changed_number_input_value() -> TestResult<()> {
    let tester = render(Accessibility);
    tester.query("#number-input").immediately().unwrap();

    browser_element("#number-input")
        .unchecked_into::<web_sys::HtmlInputElement>()
        .set_value("2");

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("Number: 2")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"number-target\"")
    )
}

#[dioxus_test::test]
fn aria_name_inserts_space_for_ruby() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("One Two")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"ruby\"")
    )
}

#[dioxus_test::test]
fn aria_name_does_not_insert_space_for_inline_list() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("OneTwo")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"inline-list\"")
    )
}

#[dioxus_test::test]
fn aria_queries_return_text_node_outer_html() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::TextRun))
            .immediately()
            .unwrap()
            .outer_html(),
        eq("Click me")
    )
}

#[dioxus_test::test]
fn aria_queries_return_empty_text_node_inner_html() -> TestResult<()> {
    let tester = render(Accessibility);

    verify_that!(
        tester
            .query(by_role(Role::TextRun))
            .immediately()
            .unwrap()
            .inner_html(),
        eq("")
    )
}

fn render_namespaced_accessibility() -> DocumentTester {
    let tester = render(Accessibility);
    tester.query("#namespace-target").immediately().unwrap();
    let document = web_sys::window().unwrap().document().unwrap();
    let svg = document
        .create_element_ns(Some("http://www.w3.org/2000/svg"), "svg")
        .unwrap();
    let link = document
        .create_element_ns(Some("http://www.w3.org/2000/svg"), "a")
        .unwrap();
    link.set_attribute("id", "svg-link").unwrap();
    link.set_attribute_ns(
        Some("http://www.w3.org/1999/xlink"),
        "xlink:href",
        "#target",
    )
    .unwrap();
    link.set_attribute_ns(Some("urn:example"), "foo:id", "namespaced-label")
        .unwrap();
    link.set_text_content(Some("SVG link"));
    svg.append_child(&link).unwrap();
    browser_element("#namespace-target")
        .parent_element()
        .unwrap()
        .append_child(&svg)
        .unwrap();
    tester
}

#[dioxus_test::test]
fn aria_queries_use_local_names_for_svg_link_name() -> TestResult<()> {
    let tester = render_namespaced_accessibility();

    verify_that!(
        tester
            .query(by_role(Role::Link).having_name(eq("SVG link")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"svg-link\"")
    )
}

#[dioxus_test::test]
fn aria_queries_use_local_names_for_fallback_button_name() -> TestResult<()> {
    let tester = render_namespaced_accessibility();

    verify_that!(
        tester
            .query(by_role(Role::Button).having_name(eq("Namespace fallback")))
            .immediately()
            .unwrap()
            .outer_html(),
        contains_substring("id=\"namespace-target\"")
    )
}

#[dioxus_test::test]
async fn mounted_data_can_focus_a_dynamically_inserted_element() -> dioxus_test::Result<()> {
    #[component]
    fn MountedFocus() -> Element {
        let mut show = use_signal(|| false);
        rsx! {
            button { id: "show-mounted", onclick: move |_| show.set(true), "show" }
            if show() {
                input {
                    id: "mounted-input",
                    onmounted: |event| {
                        let element = event.data();
                        spawn(async move {
                            let _ = element.set_focus(true).await;
                        });
                    },
                }
            }
        }
    }

    let tester = render(MountedFocus);

    tester.query("#show-mounted").click().await?;

    tester
        .query("#mounted-input")
        .expect(dioxus_test::matchers::has_focus())
        .await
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

/// The element in the browser. Looking it up through the tester mounts the app first, which
/// happens on first access.
fn mounted(tester: &DocumentTester, css: &str) -> web_sys::Element {
    element(tester, css);
    browser_element(css)
}

/// Dispatches an event on the element in the browser, as the browser would.
fn dispatch(tester: &DocumentTester, css: &str, event: &web_sys::Event) {
    mounted(tester, css).dispatch_event(event).unwrap();
}

/// An event with no data of its own. Whether it bubbles follows the event name, because the
/// interpreter listens at the root for the events which bubble.
fn plain_event(name: &str) -> web_sys::Event {
    let init = web_sys::EventInit::new();
    init.set_bubbles(dioxus_html::event_bubbles(name));
    web_sys::Event::new_with_event_init_dict(name, &init).unwrap()
}

fn animation_event() -> web_sys::AnimationEvent {
    let init = web_sys::AnimationEventInit::new();
    init.set_animation_name("fade");
    init.set_elapsed_time(0.5);
    init.set_bubbles(true);
    web_sys::AnimationEvent::new_with_event_init_dict("animationstart", &init).unwrap()
}

fn transition_event() -> web_sys::TransitionEvent {
    let init = web_sys::TransitionEventInit::new();
    init.set_property_name("opacity");
    init.set_elapsed_time(0.25);
    init.set_bubbles(true);
    web_sys::TransitionEvent::new_with_event_init_dict("transitionend", &init).unwrap()
}

fn composition_event() -> web_sys::CompositionEvent {
    let init = web_sys::CompositionEventInit::new();
    init.set_data("ab");
    init.set_bubbles(true);
    web_sys::CompositionEvent::new_with_event_init_dict("compositionstart", &init).unwrap()
}

fn before_input_event() -> web_sys::InputEvent {
    let init = web_sys::InputEventInit::new();
    init.set_input_type("insertText");
    init.set_data(Some("a"));
    init.set_bubbles(true);
    web_sys::InputEvent::new_with_event_init_dict("beforeinput", &init).unwrap()
}

/// Firefox's `ClipboardEventInit` has no `clipboardData` member and drops it, so the data is
/// defined on the event itself. Both browsers then expose it the way a real paste does.
fn clipboard_event() -> web_sys::ClipboardEvent {
    let init = web_sys::ClipboardEventInit::new();
    init.set_bubbles(true);
    let event = web_sys::ClipboardEvent::new_with_event_init_dict("paste", &init).unwrap();
    let descriptor = js_sys::Object::new();
    js_sys::Reflect::set(&descriptor, &"value".into(), &data_transfer("hello")).unwrap();
    js_sys::Reflect::define_property(&event, &"clipboardData".into(), &descriptor).unwrap();
    event
}

fn drag_event() -> web_sys::DragEvent {
    let init = web_sys::DragEventInit::new();
    init.set_data_transfer(Some(&data_transfer("dragged")));
    init.set_client_x(5);
    init.set_client_y(7);
    init.set_bubbles(true);
    web_sys::DragEvent::new_with_event_init_dict("dragstart", &init).unwrap()
}

fn auxclick_event() -> web_sys::PointerEvent {
    let init = web_sys::PointerEventInit::new();
    init.set_pointer_id(7);
    init.set_button(1);
    init.set_bubbles(true);
    web_sys::PointerEvent::new_with_event_init_dict("auxclick", &init).unwrap()
}

fn data_transfer(text: &str) -> web_sys::DataTransfer {
    let transfer = web_sys::DataTransfer::new().unwrap();
    transfer.set_data("text/plain", text).unwrap();
    transfer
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

/// Shows the value and the checked state which the handler reads from a checkbox.
#[component]
fn CheckboxEcho() -> Element {
    let mut state = use_signal(String::new);
    let echo = move |e: Event<FormData>| state.set(format!("{} {}", e.value(), e.checked()));
    rsx! {
        input { id: "unchecked", r#type: "checkbox", onchange: echo }
        input { id: "checked", r#type: "checkbox", checked: true, onchange: echo }
        pre { id: "echo", "{state}" }
    }
}

#[component]
fn MultipleSelectEcho() -> Element {
    let mut entries = use_signal(Vec::<String>::new);
    rsx! {
        select {
            id: "s",
            name: "fruit",
            multiple: true,
            onchange: move |e: Event<FormData>| {
                entries
                    .set(
                        e
                            .values()
                            .into_iter()
                            .filter_map(|(name, value)| match value {
                                FormValue::Text(text) => Some(format!("{name}={text}")),
                                FormValue::File(_) => None,
                            })
                            .collect(),
                    )
            },
            option { value: "apple", selected: true, "Apple" }
            option { value: "banana", "Banana" }
            option { value: "cherry", selected: true, "Cherry" }
        }
        pre { id: "echo", "{entries.read().join(\" \")}" }
    }
}

#[component]
fn BrokenImage() -> Element {
    rsx! { ImageStatus { src: "data:image/png;base64,invalid" } }
}

#[component]
fn ValidImage() -> Element {
    rsx! {
        ImageStatus { src: "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==" }
    }
}

#[component]
fn ImageStatus(src: String) -> Element {
    let mut status = use_signal(String::new);
    rsx! {
        img {
            src,
            onload: move |e: Event<ImageData>| status.set(format!("load:{}", e.load_error())),
            onerror: move |e: Event<ImageData>| status.set(format!("error:{}", e.load_error())),
        }
        pre { id: "status", "{status}" }
    }
}

/// Records what the handler for each kind of event reads from its event.
#[component]
fn EventProbe() -> Element {
    let mut last = use_signal(String::new);
    rsx! {
        div {
            id: "t",
            onanimationstart: move |e: Event<AnimationData>| {
                last.set(format!("animationstart:{}:{}", e.animation_name(), e.elapsed_time()))
            },
            ontransitionend: move |e: Event<TransitionData>| {
                // `TransitionData` has no accessors, so read the payload it carries.
                let data = e.downcast::<SerializedTransitionData>().unwrap();
                last.set(format!(
                    "transitionend:{}:{}",
                    data.property_name(),
                    data.elapsed_time()
                ))
            },
            oncompositionstart: move |e: Event<CompositionData>| {
                last.set(format!("compositionstart:{}", e.data().data()))
            },
            onpaste: move |e: Event<ClipboardData>| {
                last.set(format!("paste:{:?}", e.data_transfer().get_as_text()))
            },
            ondragstart: move |e: Event<DragData>| {
                let at = e.client_coordinates();
                last.set(format!(
                    "dragstart:{},{}:{:?}",
                    at.x,
                    at.y,
                    e.data_transfer().get_as_text()
                ))
            },
            onplay: move |_: Event<MediaData>| last.set("play".to_string()),
            oncancel: move |_: Event<CancelData>| last.set("cancel".to_string()),
            ontoggle: move |_: Event<ToggleData>| last.set("toggle".to_string()),
            onauxclick: move |e: Event<PointerData>| {
                last.set(format!("auxclick:{}", e.pointer_id()))
            },
            onscrollend: move |e: Event<ScrollData>| {
                last.set(format!("scrollend:{}", e.scroll_top()))
            },
        }
        input {
            id: "i",
            onbeforeinput: move |e: Event<BeforeInputData>| {
                last.set(format!(
                    "beforeinput:{:?}:{:?}:{}",
                    e.input_type(),
                    e.data().data(),
                    e.value()
                ))
            },
            onselect: move |e: Event<SelectionData>| {
                last.set(format!(
                    "select:{:?}",
                    e.selection().map(|selection| (selection.range(), selection.direction()))
                ))
            },
        }
        pre { id: "last", "{last}" }
    }
}

#[component]
fn ResizeProbe() -> Element {
    let mut last = use_signal(String::new);
    rsx! {
        div {
            style: "width:100px;height:50px;padding:10px;border:2px solid",
            onresize: move |e: Event<ResizeData>| {
                let border = e.get_border_box_size().unwrap();
                let content = e.get_content_box_size().unwrap();
                last.set(format!(
                    "resize:{}x{}:{}x{}",
                    border.width, border.height, content.width, content.height
                ))
            },
        }
        pre { id: "last", "{last}" }
    }
}

#[component]
fn VisibleProbe() -> Element {
    let mut last = use_signal(String::new);
    rsx! {
        div {
            style: "width:100px;height:50px",
            onvisible: move |e: Event<VisibleData>| {
                last.set(format!(
                    "visible:{}:{}:{}",
                    e.is_intersecting().unwrap(),
                    e.get_intersection_ratio().unwrap(),
                    e.get_bounding_client_rect().unwrap().size.width
                ))
            },
        }
        pre { id: "last", "{last}" }
    }
}

/// The form is valid. The required input is outside it, so that it does not make the form invalid.
/// `FormData::valid` only reports whether the value is empty, so the handlers read the validity
/// which the payload carries.
#[component]
fn FormProbe() -> Element {
    let mut last = use_signal(String::new);
    rsx! {
        form {
            id: "f",
            onsubmit: move |e: Event<FormData>| {
                let valid = e.downcast::<SerializedFormData>().unwrap().valid;
                last.set(format!("submit:{:?}:{}", e.get("a"), valid))
            },
            input { name: "a", value: "1" }
        }
        input {
            id: "r",
            required: true,
            oninvalid: move |e: Event<FormData>| {
                let valid = e.downcast::<SerializedFormData>().unwrap().valid;
                last.set(format!("invalid:{valid}"))
            },
        }
        pre { id: "last", "{last}" }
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

const ACCESSIBILITY_CSS: &str = r#"
.generated::before { content: ">"; }
.generated::after { content: "!"; display: inline-block; }
"#;

#[component]
fn Accessibility() -> Element {
    rsx! {
        style { {ACCESSIBILITY_CSS} }
        button { id: "content", "Click me" }
        span { id: "external", "External label" }
        button { id: "labelled", "aria-labelledby": "external", "Ignored" }
        label { r#for: "field", "Your name" }
        input { id: "field", placeholder: "Placeholder" }
        input { id: "tooltip", title: "Input tooltip" }
        h2 { id: "heading", "Heading" }
        button {
            id: "described",
            "aria-label": "Described",
            "aria-describedby": "description",
        }
        span { id: "description", "Description" }
        button {
            id: "states",
            "aria-expanded": "true",
            "aria-disabled": "true",
            "aria-selected": "true",
            "State",
        }
        div {
            style: "display: none",
            button { id: "css-hidden-button", "CSS hidden" }
        }
        div {
            "aria-hidden": "true",
            button { id: "aria-hidden-button", "ARIA hidden" }
        }
        h1 { id: "presentational", role: "none", "Presentational" }
        label { id: "presentational-label", role: "none", "Interactive label" }
        h1 {
            id: "presentational-negative",
            role: "none",
            tabindex: "-1",
            "Negative tabindex",
        }
        h1 {
            id: "presentational-editable",
            role: "none",
            contenteditable: true,
            "Editable",
        }
        h1 {
            id: "presentational-disabled",
            role: "none",
            "disabled": true,
            tabindex: "0",
            "Disabled attribute",
        }
        h1 {
            id: "presentational-inert",
            role: "none",
            inert: true,
            tabindex: "0",
            "Inert",
        }
        button { id: "presentational-button", role: "presentation", "Still button" }
        button { id: "generated", class: "generated", "Save" }
        button { id: "live-target", "aria-labelledby": "live-label", "Fallback" }
        span {
            id: "live-label",
            "Value:",
            input { id: "live-input", value: "initial" },
        }
        button { id: "number-target", "aria-labelledby": "number-label", "Fallback" }
        span {
            id: "number-label",
            "Number:",
            input { id: "number-input", r#type: "number", value: "1" },
        }
        button { id: "ruby", "One", span { style: "display: ruby", "Two" } }
        button {
            id: "inline-list",
            "One",
            span { style: "display: inline list-item", "Two" },
        }
        button {
            id: "namespace-target",
            "aria-labelledby": "namespaced-label",
            "Namespace fallback",
        }
    }
}
