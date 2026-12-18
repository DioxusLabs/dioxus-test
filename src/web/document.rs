//! The document which the app sees on the web backend. It is `dioxus-web`'s document, except that
//! scripts and stylesheets which the test registered are inserted with their contents instead of
//! being requested by URL.
//!
//! An `asset!` resolves to `/assets/<name>-dxh<hash>.<ext>` when no bundler is involved, and the
//! server of the test runner has no such file. See [crate::DocumentTester::with_asset].

use crate::assets::asset_name;
use dioxus::document::{Document, Eval, LinkProps, MetaProps, ScriptProps, StyleProps};
use dioxus_web::WebDocument;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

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
        match props.src.as_deref().and_then(|src| self.registered(src)) {
            Some(contents) => {
                let attributes: Vec<_> = props
                    .attributes()
                    .into_iter()
                    .filter(|(name, _)| *name != "src")
                    .collect();
                append_to_head("script", &attributes, &contents);
            }
            None => self.inner.create_script(props),
        }
    }

    fn create_link(&self, props: LinkProps) {
        let contents = match (props.rel.as_deref(), props.href.as_deref()) {
            (Some("stylesheet"), Some(href)) => self.registered(href),
            _ => None,
        };
        match contents {
            Some(contents) => {
                let attributes: Vec<_> = props
                    .attributes()
                    .into_iter()
                    .filter(|(name, _)| !LINK_ONLY.contains(name))
                    .collect();
                append_to_head("style", &attributes, &contents);
            }
            None => self.inner.create_link(props),
        }
    }
}

/// The contents of the registered assets by [asset_name].
pub(super) type Assets = Rc<RefCell<HashMap<String, String>>>;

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
    fn registered(&self, url: &str) -> Option<String> {
        self.assets.borrow().get(&asset_name(url)).cloned()
    }
}

/// Appends an element with the given text to `<head>`. Unlike `dioxus-web`, which waits for the
/// end of the render, this happens at once, so that a script has run by the time the app goes on.
fn append_to_head(name: &str, attributes: &[(&str, String)], contents: &str) {
    let document = web_sys::window().unwrap().document().unwrap();
    let element = document.create_element(name).unwrap();
    for (attribute, value) in attributes {
        element.set_attribute(attribute, value).unwrap();
    }
    element.set_text_content(Some(contents));
    document.head().unwrap().append_child(&element).unwrap();
}
