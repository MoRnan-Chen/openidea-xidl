//! Navigation decisions for `definition` requests: include paths, schema
//! declaration names (returned as themselves so the editor offers Find Usages),
//! and a same-file fallback resolving type references to schema declarations.
//!
//! Pure byte-offset decisions live here; the only host interaction is the
//! [`ProjectFiles`] port for include targets.

use std::ops::Range as ByteRange;

use openidea_plugin::providers::Document as ProviderDocument;
use openidea_plugin::syntax::Highlight;
use openidea_plugin::{Location, Position, Range, text};

use crate::highlight::classify;
use crate::include::{include_strings, resolve_include};
use crate::lexer::{TokKind, lex};
use crate::project_files::{HostProjectFiles, ProjectFiles};
use crate::text::{content_range, next_code, text_of, unquote};

/// Resolve the definition target at `at` inside `doc`.
///
/// Order:
/// 1. a string literal inside an `include { ... }` block → the included file
///    (only when it exists in the project, checked through `files`);
/// 2. a `schema <name>` declaration name → the declaration name itself; the
///    editor treats a self-covering target as "this is the declaration" and
///    shows its usages;
/// 3. a same-file user type reference → its matching same-file `schema`
///    declaration (fallback while the project index is not ready).
pub(crate) fn definition_locations_with(
    doc: &ProviderDocument,
    at: Position,
    files: &dyn ProjectFiles,
) -> Vec<Location> {
    let Some(offset) = text::offset(&doc.text, at) else {
        return Vec::new();
    };
    for (inc, range) in include_strings(&doc.text) {
        if offset >= range.start && offset <= range.end {
            let target = resolve_include(&doc.path, &inc);
            if files.exists(&target) {
                return vec![Location {
                    path: target,
                    range: Range::new(Position::new(0, 0), Position::new(0, 0)),
                }];
            }
        }
    }
    // Ctrl+click on a schema declaration name: return the declaration itself.
    // The editor treats a target that covers the caret as "this is the declaration"
    // and runs Find Usages, which lists every indexed reference (the document
    // indexer contributes references for the key `xidl#schema#<name>`).
    if let Some(range) = schema_definition_name_at(&doc.text, offset) {
        return vec![Location {
            path: doc.path.clone(),
            range: Range::new(
                text::position(&doc.text, range.start),
                text::position(&doc.text, range.end),
            ),
        }];
    }
    // Fallback for a reference the project index has not picked up yet: resolve a
    // user type name against a schema declaration in the same file.
    if let Some(range) = same_file_schema_reference_at(&doc.text, offset) {
        return vec![Location {
            path: doc.path.clone(),
            range: Range::new(
                text::position(&doc.text, range.start),
                text::position(&doc.text, range.end),
            ),
        }];
    }
    Vec::new()
}

/// Convenience entry point: uses the real host port bound to the document.
pub(crate) fn definition_locations(doc: &ProviderDocument, at: Position) -> Vec<Location> {
    definition_locations_with(doc, at, &HostProjectFiles::for_document(&doc.path))
}

/// Byte range of the name in `schema <name>` declarations when `offset` lies
/// inside it (quotes excluded for quoted names).
pub(crate) fn schema_definition_name_at(text: &str, offset: usize) -> Option<ByteRange<usize>> {
    let toks = lex(text);
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident
            && text_of(text, &toks[i]) == "schema"
            && let Some(j) = next_code(&toks, i)
        {
            let nt = &toks[j];
            if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                let r = content_range(nt);
                if offset >= r.start && offset <= r.end {
                    return Some(r);
                }
            }
        }
    }
    None
}

/// For a user type reference in a field/parameter (classified as `Type` by the
/// lexer and name-matched to a `schema` declaration in the same file), the byte
/// range of that declaration's name.
pub(crate) fn same_file_schema_reference_at(text: &str, offset: usize) -> Option<ByteRange<usize>> {
    let toks = lex(text);
    let classified = classify(text);
    let mut at = None;
    for c in &classified {
        if offset >= c.tok.start && offset <= c.tok.end {
            at = Some(c);
            break;
        }
    }
    let c = at?;
    if c.kind != Highlight::Type
        || c.tok.kind != TokKind::Ident
        || schema_definition_name_at(text, offset).is_some()
    {
        return None;
    }
    let word = text_of(text, &c.tok);
    let mut def = None;
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident
            && text_of(text, &toks[i]) == "schema"
            && let Some(j) = next_code(&toks, i)
        {
            let nt = &toks[j];
            let same = match nt.kind {
                TokKind::Ident => text_of(text, nt) == word,
                TokKind::Str => unquote(text_of(text, nt)) == word,
                _ => false,
            };
            if same && nt.start != c.tok.start {
                def = Some(content_range(nt));
                break;
            }
        }
    }
    def
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFiles;
    impl ProjectFiles for NoFiles {
        fn exists(&self, _path: &str) -> bool {
            false
        }
    }

    struct FixedFiles(&'static [&'static str]);
    impl ProjectFiles for FixedFiles {
        fn exists(&self, path: &str) -> bool {
            self.0.contains(&path)
        }
    }

    fn doc(path: &str, text: &str) -> ProviderDocument {
        ProviderDocument {
            path: path.into(),
            language: "xidl".into(),
            version: 1,
            text: text.into(),
        }
    }

    #[test]
    fn definition_on_schema_name_returns_itself() {
        let text =
            "schema foo {\n    a: string\n}\nendpoints {\n    post /x\n    . foo\n    204;\n}\n";
        let d = doc("/project/x.xidl", text);
        let at = text::position(text, text.find("schema foo").unwrap() + "schema ".len());
        let locs = definition_locations_with(&d, at, &NoFiles);
        assert_eq!(
            locs.len(),
            1,
            "declaration name must resolve to itself so the editor shows usages"
        );
        assert_eq!(locs[0].path, "/project/x.xidl");
        assert_eq!(locs[0].range.start.line, 0);
        assert_eq!(locs[0].range.start.character, 7);
        assert_eq!(locs[0].range.end.character, 10);
        let ref_at = text::position(text, text.rfind(". foo").unwrap() + 3);
        let ref_locs = definition_locations_with(&d, ref_at, &NoFiles);
        assert_eq!(ref_locs.len(), 1);
        assert_eq!(ref_locs[0].range.start.line, 0);
        assert_eq!(ref_locs[0].range.start.character, 7);
    }

    #[test]
    fn definition_include_target_requires_project_existence() {
        let text = include_str!("../tests/fixtures/include/act.xidl");
        let d = doc("/project/act/spec/act.xidl", text);
        let offset = text.find("common.xidl").unwrap();
        let at = text::position(text, offset);
        // Target exists: jumps to the included document at (0,0).
        let files = FixedFiles(&["/project/act/spec/common.xidl"]);
        let locs = definition_locations_with(&d, at, &files);
        assert_eq!(locs.len(), 1);
        assert_eq!(locs[0].path, "/project/act/spec/common.xidl");
        assert_eq!(locs[0].range.start.line, 0);
        // Target missing: no include jump; `common.xidl` is not a schema word.
        assert!(definition_locations_with(&d, at, &NoFiles).is_empty());
    }

    #[test]
    fn definition_on_quoted_include_and_boundary() {
        let text = "include {\n  \"common.xidl\"\n}\n";
        let d = doc("/project/x.xidl", text);
        let start = text.find("common.xidl").unwrap();
        let files = FixedFiles(&["/project/common.xidl"]);
        // Inside the name: jumps.
        let at = text::position(text, start + 3);
        assert_eq!(definition_locations_with(&d, at, &files).len(), 1);
        // Opening quote: outside the content range -> no jump.
        let at_quote = text::position(text, start - 1);
        assert!(definition_locations_with(&d, at_quote, &files).is_empty());
    }

    #[test]
    fn definition_ignores_unrelated_word_and_builtin_type() {
        let text = include_str!("../tests/fixtures/schema_graph.xidl");
        let d = doc("/project/x.xidl", text);
        let builtin_at = text::position(text, text.find("string").unwrap() + 2);
        assert!(definition_locations_with(&d, builtin_at, &NoFiles).is_empty());
        let keyword_at = text::position(text, 3); // inside `schema`
        assert!(definition_locations_with(&d, keyword_at, &NoFiles).is_empty());
    }

    #[test]
    fn same_file_reference_ignores_quoted_declaration_itself() {
        let text = include_str!("../tests/fixtures/quoted_schema.xidl");
        let d = doc("/project/x.xidl", text);
        let name_off = text.find("test_push_order_resp").unwrap() + 4;
        // On the declaration's quoted name: returns itself, not a separate fallback.
        let at = text::position(text, name_off);
        let locs = definition_locations_with(&d, at, &NoFiles);
        assert_eq!(locs.len(), 1);
        assert_eq!(locs[0].range.start.line, 2);
        assert_eq!(locs[0].range.start.character, 8);
    }

    #[test]
    fn schema_definition_name_at_quoted_and_identifier() {
        let text = include_str!("../tests/fixtures/quoted_schema.xidl");
        let off = text.find("test_push_order_resp").unwrap();
        let r = schema_definition_name_at(text, off).unwrap();
        assert_eq!(&text[r.clone()], "test_push_order_resp");
        let text2 = "schema foo {}\n";
        let r2 = schema_definition_name_at(text2, 8).unwrap();
        assert_eq!(&text2[r2], "foo");
        assert!(schema_definition_name_at(text2, 0).is_none());
    }

    #[test]
    fn schema_reference_fallback_finds_same_file_declaration() {
        // The schema is declared after the reference (as in real specs).
        let text = "version \"2.0\"\nschema req_holder {\n  x: my_type\n}\nschema my_type {\n  id: int64\n}\n";
        let off = text.find(": my_type").unwrap() + 2;
        let r = same_file_schema_reference_at(text, off).unwrap();
        assert_eq!(&text[r.clone()], "my_type");
        // The byte range points at the declaration `schema my_type`, not at the reference.
        assert!(
            r.start > off,
            "declaration range must come after the reference site"
        );
        assert!(text[r.start.saturating_sub(14)..r.start].contains("schema "));
        // Quoted schema declaration as fallback target.
        let quoted =
            "version \"2.0\"\nschema holder {\n  x: req\n}\nschema \"req\" {\n  id: int64\n}\n";
        let qoff = quoted.find(": req").unwrap() + 2;
        let qr = same_file_schema_reference_at(quoted, qoff).unwrap();
        assert_eq!(&quoted[qr.clone()], "req");
        assert!(quoted[..qr.start].contains("schema \""));
    }
}
