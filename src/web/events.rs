//! Event payloads for the web backend.
//!
//! Handlers downcast the payload of an event to the type for that event, so the payload has to
//! match the event name. `dioxus-web` converts events with an `EventConverter` which is private to
//! that crate, so this builds the serialized form which `SerializedHtmlEventConverter` reads
//! instead, filled with the fields which are cheap to read from the browser's event. Files in a
//! data transfer or a form are not carried over, only text.

use dioxus_html::{
    AnimationData, BeforeInputData, CancelData, ClipboardData, CompositionData, DragData,
    FocusData, FormData, HtmlEventConverter, ImageData, KeyboardData, MediaData, MountedData,
    MountedError, MountedResult, MouseData, PlatformEventData, PointerData, RenderedElementBacking,
    ResizeData, ScrollData, SelectionData, SerializedAnimationData, SerializedBeforeInputData,
    SerializedHtmlEventConverter, SerializedImageData, SerializedMouseData, SerializedResizeData,
    SerializedSelectionData, SerializedTransitionData, SerializedVisibleData, ToggleData,
    TouchData, TransitionData, VisibleData, WheelData,
};
use serde_json::{Value, json};
use std::{any::Any, future::Future, pin::Pin};
use wasm_bindgen::{JsCast, JsValue};

/// The payload `SerializedHtmlEventConverter` expects for this event name. Handlers downcast to
/// the type for their event, so a mismatch is a panic in the converter.
pub(super) fn platform_data(name: &str, event: &web_sys::Event) -> PlatformEventData {
    use dioxus_html::{
        SerializedCancelData, SerializedClipboardData, SerializedCompositionData,
        SerializedDragData, SerializedFocusData, SerializedFormData, SerializedMediaData,
        SerializedPointerData, SerializedScrollData, SerializedToggleData, SerializedTouchData,
        SerializedWheelData,
    };

    let mut point = json!({
        "alt_key": false, "button": 0, "buttons": 0, "client_x": 0, "client_y": 0,
        "ctrl_key": false, "meta_key": false, "offset_x": 0, "offset_y": 0, "page_x": 0,
        "page_y": 0, "screen_x": 0, "screen_y": 0, "shift_key": false,
    });
    if let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() {
        point = json!({
            "alt_key": mouse.alt_key(), "button": mouse.button(), "buttons": mouse.buttons(),
            "client_x": mouse.client_x(), "client_y": mouse.client_y(),
            "ctrl_key": mouse.ctrl_key(), "meta_key": mouse.meta_key(),
            "offset_x": mouse.offset_x(), "offset_y": mouse.offset_y(),
            "page_x": mouse.page_x(), "page_y": mouse.page_y(),
            "screen_x": mouse.screen_x(), "screen_y": mouse.screen_y(),
            "shift_key": mouse.shift_key(),
        });
    }
    let extend = |base: &Value, extra: Value| {
        let mut merged = base.as_object().unwrap().clone();
        merged.extend(extra.as_object().unwrap().clone());
        Value::Object(merged)
    };

    if matches!(
        name,
        "touchstart" | "touchmove" | "touchend" | "touchcancel"
    ) {
        fn point(touch: &web_sys::Touch) -> Value {
            json!({
                "identifier": touch.identifier(),
                "client_x": touch.client_x(), "client_y": touch.client_y(),
                "page_x": touch.page_x(), "page_y": touch.page_y(),
                "screen_x": touch.screen_x(), "screen_y": touch.screen_y(),
                "force": touch.force(), "radius_x": touch.radius_x(),
                "radius_y": touch.radius_y(), "rotation_angle": touch.rotation_angle(),
            })
        }
        fn points(list: &web_sys::TouchList) -> Vec<Value> {
            (0..list.length())
                .filter_map(|index| list.item(index))
                .map(|touch| point(&touch))
                .collect()
        }
        if event.dyn_ref::<web_sys::TouchEvent>().is_none() {
            // Firefox desktop has no Touch constructor. `fire_touch` falls back to a
            // MouseEvent with the touch name, so reconstruct the serialized touch payload.
            let mouse = event.dyn_ref::<web_sys::MouseEvent>();
            let point = json!({
                "identifier": 0,
                "client_x": mouse.map_or(0, |event| event.client_x()),
                "client_y": mouse.map_or(0, |event| event.client_y()),
                "page_x": mouse.map_or(0, |event| event.page_x()),
                "page_y": mouse.map_or(0, |event| event.page_y()),
                "screen_x": mouse.map_or(0, |event| event.screen_x()),
                "screen_y": mouse.map_or(0, |event| event.screen_y()),
                "force": if matches!(name, "touchstart" | "touchmove") { 1.0 } else { 0.0 },
                "radius_x": 1.0, "radius_y": 1.0, "rotation_angle": 0.0,
            });
            let active = matches!(name, "touchstart" | "touchmove");
            let data: SerializedTouchData = serde_json::from_value(json!({
                "alt_key": mouse.is_some_and(|event| event.alt_key()),
                "ctrl_key": mouse.is_some_and(|event| event.ctrl_key()),
                "meta_key": mouse.is_some_and(|event| event.meta_key()),
                "shift_key": mouse.is_some_and(|event| event.shift_key()),
                "touches": if active { vec![point.clone()] } else { Vec::new() },
                "changed_touches": vec![point.clone()],
                "target_touches": if active { vec![point] } else { Vec::new() },
            }))
            .unwrap();
            return PlatformEventData::new(Box::new(data));
        }
        let touch_event = event.dyn_ref::<web_sys::TouchEvent>();
        let data: SerializedTouchData = serde_json::from_value(json!({
            "alt_key": touch_event.is_some_and(|event| event.alt_key()),
            "ctrl_key": touch_event.is_some_and(|event| event.ctrl_key()),
            "meta_key": touch_event.is_some_and(|event| event.meta_key()),
            "shift_key": touch_event.is_some_and(|event| event.shift_key()),
            "touches": touch_event.map_or_else(Vec::new, |event| points(&event.touches())),
            "changed_touches": touch_event.map_or_else(Vec::new, |event| points(&event.changed_touches())),
            "target_touches": touch_event.map_or_else(Vec::new, |event| points(&event.target_touches())),
        }))
        .unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if name.contains("pointer") || name == "auxclick" {
        let pointer = event.dyn_ref::<web_sys::PointerEvent>().map(|pointer| {
            json!({
                "pointer_id": pointer.pointer_id(),
                "width": pointer.width() as f64,
                "height": pointer.height() as f64,
                "pressure": pointer.pressure(),
                "tangential_pressure": pointer.tangential_pressure(),
                "tilt_x": pointer.tilt_x(),
                "tilt_y": pointer.tilt_y(),
                "twist": pointer.twist(),
                "pointer_type": pointer.pointer_type(),
                "is_primary": pointer.is_primary(),
            })
        });
        let data = extend(
            &point,
            pointer.unwrap_or_else(|| {
                json!({
                    "pointer_id": 0, "width": 1.0, "height": 1.0, "pressure": 0.0,
                    "tangential_pressure": 0.0, "tilt_x": 0, "tilt_y": 0, "twist": 0,
                    "pointer_type": "mouse", "is_primary": true,
                })
            }),
        );
        let data: SerializedPointerData = serde_json::from_value(data).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if name == "wheel" {
        let (mut dx, mut dy, mut dz, mut mode) = (0.0, 0.0, 0.0, 0);
        if let Some(wheel) = event.dyn_ref::<web_sys::WheelEvent>() {
            (dx, dy, dz, mode) = (
                wheel.delta_x(),
                wheel.delta_y(),
                wheel.delta_z(),
                wheel.delta_mode(),
            );
        }
        let data = extend(
            &point,
            json!({"delta_mode": mode, "delta_x": dx, "delta_y": dy, "delta_z": dz}),
        );
        let data: SerializedWheelData = serde_json::from_value(data).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "keydown" | "keyup" | "keypress")
        && let Some(keyboard) = event.dyn_ref::<web_sys::KeyboardEvent>()
    {
        use dioxus_html::{Code, Key, Location, Modifiers, NamedKey, SerializedKeyboardData};
        use std::str::FromStr;
        let mut modifiers = Modifiers::empty();
        modifiers.set(Modifiers::CONTROL, keyboard.ctrl_key());
        modifiers.set(Modifiers::SHIFT, keyboard.shift_key());
        modifiers.set(Modifiers::ALT, keyboard.alt_key());
        modifiers.set(Modifiers::META, keyboard.meta_key());
        let location = match keyboard.location() {
            1 => Location::Left,
            2 => Location::Right,
            3 => Location::Numpad,
            _ => Location::Standard,
        };
        let data = SerializedKeyboardData::new(
            Key::from_str(&keyboard.key()).unwrap_or(Key::Named(NamedKey::Unidentified)),
            Code::from_str(&keyboard.code()).unwrap_or(Code::Unidentified),
            location,
            keyboard.repeat(),
            modifiers,
            keyboard.is_composing(),
        );
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "focus" | "blur" | "focusin" | "focusout") {
        return PlatformEventData::new(Box::new(SerializedFocusData::default()));
    }
    if matches!(name, "input" | "change") {
        let data = SerializedFormData::new(target_value(event), selected_options(event));
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "submit" | "reset" | "invalid") {
        return PlatformEventData::new(Box::new(form_data(event)));
    }
    if matches!(
        name,
        "animationstart" | "animationend" | "animationiteration"
    ) {
        return PlatformEventData::new(Box::new(animation_data(event)));
    }
    if name == "transitionend" {
        return PlatformEventData::new(Box::new(transition_data(event)));
    }
    if matches!(
        name,
        "compositionstart" | "compositionupdate" | "compositionend"
    ) {
        let data = event
            .dyn_ref::<web_sys::CompositionEvent>()
            .and_then(|composition| composition.data())
            .unwrap_or_default();
        let data: SerializedCompositionData =
            serde_json::from_value(json!({ "data": data })).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if name == "beforeinput" {
        return PlatformEventData::new(Box::new(before_input_data(event)));
    }
    if matches!(name, "copy" | "cut" | "paste") {
        let transfer = event
            .dyn_ref::<web_sys::ClipboardEvent>()
            .and_then(|clipboard| clipboard.clipboard_data());
        let data: SerializedClipboardData =
            serde_json::from_value(json!({ "data_transfer": data_transfer_json(transfer) }))
                .unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(
        name,
        "drag"
            | "dragend"
            | "dragenter"
            | "dragexit"
            | "dragleave"
            | "dragover"
            | "dragstart"
            | "drop"
    ) {
        let transfer = event
            .dyn_ref::<web_sys::DragEvent>()
            .and_then(|drag| drag.data_transfer());
        let data: SerializedDragData = serde_json::from_value(
            json!({ "mouse": point, "data_transfer": data_transfer_json(transfer) }),
        )
        .unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "select" | "selectstart" | "selectionchange") {
        return PlatformEventData::new(Box::new(selection_data(event)));
    }
    if name == "resize" {
        return PlatformEventData::new(Box::new(resize_data(event)));
    }
    if name == "visible" {
        return PlatformEventData::new(Box::new(visible_data(event)));
    }
    if matches!(
        name,
        "abort"
            | "canplay"
            | "canplaythrough"
            | "durationchange"
            | "emptied"
            | "encrypted"
            | "ended"
            | "loadeddata"
            | "loadedmetadata"
            | "loadstart"
            | "pause"
            | "play"
            | "playing"
            | "progress"
            | "ratechange"
            | "seeked"
            | "seeking"
            | "stalled"
            | "suspend"
            | "timeupdate"
            | "volumechange"
            | "waiting"
    ) {
        let data: SerializedMediaData = serde_json::from_value(json!({})).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if name == "cancel" {
        let data: SerializedCancelData = serde_json::from_value(json!({})).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "toggle" | "beforetoggle") {
        let data: SerializedToggleData = serde_json::from_value(json!({})).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "load" | "error") {
        let data: SerializedImageData =
            serde_json::from_value(json!({ "load_error": name == "error" })).unwrap();
        return PlatformEventData::new(Box::new(data));
    }
    if matches!(name, "scroll" | "scrollend") {
        let element = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
        let data = SerializedScrollData {
            scroll_top: element
                .as_ref()
                .map_or(0.0, |element| element.scroll_top() as f64),
            scroll_left: element
                .as_ref()
                .map_or(0.0, |element| element.scroll_left() as f64),
            scroll_width: element.as_ref().map_or(0, |element| element.scroll_width()),
            scroll_height: element
                .as_ref()
                .map_or(0, |element| element.scroll_height()),
            client_width: element.as_ref().map_or(0, |element| element.client_width()),
            client_height: element
                .as_ref()
                .map_or(0, |element| element.client_height()),
        };
        return PlatformEventData::new(Box::new(data));
    }
    let data: SerializedMouseData = serde_json::from_value(point).unwrap();
    PlatformEventData::new(Box::new(data))
}

/// The value of the element the event was dispatched on, as `dioxus-web` reads it: whether a
/// checkbox is checked, which is what `FormData::checked` reads; the value of any other form
/// control; and otherwise the text content, which is what a `contenteditable` element holds.
fn target_value(event: &web_sys::Event) -> String {
    event
        .target()
        .and_then(|t| {
            t.dyn_ref::<web_sys::HtmlInputElement>()
                .map(|i| match i.type_().as_str() {
                    "checkbox" => i.checked().to_string(),
                    _ => i.value(),
                })
                .or_else(|| {
                    t.dyn_ref::<web_sys::HtmlTextAreaElement>()
                        .map(|a| a.value())
                })
                .or_else(|| t.dyn_ref::<web_sys::HtmlSelectElement>().map(|s| s.value()))
                .or_else(|| {
                    t.dyn_ref::<web_sys::HtmlElement>()
                        .and_then(|e| e.text_content())
                })
        })
        .unwrap_or_default()
}

/// One entry for each selected option of the `<select>` the event was dispatched on, keyed by the
/// name of the `<select>`. Other targets have none.
fn selected_options(event: &web_sys::Event) -> Vec<dioxus_html::SerializedFormObject> {
    let Some(select) = event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::HtmlSelectElement>().ok())
    else {
        return Vec::new();
    };
    let options = select.query_selector_all("option:checked").unwrap();
    (0..options.length())
        .filter_map(|index| options.item(index))
        .map(|option| dioxus_html::SerializedFormObject {
            key: select.name(),
            text: Some(
                option
                    .unchecked_into::<web_sys::HtmlOptionElement>()
                    .value(),
            ),
            file: None,
        })
        .collect()
}

/// The text entries of the form which received a `submit` or `reset` event. The data is valid
/// unless the target matches `:invalid`, which covers a form with an invalid control as well as
/// the control which received an `invalid` event.
fn form_data(event: &web_sys::Event) -> dioxus_html::SerializedFormData {
    let target = event.target();
    let values: Vec<Value> = target
        .as_ref()
        .and_then(|target| target.dyn_ref::<web_sys::HtmlFormElement>())
        .and_then(|form| web_sys::FormData::new_with_form(form).ok())
        .map(|entries| {
            js_sys::Array::from(&entries)
                .iter()
                .filter_map(|entry| {
                    let entry: js_sys::Array = entry.unchecked_into();
                    Some(json!({
                        "key": entry.get(0).as_string()?,
                        "text": entry.get(1).as_string()?,
                        "file": null,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    let valid = !target
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|element| element.matches(":invalid").unwrap_or(false));
    serde_json::from_value(json!({
        "value": target_value(event),
        "values": values,
        "valid": valid,
    }))
    .unwrap()
}

fn animation_data(event: &web_sys::Event) -> SerializedAnimationData {
    let animation = event.dyn_ref::<web_sys::AnimationEvent>();
    serde_json::from_value(json!({
        "animation_name": animation.map(|animation| animation.animation_name()).unwrap_or_default(),
        "pseudo_element": animation.map(|animation| animation.pseudo_element()).unwrap_or_default(),
        "elapsed_time": animation.map_or(0.0, |animation| animation.elapsed_time()),
    }))
    .unwrap()
}

fn transition_data(event: &web_sys::Event) -> SerializedTransitionData {
    let transition = event.dyn_ref::<web_sys::TransitionEvent>();
    serde_json::from_value(json!({
        "property_name": transition.map(|transition| transition.property_name()).unwrap_or_default(),
        "pseudo_element": transition.map(|transition| transition.pseudo_element()).unwrap_or_default(),
        "elapsed_time": transition.map_or(0.0, |transition| transition.elapsed_time()),
    }))
    .unwrap()
}

fn before_input_data(event: &web_sys::Event) -> SerializedBeforeInputData {
    let input = event.dyn_ref::<web_sys::InputEvent>();
    SerializedBeforeInputData::new(
        input.map(|input| input.input_type()).unwrap_or_default(),
        input.and_then(|input| input.data()),
        input.is_some_and(|input| input.is_composing()),
        target_value(event),
    )
}

/// The text formats of a clipboard or drag data transfer. Files are not carried over.
fn data_transfer_json(transfer: Option<web_sys::DataTransfer>) -> Value {
    let Some(transfer) = transfer else {
        return json!({ "items": [], "files": [], "effect_allowed": "none", "drop_effect": "none" });
    };
    let items: Vec<Value> = transfer
        .types()
        .iter()
        .filter_map(|format| format.as_string())
        .filter(|format| format != "Files")
        .map(|format| {
            json!({
                "kind": "string",
                "type_": format,
                "data": transfer.get_data(&format).unwrap_or_default(),
            })
        })
        .collect();
    json!({
        "items": items,
        "files": [],
        "effect_allowed": transfer.effect_allowed(),
        "drop_effect": transfer.drop_effect(),
    })
}

/// The selection of the text control the event was dispatched on. Other targets, such as the
/// document for `selectionchange`, have no selection offsets.
fn selection_data(event: &web_sys::Event) -> SerializedSelectionData {
    let target = event.target().map_or(JsValue::UNDEFINED, JsValue::from);
    let offset = |key: &str| js_get(&target, key).as_f64().map(|offset| offset as usize);
    serde_json::from_value(json!({
        "selection_start": offset("selectionStart"),
        "selection_end": offset("selectionEnd"),
        "selection_direction": js_get(&target, "selectionDirection").as_string(),
    }))
    .unwrap()
}

/// The interpreter observes an element with a `ResizeObserver` and dispatches its entry as the
/// `detail` of a `resize` event, which is what `dioxus-web` converts too.
fn resize_data(event: &web_sys::Event) -> SerializedResizeData {
    let entry = js_get(event.as_ref(), "detail");
    let size = |key: &str| {
        let first = js_sys::Reflect::get_u32(&js_get(&entry, key), 0).unwrap_or(JsValue::UNDEFINED);
        json!([
            js_number(&first, "inlineSize"),
            js_number(&first, "blockSize")
        ])
    };
    serde_json::from_value(json!({
        "border_box_size": size("borderBoxSize"),
        "content_box_size": size("contentBoxSize"),
    }))
    .unwrap()
}

/// The interpreter observes an element with an `IntersectionObserver` and dispatches its entry as
/// the `detail` of a `visible` event, which is what `dioxus-web` converts too.
fn visible_data(event: &web_sys::Event) -> SerializedVisibleData {
    let entry = js_get(event.as_ref(), "detail");
    let rect = |key: &str| {
        let rect = js_get(&entry, key);
        json!({
            "bottom": js_number(&rect, "bottom"),
            "height": js_number(&rect, "height"),
            "left": js_number(&rect, "left"),
            "right": js_number(&rect, "right"),
            "top": js_number(&rect, "top"),
            "width": js_number(&rect, "width"),
            "x": js_number(&rect, "x"),
            "y": js_number(&rect, "y"),
        })
    };
    serde_json::from_value(json!({
        "bounding_client_rect": rect("boundingClientRect"),
        "intersection_ratio": js_number(&entry, "intersectionRatio"),
        "intersection_rect": rect("intersectionRect"),
        "is_intersecting": js_get(&entry, "isIntersecting").as_bool().unwrap_or(false),
        "root_bounds": rect("rootBounds"),
        "time_ms": js_number(&entry, "time") as u64,
    }))
    .unwrap()
}

/// A property of a JavaScript object, or `undefined` when the object has none.
fn js_get(target: &JsValue, key: &str) -> JsValue {
    js_sys::Reflect::get(target, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

fn js_number(target: &JsValue, key: &str) -> f64 {
    js_get(target, key).as_f64().unwrap_or(0.0)
}

/// Converts ordinary events from their serialized payloads, but preserves the live browser
/// element carried by a synthetic `mounted` event.
pub(super) struct WebEventConverter;

macro_rules! delegate_serialized {
    ($($method:ident($data:ty)),* $(,)?) => {
        $(
            fn $method(&self, event: &PlatformEventData) -> $data {
                let converter = SerializedHtmlEventConverter;
                converter.$method(event)
            }
        )*
    };
}

impl HtmlEventConverter for WebEventConverter {
    delegate_serialized! {
        convert_animation_data(AnimationData),
        convert_before_input_data(BeforeInputData),
        convert_cancel_data(CancelData),
        convert_clipboard_data(ClipboardData),
        convert_composition_data(CompositionData),
        convert_drag_data(DragData),
        convert_focus_data(FocusData),
        convert_form_data(FormData),
        convert_image_data(ImageData),
        convert_keyboard_data(KeyboardData),
        convert_media_data(MediaData),
        convert_mouse_data(MouseData),
        convert_pointer_data(PointerData),
        convert_resize_data(ResizeData),
        convert_scroll_data(ScrollData),
        convert_selection_data(SelectionData),
        convert_toggle_data(ToggleData),
        convert_touch_data(TouchData),
        convert_transition_data(TransitionData),
        convert_visible_data(VisibleData),
        convert_wheel_data(WheelData),
    }

    fn convert_mounted_data(&self, event: &PlatformEventData) -> MountedData {
        let element = event
            .downcast::<web_sys::Element>()
            .expect("mounted event should contain a web_sys::Element")
            .clone();
        MountedData::new(WebMountedElement(element))
    }
}

struct WebMountedElement(web_sys::Element);

impl RenderedElementBacking for WebMountedElement {
    fn as_any(&self) -> &dyn Any {
        &self.0
    }

    fn set_focus(&self, focus: bool) -> Pin<Box<dyn Future<Output = MountedResult<()>>>> {
        let result = self
            .0
            .dyn_ref::<web_sys::HtmlElement>()
            .ok_or_else(|| {
                MountedError::OperationFailed(Box::new(FocusError(self.0.clone().into())))
            })
            .and_then(|element| {
                let result = if focus {
                    element.focus()
                } else {
                    element.blur()
                };
                result.map_err(|error| MountedError::OperationFailed(Box::new(FocusError(error))))
            });
        Box::pin(async { result })
    }
}

#[derive(Debug)]
struct FocusError(wasm_bindgen::JsValue);

impl std::fmt::Display for FocusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "failed to change focus: {:?}", self.0)
    }
}

impl std::error::Error for FocusError {}
