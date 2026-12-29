//! Caret-driven completion for XIDL.
//!
//! [`completions`] classifies the caret position with [`context::context_at`]
//! and turns the resulting [`Site`] into provider [`CompletionItem`]s:
//! annotations after `@`, declaration keywords/HTTP verbs with snippet
//! skeletons, built-in types in type positions, project middleware names inside
//! `@middlewares`/`@middleware_replace_map` values, and project `.xidl` paths
//! inside `include { "…" }`.
//!
//! All project data comes through the [`ProjectFiles`] port; this module has no
//! host calls and can be tested with in-memory substitutes.

mod annotations;
mod context;
mod include_paths;
mod keywords;
mod middleware;

use openidea_plugin::providers::{CompletionItem, CompletionKind, Document as ProviderDocument};
use openidea_plugin::{Position, Range, text};

use self::context::{Site, context_at};
use crate::project_files::ProjectFiles;

/// Completion items at `at` for `doc`.
pub(crate) fn completions(
    doc: &ProviderDocument,
    at: Position,
    _trigger: Option<&str>,
    project: &dyn ProjectFiles,
) -> Vec<CompletionItem> {
    let Some(offset) = text::offset(&doc.text, at) else {
        return Vec::new();
    };
    items_at(&doc.text, doc.path.as_str(), offset, project)
}

/// Pure core: completion items at the byte `offset` of `text` for the document
/// at `doc_path`.
pub(crate) fn items_at(
    text: &str,
    doc_path: &str,
    offset: usize,
    project: &dyn ProjectFiles,
) -> Vec<CompletionItem> {
    let site = context_at(text, offset);
    let mut items = match site {
        Site::None => Vec::new(),
        Site::Annotation { prefix, replace } => {
            let range = byte_range_to_position(text, replace);
            annotations::items(prefix, range)
        }
        Site::Keyword {
            prefix,
            replace,
            scope,
        } => {
            let range = byte_range_to_position(text, replace);
            keywords::keyword_items(prefix, range, scope)
        }
        Site::Type { prefix, replace } => {
            let range = byte_range_to_position(text, replace);
            keywords::type_items(prefix, range)
        }
        Site::IncludePath {
            typed,
            content,
            closed,
        } => {
            let range = byte_range_to_position(text, content);
            include_paths::items(project, doc_path, typed, closed, range)
        }
        Site::MiddlewareList { typed, replace } => {
            let range = byte_range_to_position(text, replace);
            middleware::list_items(text, doc_path, project, typed, range)
        }
        Site::MiddlewareReplace {
            typed,
            replace,
            has_colon,
        } => {
            let range = byte_range_to_position(text, replace);
            middleware::replace_items(text, doc_path, project, typed, range, has_colon)
        }
    };
    dedup(&mut items);
    items
}

fn byte_range_to_position(text: &str, range: std::ops::Range<usize>) -> Range {
    Range::new(
        text::position(text, range.start),
        text::position(text, range.end),
    )
}

/// Drop items that would show and insert the same text at the same place.
fn dedup(items: &mut Vec<CompletionItem>) {
    let mut seen: Vec<(String, Option<CompletionKind>, String, Option<Range>)> = Vec::new();
    items.retain(|item| {
        let key = (
            item.label.clone(),
            item.kind,
            item.insert_text.clone(),
            item.replace,
        );
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
}

/// Apply a completion item's edit to `text` at the caret byte `offset` (tests
/// and documentation use this to check what a user ends up with).
#[cfg(test)]
pub(crate) fn apply_item(text: &str, offset: usize, item: &CompletionItem) -> String {
    let range = match item.replace {
        Some(range) => {
            let start = text::offset(text, range.start).expect("range start");
            let end = text::offset(text, range.end).expect("range end");
            (start, end)
        }
        None => (offset, offset),
    };
    let mut out = String::new();
    out.push_str(&text[..range.0]);
    out.push_str(&item.insert_text.replace("$0", ""));
    out.push_str(&text[range.1..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::TextQuery;

    struct NoProject;
    impl ProjectFiles for NoProject {
        fn exists(&self, _path: &str) -> bool {
            false
        }
    }

    struct TestFiles {
        files: Vec<String>,
        search: Option<openidea_plugin::TextSearch>,
    }
    impl ProjectFiles for TestFiles {
        fn exists(&self, _path: &str) -> bool {
            false
        }
        fn find_files(&self, _glob: &str, _limit: u32) -> Vec<String> {
            self.files.clone()
        }
        fn search_text(
            &self,
            _query: &TextQuery,
            _limit: u32,
        ) -> Option<openidea_plugin::TextSearch> {
            self.search.clone()
        }
    }

    fn pos(text: &str, needle: &str, extra: usize) -> Position {
        text::position(text, text.find(needle).unwrap() + extra)
    }

    fn doc_at(
        text: &str,
        needle: &str,
        extra: usize,
        project: &dyn ProjectFiles,
    ) -> Vec<CompletionItem> {
        items_at(
            text,
            "/project/spec/a.xidl",
            text.find(needle).unwrap() + extra,
            project,
        )
    }

    #[test]
    fn empty_path_site_only_when_in_include_string() {
        let text = "include {\n  \"\"\n}\n";
        let items = doc_at(text, "\"\"", 1, &NoProject);
        assert!(items.iter().all(|i| i.kind == Some(CompletionKind::File)));
    }

    #[test]
    fn annotation_items_replace_only_the_prefix() {
        let text = "schema foo {\n  @de\n}\n";
        let items = doc_at(text, "@de", 3, &NoProject);
        let desc = items.iter().find(|i| i.label == "@desc").expect("@desc");
        let out = apply_item(text, text.find("de").unwrap() + 2, desc);
        assert_eq!(out, "schema foo {\n  @desc \"${1:描述}\"\n}\n");
        assert!(!out.contains("@@"));
        let out2 = apply_item(text, text.find("de").unwrap() + 1, desc);
        assert_eq!(out2, "schema foo {\n  @desc \"${1:描述}\"\n}\n");
    }

    #[test]
    fn keyword_items_replace_the_typed_prefix() {
        let text = "version \"2.0\"\nsch\n";
        let items = doc_at(text, "sch", 3, &NoProject);
        assert_eq!(items.len(), 1);
        let out = apply_item(text, text.find("sch").unwrap() + 3, &items[0]);
        assert_eq!(out, "version \"2.0\"\nschema ${1:name} {\n  \n}\n");
        assert_eq!(out.matches("schema").count(), 1);
    }

    #[test]
    fn type_completion_replaces_the_prefix_with_the_builtin() {
        let text = "schema foo {\n  a: int6\n}\n";
        let items = doc_at(text, "int6", 4, &NoProject);
        let names: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(names, vec!["int64"]);
        let out = apply_item(text, text.find("int6").unwrap() + 4, &items[0]);
        assert_eq!(out, "schema foo {\n  a: int64\n}\n");
    }

    #[test]
    fn include_path_items_replace_the_string_content_keeping_quotes() {
        let text = "include {\n  \"shar\"\n}\n";
        let project = TestFiles {
            files: vec![
                "/project/spec/a.xidl".into(),
                "/project/spec/shared/image.xidl".into(),
                "/project/spec/common.xidl".into(),
            ],
            search: None,
        };
        let items = doc_at(text, "shar", 4, &project);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "shared/image.xidl");
        let out = apply_item(text, text.find("shar").unwrap() + 4, &items[0]);
        assert_eq!(out, "include {\n  \"shared/image.xidl\"\n}\n");
    }

    #[test]
    fn middleware_items_replace_the_value_and_keep_the_slot() {
        let text = "@middleware_replace_map {\"auth:adm\"}\nmiddleware admin_auth\n";
        let items = doc_at(text, "adm", 3, &NoProject);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "admin_auth");
        let out = apply_item(text, text.find("adm").unwrap() + 3, &items[0]);
        assert_eq!(
            out,
            "@middleware_replace_map {\"auth:admin_auth\"}\nmiddleware admin_auth\n"
        );

        let text = "@middlewares {\"si\"}\nmiddleware sign\n";
        let items = doc_at(text, "si", 2, &NoProject);
        let out = apply_item(text, text.find("si").unwrap() + 2, &items[0]);
        assert_eq!(out, "@middlewares {\"sign\"}\nmiddleware sign\n");
    }

    #[test]
    fn slot_position_has_no_middleware_items() {
        let text = "@middleware_replace_map {\"au\"}\nmiddleware admin_auth\n";
        let items = doc_at(text, "au", 2, &NoProject);
        assert!(items.is_empty());
    }

    #[test]
    fn comments_and_plain_strings_yield_nothing() {
        for text in [
            "// @de\n",
            "\"@de\"\n",
            "schema foo {\n  x: \"abc\"\n}\n",
            "schema foo {\n  // sch\n}\n",
            "schema foo {\n  a: int64[100]\n}\n",
        ] {
            for offset in 0..=text.len() {
                if text.is_char_boundary(offset) {
                    let _ = items_at(text, "/project/a.xidl", offset, &NoProject);
                }
            }
        }
        assert!(items_at("// @de\n", "/p/a.xidl", 5, &NoProject).is_empty());
        assert!(items_at("\"@de\"\n", "/p/a.xidl", 4, &NoProject).is_empty());
    }

    #[test]
    fn dedup_removes_identical_items() {
        let mut items = vec![
            CompletionItem::new("x", CompletionKind::File),
            CompletionItem::new("x", CompletionKind::File),
            CompletionItem::new("y", CompletionKind::File),
        ];
        dedup(&mut items);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn provider_entry_point_uses_utf16_positions() {
        let text = "schema foo {\n  @中文\n  a: str\n}\n";
        // Position of the `@` annotation: char column 2.
        let at = pos(text, "@中文", 1);
        let doc = ProviderDocument {
            path: "/project/spec/a.xidl".into(),
            language: "xidl".into(),
            version: 1,
            text: text.into(),
        };
        let items = completions(&doc, at, Some("@"), &NoProject);
        assert!(!items.is_empty());
        let str_at = pos(text, "str", 3);
        let items = completions(&doc, str_at, None, &NoProject);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "string");
        // An out-of-range position gives an empty list, never a panic.
        let items = completions(&doc, Position::new(99, 99), None, &NoProject);
        assert!(items.is_empty());
    }

    #[test]
    fn unclosed_inputs_do_not_panic() {
        let project = TestFiles {
            files: vec!["/project/spec/common.xidl".into()],
            search: None,
        };
        for text in [
            "",
            "schema foo {",
            "include { \"shar",
            "@middlewares {\"",
            "@middleware_replace_map {\"auth:",
            "schema foo {\n  a:",
            "get /x\n  200",
        ] {
            for offset in 0..=text.len() {
                if text.is_char_boundary(offset) {
                    let _ = items_at(text, "/project/spec/a.xidl", offset, &project);
                }
            }
        }
    }
}
