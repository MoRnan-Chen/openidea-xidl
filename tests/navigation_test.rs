//! Host-integration tests for navigation (definition) and document links,
//! driven through the SDK's mock host. Host-free unit tests live in the modules.

// Only the library's public API is exercised here: `XidlPlugin` implements the
// OpenIDEA extension traits, which is exactly what the host calls.

use openidea_plugin::Position;
use openidea_plugin::indexing::{Document as IndexDocument, DocumentIndexer};
use openidea_plugin::language_features::LanguageFeatures;
use openidea_plugin::mock::MockHost;
use openidea_plugin::providers::{Document as ProviderDocument, Providers};
use openidea_plugin::syntax::{Highlight, SyntaxProvider};
use openidea_plugin::text;
use openidea_plugin_xidl::XidlPlugin;

fn plugin() -> XidlPlugin {
    XidlPlugin
}

/// Positions of a word inside `text` as a `Position` (first occurrence).
fn pos_of(haystack: &str, needle: &str, extra: usize) -> Position {
    let offset = haystack
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle:?}"))
        + extra;
    text::position(haystack, offset)
}

fn provider_doc(host: &MockHost) -> ProviderDocument {
    host.provider_document().expect("an editor must be open")
}

#[test]
fn definition_jumps_to_included_file() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    host.add_file("/project/act/spec/common.xidl", "version \"2.0\"\n");
    let body = "include {\n  \"common.xidl\"\n}\n";
    host.open_editor("/project/act/spec/act.xidl", "xidl", body, &[]);
    let doc = provider_doc(&host);
    let at = pos_of(body, "common.xidl", 3);
    let locs = plugin().definition(&doc, at);
    assert_eq!(locs.len(), 1);
    assert_eq!(locs[0].path, "/project/act/spec/common.xidl");
    assert_eq!(
        (locs[0].range.start.line, locs[0].range.start.character),
        (0, 0)
    );
}

#[test]
fn definition_on_schema_declaration_name_returns_itself_for_usages() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    let body = "schema foo {\n    a: string\n}\nendpoints {\n    post /x\n    . foo\n    204;\n}\n";
    host.open_editor("/project/x.xidl", "xidl", body, &[]);
    let doc = provider_doc(&host);
    // Click on the declaration name in `schema foo {`.
    let at = pos_of(body, "schema ", "schema ".len());
    let locs = plugin().definition(&doc, at);
    assert_eq!(
        locs.len(),
        1,
        "declaration name must resolve to itself so the editor offers Find Usages"
    );
    assert_eq!(locs[0].path, "/project/x.xidl");
    assert_eq!(
        (locs[0].range.start.line, locs[0].range.start.character),
        (0, 7)
    );
    assert_eq!(
        (locs[0].range.end.line, locs[0].range.end.character),
        (0, 10)
    );
    // Click on the reference `. foo` resolves to the same-file declaration.
    let ref_at = pos_of(body, ". foo", 3);
    let ref_locs = plugin().definition(&doc, ref_at);
    assert_eq!(ref_locs.len(), 1);
    assert_eq!(ref_locs[0].path, "/project/x.xidl");
    assert_eq!(
        (
            ref_locs[0].range.start.line,
            ref_locs[0].range.start.character
        ),
        (0, 7)
    );
}

#[test]
fn definition_on_realistic_activity_spec_definition_and_reference() {
    // Faithful (shortened) reproduction of a real spec: the schema is declared
    // *after* the endpoint that references it, exactly like activity.xidl.
    let body = include_str!("fixtures/activity_cancel.xidl");
    let host = MockHost::install();
    host.set_project_root(Some("/project/tcg-server"));
    host.open_editor(
        "/project/tcg-server/spec/admin/activity.xidl",
        "xidl",
        body,
        &[],
    );
    let doc = provider_doc(&host);
    // Find the declaration line (`schema admin_activity_cancel_req`) dynamically.
    let def_line = body
        .lines()
        .position(|l| {
            l.trim_start()
                .starts_with("schema admin_activity_cancel_req")
        })
        .unwrap();
    let def_name_off = body.find("schema admin_activity_cancel_req").unwrap() + "schema ".len();
    let locs = plugin().definition(&doc, text::position(body, def_name_off));
    assert_eq!(
        locs.len(),
        1,
        "schema declaration name should point at itself"
    );
    assert_eq!(locs[0].range.start.line, def_line as u32);
    // The reference `. admin_activity_cancel_req` resolves to the declaration line.
    let ref_off = body.find(". admin_activity_cancel_req").unwrap() + 2;
    let ref_locs = plugin().definition(&doc, text::position(body, ref_off));
    assert_eq!(ref_locs.len(), 1);
    assert_eq!(ref_locs[0].range.start.line, def_line as u32);
    // A word unrelated to any schema must not resolve.
    let other_at = pos_of(body, "version", 2);
    assert!(plugin().definition(&doc, other_at).is_empty());
}

#[test]
fn definition_returns_nothing_without_any_project_target() {
    let host = MockHost::install();
    host.set_project_root(Some("/project"));
    let body = "version \"2.0\"\n\nschema item {\n  id: int64\n}\n";
    host.open_editor("/project/x.xidl", "xidl", body, &[]);
    let doc = provider_doc(&host);
    // Built-in type `int64` and plain keyword `version` have no definition.
    assert!(
        plugin()
            .definition(&doc, pos_of(body, "int64", 1))
            .is_empty()
    );
    assert!(
        plugin()
            .definition(&doc, pos_of(body, "version", 1))
            .is_empty()
    );
}

#[test]
fn document_links_and_includes_on_realistic_spec() {
    // A realistic include list through the mock host: every include is a link,
    // an include to a missing target is skipped.
    let body = include_str!("fixtures/include/act.xidl");
    let host = MockHost::install();
    host.set_project_root(Some("/project/act/spec"));
    host.add_file("/project/act/spec/common.xidl", "version \"2.0\"\n");
    host.add_file("/project/act/spec/db/op.xidl", "version \"2.0\"\n");
    host.open_editor("/project/act/spec/act.xidl", "xidl", body, &[]);
    let doc = provider_doc(&host);
    let links = plugin().document_links(&doc);
    assert_eq!(links.len(), 2);
    assert!(
        links[0].target.ends_with("common.xidl"),
        "{}",
        links[0].target
    );
    assert!(
        links[1].target.ends_with("db/op.xidl"),
        "{}",
        links[1].target
    );
    // Clicking the `db/op.xidl` include jumps to the included file through the SDK definition port.
    let at = pos_of(body, "db/op.xidl", 2);
    let locs = plugin().definition(&doc, at);
    assert_eq!(locs.len(), 1);
    assert!(locs[0].path.ends_with("db/op.xidl"), "{}", locs[0].path);
}

#[test]
fn syntax_round_trip_through_the_plugin_trait_keeps_the_document_contract() {
    // The host calls `XidlPlugin` as a SyntaxProvider; verify the whole text works there too.
    let body = include_str!("fixtures/highlight_sample.xidl");
    let tokens = plugin().highlights("xidl", body);
    assert!(!tokens.is_empty());
    let mut last = 0usize;
    for t in &tokens {
        assert!(t.range.start >= last);
        assert!(t.range.start < t.range.end && t.range.end <= body.len());
        last = t.range.end;
    }
    assert!(tokens.iter().any(|t| t.kind == Highlight::Keyword));
}

#[test]
fn index_round_trip_through_the_plugin_trait_publishes_expected_keys() {
    // Through the DocumentIndexer trait the plugin publishes definitions/references.
    let body = include_str!("fixtures/schema_graph.xidl");
    let doc = IndexDocument {
        path: "/project/x.xidl".into(),
        text: body.into(),
        symbols: vec![],
    };
    let edges = plugin().index(&doc);
    let defs: Vec<&str> = edges.definitions.iter().map(|a| a.key.as_str()).collect();
    assert!(defs.contains(&"xidl#schema#foo"));
    assert!(defs.contains(&"xidl#schema#bar"));
    let refs: Vec<&str> = edges.references.iter().map(|a| a.key.as_str()).collect();
    assert!(refs.contains(&"xidl#schema#foo"));
    assert!(refs.contains(&"xidl#schema#bar"));
    assert!(!refs.contains(&"xidl#schema#string"));
}
