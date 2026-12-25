use crate::assets::AssetRegistry;
use dioxus::document::{Document, Eval, LinkProps, MetaProps, ScriptProps, StyleProps};
use dioxus_web::WebDocument;
use std::{cell::RefCell, rc::Rc};

/// The document which the app sees on the web backend. It is `dioxus-web`'s document, except that
/// scripts and stylesheets which the test registered are inserted with their contents instead of
/// being requested by URL.
///
/// Without the Dioxus CLI, an `asset!` resolves to a URL which the server of the test runner does
/// not serve, and which does not even say which file it is. See
/// [crate::DocumentTester::with_asset].
pub(super) struct TestDocument {
    inner: WebDocument,
    assets: Assets,
}

impl TestDocument {
    pub(super) fn new(assets: Assets) -> Self {
        Self {
            inner: WebDocument,
            assets,
        }
    }
}

impl Document for TestDocument {
    fn eval(&self, js: String) -> Eval {
        self.inner.eval(js)
    }

    fn set_title(&self, title: String) {
        self.inner.set_title(title)
    }

    fn create_head_component(&self) -> bool {
        self.inner.create_head_component()
    }

    fn create_meta(&self, props: MetaProps) {
        self.inner.create_meta(props)
    }

    fn create_style(&self, props: StyleProps) {
        self.inner.create_style(props)
    }

    fn create_script(&self, props: ScriptProps) {
        let contents = match props.src.as_deref() {
            Some(src) => self.registered(src, "js"),
            None => Vec::new(),
        };
        if contents.is_empty() {
            return self.inner.create_script(props);
        }
        let attributes: Vec<_> = props
            .attributes()
            .into_iter()
            .filter(|(name, _)| *name != "src")
            .collect();
        for contents in contents {
            append_to_head("script", &attributes, &contents);
        }
    }

    fn create_link(&self, props: LinkProps) {
        let contents = match (props.rel.as_deref(), props.href.as_deref()) {
            (Some("stylesheet"), Some(href)) => self.registered(href, "css"),
            _ => Vec::new(),
        };
        if contents.is_empty() {
            return self.inner.create_link(props);
        }
        let attributes: Vec<_> = props
            .attributes()
            .into_iter()
            .filter(|(name, _)| !LINK_ONLY.contains(name))
            .collect();
        for contents in contents {
            append_to_head("style", &attributes, &contents);
        }
    }
}

pub(super) type Assets = Rc<RefCell<AssetRegistry>>;

/// Attributes of a `<link>` which mean nothing on the `<style>` that replaces it.
const LINK_ONLY: &[&str] = &[
    "href",
    "rel",
    "as",
    "sizes",
    "type",
    "hreflang",
    "integrity",
    "blocking",
    "crossOrigin",
    "referrerPolicy",
    "fetchPriority",
    "onload",
];

impl TestDocument {
    fn registered(&self, url: &str, extension: &str) -> Vec<String> {
        self.assets.borrow().find(url, extension)
    }
}

/// Appends an element with the given text to `<head>`.
///
/// Unlike `dioxus-web`, which queues head insertions as effects until after the current render,
/// this inserts the element immediately. An inline script therefore runs before this function
/// returns.
fn append_to_head(name: &str, attributes: &[(&str, String)], contents: &str) {
    let document = web_sys::window().unwrap().document().unwrap();
    let element = document.create_element(name).unwrap();
    for (attribute, value) in attributes {
        element.set_attribute(attribute, value).unwrap();
    }
    element.set_text_content(Some(contents));
    document.head().unwrap().append_child(&element).unwrap();
}
