//! The backend which runs a Dioxus app in the page of a browser. It is the default on
//! `wasm32-unknown-unknown`.

mod accessibility;
mod backend;
mod document;
mod driver;
mod events;
mod node;

pub use backend::WebBackend;
pub(super) use node::{WebNode, element_handle, node_handle};
