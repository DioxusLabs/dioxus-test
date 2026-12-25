use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, parse_macro_input};

/// Marks a function as a test which runs on whichever platform it is compiled for.
///
/// On `wasm32-unknown-unknown` it expands to `#[wasm_bindgen_test]` and marks the test binary to
/// run in a browser. Everywhere else it expands to `#[tokio::test]` for an `async fn` and to
/// `#[test]` for a plain `fn`. Other attributes on the function, such as `#[ignore]`, are left for
/// the test attribute to handle.
///
/// Runtime dependencies are re-exported by `dioxus-test`, so downstream crates do not need direct
/// `tokio` or `wasm-bindgen-test` dependencies. Running in a browser needs `wasm-bindgen-test-runner`,
/// at the version of `wasm-bindgen` in the lockfile, and a WebDriver. The attribute emits the browser
/// configuration itself; no separate configuration call is needed.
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
        quote!(::dioxus_test::__private::tokio::test(
            crate = "::dioxus_test::__private::tokio"
        ))
    } else {
        quote!(::core::prelude::v1::test)
    };
    quote! {
        #[cfg_attr(not(all(target_arch = "wasm32", target_os = "unknown")), #native)]
        #[cfg_attr(
            all(target_arch = "wasm32", target_os = "unknown"),
            ::dioxus_test::__private::wasm_bindgen_test::wasm_bindgen_test(
                crate = ::dioxus_test::__private::wasm_bindgen_test
            )
        )]
        #function

        // The tests need a real DOM, so they only make sense in a browser. This marks the binary
        // for the test runner. It is harmless to repeat: the runner looks for the value in the
        // section the marker of every test adds to.
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        ::dioxus_test::__private::wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);
    }
    .into()
}
