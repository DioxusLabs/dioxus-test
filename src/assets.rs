//! Naming of assets, shared by the backends which can serve registered assets.

/// Returns the name under which an asset is registered, given either the name the test uses or
/// the URL the app asks for.
///
/// This is the file name without the directories, the query and the content hash which the
/// Dioxus bundler adds: `/assets/focus-trap-dxh1a2b3c.js` and `src/js/focus-trap.js` are both
/// `focus-trap.js`.
#[cfg_attr(
    not(all(target_arch = "wasm32", target_os = "unknown")),
    allow(dead_code)
)]
pub(crate) fn asset_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let file = path.rsplit('/').next().unwrap_or(path);
    let Some((stem, extension)) = file.rsplit_once('.') else {
        return file.to_string();
    };
    match stem.rsplit_once("-dxh") {
        Some((base, hash)) if !hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit()) => {
            format!("{base}.{extension}")
        }
        _ => file.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::asset_name;

    #[test]
    fn strips_directories_and_the_bundler_hash() {
        assert_eq!(
            asset_name("/assets/focus-trap-dxh1a2b3c.js"),
            "focus-trap.js"
        );
        assert_eq!(
            asset_name("/base/assets/app.min-dxhABC123.css"),
            "app.min.css"
        );
    }

    #[test]
    fn leaves_plain_names_and_paths_to_the_file_name() {
        assert_eq!(asset_name("focus-trap.js"), "focus-trap.js");
        assert_eq!(asset_name("src/js/focus-trap.js"), "focus-trap.js");
    }

    #[test]
    fn ignores_query_and_fragment() {
        assert_eq!(asset_name("/assets/a-dxh1f.js?v=2#x"), "a.js");
    }

    #[test]
    fn only_strips_a_hex_hash() {
        assert_eq!(asset_name("/assets/a-dxhzzz.js"), "a-dxhzzz.js");
        assert_eq!(asset_name("/assets/a-dxh.js"), "a-dxh.js");
    }
}
