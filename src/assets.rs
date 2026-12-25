//! The assets which a test registered, and how a request for one is matched to them.

/// Returns the name under which an asset is registered, given either the name the test uses or
/// the URL the app asks for.
///
/// This is the file name without the directories, the query and the content hash which the
/// Dioxus bundler adds: `/assets/focus-trap-dxh1a2b3c.js` and `src/js/focus-trap.js` are both
/// `focus-trap.js`.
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

/// What an `asset!` resolves to, when the Dioxus CLI has not processed the binary, contains this.
/// Every asset resolves to the same text then, so the URL does not say which file it is.
fn is_unresolved(url: &str) -> bool {
    url.contains("replaced by dx")
}

/// The contents of the assets which a test registered, by name.
#[derive(Default)]
pub(crate) struct AssetRegistry {
    entries: Vec<(String, String)>,
}

impl AssetRegistry {
    pub(crate) fn register(&mut self, name: &str, contents: &str) {
        let name = asset_name(name);
        match self
            .entries
            .iter_mut()
            .find(|(existing, _)| *existing == name)
        {
            Some((_, existing)) => *existing = contents.to_string(),
            None => self.entries.push((name, contents.to_string())),
        }
    }

    /// Returns the contents to insert for a request for `url` of a file with the given
    /// `extension` (`js` or `css`), or nothing if the request is not for a registered asset.
    ///
    /// A URL with a file name is matched by it. An unresolved one (see [is_unresolved]) is matched
    /// by the extension alone, since nothing else tells the files apart. That yields every
    /// registered file of that kind.
    pub(crate) fn find(&self, url: &str, extension: &str) -> Vec<String> {
        let name = asset_name(url);
        if let Some((_, contents)) = self.entries.iter().find(|(existing, _)| *existing == name) {
            return vec![contents.clone()];
        }
        if !is_unresolved(url) {
            return Vec::new();
        }
        let suffix = format!(".{extension}");
        self.entries
            .iter()
            .filter(|(existing, _)| existing.ends_with(&suffix))
            .map(|(_, contents)| contents.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{AssetRegistry, asset_name};
    use test_that::prelude::*;

    const UNRESOLVED: &str = "/assets/This should be replaced by dx as part of the build process.";

    fn registry() -> AssetRegistry {
        let mut registry = AssetRegistry::default();
        registry.register("src/js/trap.js", "trap");
        registry.register("style.css", "style");
        registry
    }

    #[dioxus_test::test]
    fn finds_an_asset_by_the_name_in_the_url() -> TestResult<()> {
        verify_that!(registry().find("/assets/trap-dxh1f.js", "js"), eq(["trap"]))
    }

    #[dioxus_test::test]
    fn an_unresolved_url_gets_the_registered_files_of_its_kind() -> TestResult<()> {
        verify_that!(registry().find(UNRESOLVED, "js"), eq(["trap"]))?;
        verify_that!(registry().find(UNRESOLVED, "css"), eq(["style"]))?;

        verify_that!(registry().find(UNRESOLVED, "png"), is_empty())
    }

    #[dioxus_test::test]
    fn a_url_naming_another_file_gets_nothing() -> TestResult<()> {
        verify_that!(registry().find("/assets/other-dxh1f.js", "js"), is_empty())
    }

    #[dioxus_test::test]
    fn registering_a_name_again_replaces_it() -> TestResult<()> {
        let mut registry = registry();

        registry.register("trap.js", "new");

        verify_that!(registry.find("/assets/trap.js", "js"), eq(["new"]))
    }

    #[dioxus_test::test]
    fn strips_directories_and_the_bundler_hash() -> TestResult<()> {
        verify_that!(
            asset_name("/assets/focus-trap-dxh1a2b3c.js"),
            eq("focus-trap.js")
        )?;

        verify_that!(
            asset_name("/base/assets/app.min-dxhABC123.css"),
            eq("app.min.css")
        )
    }

    #[dioxus_test::test]
    fn leaves_plain_names_and_paths_to_the_file_name() -> TestResult<()> {
        verify_that!(asset_name("focus-trap.js"), eq("focus-trap.js"))?;

        verify_that!(asset_name("src/js/focus-trap.js"), eq("focus-trap.js"))
    }

    #[dioxus_test::test]
    fn ignores_query_and_fragment() -> TestResult<()> {
        verify_that!(asset_name("/assets/a-dxh1f.js?v=2#x"), eq("a.js"))
    }

    #[dioxus_test::test]
    fn only_strips_a_hex_hash() -> TestResult<()> {
        verify_that!(asset_name("/assets/a-dxhzzz.js"), eq("a-dxhzzz.js"))?;

        verify_that!(asset_name("/assets/a-dxh.js"), eq("a-dxh.js"))
    }
}
