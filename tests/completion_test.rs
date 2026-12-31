//! Host-integration tests for completion through the SDK mock host.
//!
//! Pure completion logic is tested in the module's unit tests; here the plugin
//! is driven exactly as the host calls it (`Providers::completion`) with mock
//! project files and text search results.

use openidea_plugin::mock::MockHost;
use openidea_plugin::providers::{CompletionKind, Document as ProviderDocument, Providers};
use openidea_plugin::text;
use openidea_plugin::{Location, Position, Range, TextMatch, TextQuery, TextSearch};
use openidea_plugin_xidl::XidlPlugin;

fn pos_of(haystack: &str, needle: &str, extra: usize) -> Position {
    let offset = haystack
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?}"))
        + extra;
    text::position(haystack, offset)
}

fn doc(host: &MockHost) -> ProviderDocument {
    host.provider_document().expect("an editor must be open")
}

#[test]
fn completion_annotations_after_at() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    let body = "schema foo {\n  @de\n  a: string\n}\n";
    host.open_editor("/project/spec/a.xidl", "xidl", body, &[]);
    let at = pos_of(body, "@de", 3);
    let items = XidlPlugin.completion(&doc(&host), at, Some("@"));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"@desc"));
    assert!(labels.contains(&"@deprecated"));
    let desc = items.iter().find(|i| i.label == "@desc").unwrap();
    assert_eq!(desc.filter_text.as_deref(), Some("desc"));
    assert_eq!(desc.insert_text, "desc \"${1:描述}\"");
    assert!(desc.snippet);
    assert_eq!(desc.kind, Some(CompletionKind::Property));
    let range = desc.replace.expect("replace range");
    assert_eq!((range.start.line, range.start.character), (1, 3));
    assert_eq!((range.end.line, range.end.character), (1, 5));
}

#[test]
fn completion_keyword_and_type_in_context() {
    let host = MockHost::install();
    let body = "version \"2.0\"\nsch\nschema foo {\n  a: str\n}\n";
    host.open_editor("/project/spec/a.xidl", "xidl", body, &[]);
    let at = pos_of(body, "sch", 3);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "schema");
    assert_eq!(items[0].insert_text, "schema ${1:name} {\n  $0\n}");
    assert!(items[0].snippet);
    let type_at = pos_of(body, "str", 3);
    let items = XidlPlugin.completion(&doc(&host), type_at, None);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].label, "string");
    assert_eq!(items[0].kind, Some(CompletionKind::TypeParameter));
}

#[test]
fn completion_include_paths_from_the_project() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    host.add_file("/project/spec/common.xidl", "version \"2.0\"\n");
    host.add_file("/project/spec/shared/image.xidl", "version \"2.0\"\n");
    host.add_file("/project/spec/shared/key_url.xidl", "version \"2.0\"\n");
    host.add_file("/project/spec/db/banner.xidl", "version \"2.0\"\n");
    host.add_file(
        "/project/spec/middleware/middleware.xidl",
        "version \"2.0\"\n",
    );
    host.add_file("/project/spec/admin/cors.xidl", "version \"2.0\"\n");
    host.add_file("/project/root.xidl", "version \"2.0\"\n");
    let body = "version \"2.0\"\ninclude {\n  \"shar\"\n}\n";
    host.open_editor("/project/spec/tcg-server.xidl", "xidl", body, &[]);
    let at = pos_of(body, "shar", 4);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["shared/image.xidl", "shared/key_url.xidl"]);
    assert!(items.iter().all(|i| i.kind == Some(CompletionKind::File)));
    let range = items[0].replace.expect("replace");
    assert_eq!((range.start.line, range.end.line), (2, 2));
    // Apply the edit: the whole string content is replaced and quotes kept.
    let start = text::offset(body, range.start).unwrap();
    let end = text::offset(body, range.end).unwrap();
    let out = format!("{}{}{}", &body[..start], items[0].insert_text, &body[end..]);
    assert_eq!(
        out,
        "version \"2.0\"\ninclude {\n  \"shared/image.xidl\"\n}\n"
    );

    // An empty string between auto-inserted quotes lists every project .xidl but self.
    let body = "version \"2.0\"\ninclude {\n  \"\"\n}\n";
    host.open_editor("/project/spec/tcg-server.xidl", "xidl", body, &[]);
    let at = pos_of(body, "\"\"", 1);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "db/banner.xidl",
            "common.xidl",
            "admin/cors.xidl",
            "shared/image.xidl",
            "shared/key_url.xidl",
            "middleware/middleware.xidl",
            "../root.xidl",
        ]
    );
    assert!(
        items
            .windows(2)
            .all(|pair| pair[0].sort_text < pair[1].sort_text)
    );
    assert!(!labels.contains(&"tcg-server.xidl"));
}

#[test]
fn completion_middleware_names_from_search_and_document() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    host.add_file(
        "/project/spec/middleware/middleware.xidl",
        "version \"2.0\"\n@server \"public\"\nmiddleware admin_auth\nmiddleware app_auth\n",
    );
    host.on_search(|query: &TextQuery, _limit: u32| {
        assert!(query.regex);
        assert_eq!(query.include, vec!["*.xidl".to_string()]);
        let mut matches = Vec::new();
        for (path, line) in [
            (
                "/project/spec/middleware/middleware.xidl",
                "middleware admin_auth",
            ),
            (
                "/project/spec/middleware/middleware.xidl",
                "middleware app_auth",
            ),
            (
                "/project/spec/middleware/middleware.xidl",
                "middleware sign",
            ),
        ] {
            matches.push(TextMatch {
                location: Location {
                    path: path.to_string(),
                    range: Range::new(Position::new(0, 0), Position::new(0, 0)),
                },
                line: line.to_string(),
            });
        }
        Ok(TextSearch {
            matches,
            limit_hit: false,
        })
    });
    let body = "version \"2.0\"\nmiddleware local_middleware\n@middlewares {\"si\"}\n@middleware_replace_map {\"auth:adm\"}\n";
    host.open_editor("/project/spec/act.xidl", "xidl", body, &[]);

    let at = pos_of(body, "\"si\"", 3);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["sign"]);
    assert_eq!(items[0].kind, Some(CompletionKind::Reference));
    assert_eq!(items[0].replace.unwrap().start.character, 15);

    let at = pos_of(body, "auth:adm", 8);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["admin_auth"]);
    let range = items[0].replace.unwrap();
    assert_eq!((range.start.character, range.end.character), (31, 34));
    let start = text::offset(body, range.start).unwrap();
    let end = text::offset(body, range.end).unwrap();
    let out = format!("{}{}{}", &body[..start], items[0].insert_text, &body[end..]);
    assert!(out.ends_with("@middleware_replace_map {\"auth:admin_auth\"}\n"));

    // The current document's own declaration is offered too.
    let at = pos_of(body, "\"si\"", 2);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["sign"]);
    let body2 = "version \"2.0\"\nmiddleware local_middleware\n@middlewares {\"local\"}\n";
    host.open_editor("/project/spec/act.xidl", "xidl", body2, &[]);
    let at = pos_of(body2, "local\"", 5);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["local_middleware"]);
}

#[test]
fn completion_middleware_degrades_when_search_fails() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    host.on_search(|_: &TextQuery, _: u32| {
        Err(openidea_plugin::Error::Denied("project.read".into()))
    });
    let body = "version \"2.0\"\nmiddleware local_only\n@middlewares {\"\"}\n";
    host.open_editor("/project/spec/act.xidl", "xidl", body, &[]);
    let at = pos_of(body, "\"\"", 1);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["local_only"]);
}

#[test]
fn completion_outside_the_project_has_no_paths_or_middleware_search() {
    let host = MockHost::install();
    let body = "include {\n  \"\"\n}\n@middlewares {\"\"}\n";
    host.open_editor("/outside/a.xidl", "xidl", body, &[]);
    let at = pos_of(body, "\"\"", 1);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    assert!(items.is_empty());
    // Annotations still work without a project.
    let body = "schema foo {\n  @de\n}\n";
    host.open_editor("/outside/a.xidl", "xidl", body, &[]);
    let at = pos_of(body, "@de", 3);
    let items = XidlPlugin.completion(&doc(&host), at, None);
    assert!(items.iter().any(|i| i.label == "@desc"));
}

#[test]
fn completion_respects_utf16_columns_for_unicode() {
    let host = MockHost::install();
    let body = "schema foo {\n  // 中文注释\n  @de\n}\n";
    host.open_editor("/project/spec/a.xidl", "xidl", body, &[]);
    let at = pos_of(body, "@de", 3);
    let items = XidlPlugin.completion(&doc(&host), at, Some("@"));
    let desc = items.iter().find(|i| i.label == "@desc").unwrap();
    let range = desc.replace.unwrap();
    assert_eq!(range.start.line, 2);
    assert_eq!(range.start.character, 3);
    assert_eq!(range.end.character, 5);
}
