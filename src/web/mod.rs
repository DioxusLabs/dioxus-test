//! The backend which runs a Dioxus app in the page of a browser. It is the default on
//! `wasm32-unknown-unknown`.

mod backend;
mod driver;
mod events;

pub(crate) use backend::WebBackend;
