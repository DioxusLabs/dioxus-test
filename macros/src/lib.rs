use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, parse_macro_input};

/// Marks a function as a test which runs on whichever platform it is compiled for.
///
/// On `wasm32-unknown-unknown` it expands to `#[wasm_bindgen_test]`, so that the test runs in a
/// browser. Everywhere else it expands to `#[tokio::test]` for an `async fn` and to `#[test]` for a
/// plain `fn`. Other attributes on the function, such as `#[ignore]`, are left for the test
/// attribute to handle.
///
/// The crate using the macro needs `tokio` (with the `rt` and `macros` features) as a
/// dev-dependency for native targets, and `wasm-bindgen-test` as a dev-dependency for wasm. A test
/// binary which runs in a browser also needs `wasm_bindgen_test_configure!(run_in_browser);` once.
#[proc_macro_attribute]
pub fn test(args: TokenStream, item: TokenStream) -> TokenStream {
    let args = proc_macro2::TokenStream::from(args);
    if !args.is_empty() {
        return syn::Error::new_spanned(args, "`#[dioxus_test::test]` takes no arguments")
            .to_compile_error()
            .into();
    }
    let function = parse_macro_input!(item as ItemFn);
    let native = if function.sig.asyncness.is_some() {
        quote!(::tokio::test)
    } else {
        quote!(::core::prelude::v1::test)
    };
    quote! {
        #[cfg_attr(not(all(target_arch = "wasm32", target_os = "unknown")), #native)]
        #[cfg_attr(
            all(target_arch = "wasm32", target_os = "unknown"),
            ::wasm_bindgen_test::wasm_bindgen_test
        )]
        #function
    }
    .into()
}
