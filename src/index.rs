//! Document indexing: publish schema definitions and type references as
//! project-level navigation edges under [`crate::schema::schema_key`].

use std::collections::HashSet;

use openidea_plugin::indexing::{Anchor, Document as IndexDocument, Edges};
use openidea_plugin::syntax::Highlight;
use openidea_plugin::{Range, text};

use crate::highlight::classify;
use crate::lexer::{TokKind, is_builtin, lex};
use crate::schema::schema_key;
use crate::text::{content_range, next_code, text_of, unquote};

/// Build the navigation `Edges` for one `.xidl` document.
///
/// An `Anchor` covers the schema name itself with UTF-16 line/column positions
/// (as the host expects for navigation anchors).
pub(crate) fn index_document(doc: &IndexDocument) -> Edges {
    let text = &doc.text;
    let toks = lex(text);
    let mut edges = Edges::default();
    let mut def_indices: HashSet<usize> = HashSet::new();
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident
            && text_of(text, &toks[i]) == "schema"
            && let Some(j) = next_code(&toks, i)
        {
            let nt = &toks[j];
            if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                let name = if nt.kind == TokKind::Str {
                    unquote(text_of(text, nt)).to_string()
                } else {
                    text_of(text, nt).to_string()
                };
                let r = content_range(nt);
                let range = Range::new(text::position(text, r.start), text::position(text, r.end));
                edges.definitions.push(Anchor {
                    key: schema_key(&name),
                    range,
                });
                def_indices.insert(j);
            }
        }
    }
    let classified = classify(text);
    for (i, c) in classified.iter().enumerate() {
        if c.kind == Highlight::Type && !def_indices.contains(&i) {
            let word = text_of(text, &c.tok);
            if is_builtin(word) {
                continue;
            }
            let range = Range::new(
                text::position(text, c.tok.start),
                text::position(text, c.tok.end),
            );
            edges.references.push(Anchor {
                key: schema_key(word),
                range,
            });
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::SCHEMA_KEY_PREFIX;

    fn doc_of(text: &str) -> IndexDocument {
        IndexDocument {
            path: "/project/x.xidl".into(),
            text: text.into(),
            symbols: vec![],
        }
    }

    #[test]
    fn indexes_schema_definitions_and_references() {
        let text = include_str!("../tests/fixtures/schema_graph.xidl");
        let edges = index_document(&doc_of(text));
        let defs: Vec<_> = edges.definitions.iter().map(|a| a.key.clone()).collect();
        assert!(defs.contains(&"xidl#schema#foo".to_string()));
        assert!(defs.contains(&"xidl#schema#bar".to_string()));
        let refs: Vec<_> = edges.references.iter().map(|a| a.key.clone()).collect();
        assert!(refs.contains(&"xidl#schema#bar".to_string()));
        assert!(refs.contains(&"xidl#schema#foo".to_string()));
        assert!(!refs.iter().any(|k| k == "xidl#schema#string"));
    }

    #[test]
    fn indexed_anchor_ranges_cover_the_schema_name() {
        let text = include_str!("../tests/fixtures/schema_graph.xidl");
        let edges = index_document(&doc_of(text));
        // definition `foo` is at line 0, col 7..10; reference `bar` on line 1 col 7..10.
        let foo_def = edges
            .definitions
            .iter()
            .find(|a| a.key == format!("{SCHEMA_KEY_PREFIX}foo"))
            .unwrap();
        assert_eq!(
            (foo_def.range.start.line, foo_def.range.start.character),
            (0, 7)
        );
        assert_eq!(
            (foo_def.range.end.line, foo_def.range.end.character),
            (0, 10)
        );
        let bar_ref = edges
            .references
            .iter()
            .find(|a| a.key == format!("{SCHEMA_KEY_PREFIX}bar"))
            .unwrap();
        assert_eq!(
            (bar_ref.range.start.line, bar_ref.range.start.character),
            (1, 7)
        );
        assert_eq!(
            (bar_ref.range.end.line, bar_ref.range.end.character),
            (1, 10)
        );
    }

    #[test]
    fn indexes_quoted_schema_declaration_by_unquoted_name() {
        let text = include_str!("../tests/fixtures/quoted_schema.xidl");
        let edges = index_document(&doc_of(text));
        let defs: Vec<_> = edges.definitions.iter().map(|a| a.key.clone()).collect();
        assert!(
            defs.contains(&"xidl#schema#test_push_order_resp".to_string()),
            "{defs:?}"
        );
        // the anchor covers only the name inside the quotes (line 2, col 8..29)
        let def = edges
            .definitions
            .iter()
            .find(|a| a.key.ends_with("test_push_order_resp"))
            .unwrap();
        assert_eq!(def.range.start.line, 2);
        assert_eq!(def.range.start.character, 8);
    }

    #[test]
    fn indexing_comment_only_text_yields_no_edges() {
        let edges = index_document(&doc_of(include_str!(
            "../tests/fixtures/edge_comments_only.xidl"
        )));
        assert!(edges.definitions.is_empty());
        assert!(edges.references.is_empty());
        let empty = index_document(&doc_of(""));
        assert!(empty.definitions.is_empty());
        assert!(empty.references.is_empty());
    }

    #[test]
    fn unicode_identifier_positions_are_utf16_columns() {
        // The lexer only produces identifiers from ASCII letters/digits/_; a
        // non-ASCII character inside a word is not part of the token. Verify the
        // UTF-16 column math around a multi-byte string and a reference.
        let text = "schema a {\n  s: string\n}\nschema other {\n  x: a\n}\n";
        let edges = index_document(&doc_of(text));
        let refs: Vec<_> = edges
            .references
            .iter()
            .filter(|r| r.key == format!("{SCHEMA_KEY_PREFIX}a"))
            .collect();
        assert_eq!(refs.len(), 1, "expected one reference to a");
        assert_eq!(refs[0].range.start.line, 4);
        assert_eq!(refs[0].range.start.character, 5);
        // A multi-byte annotation string on an earlier line shifts byte offsets but
        // not the line/column of the reference.
        let text2 = "schema a {\n  s: string\n}\n@desc \"中文\" schema other {\n  x: a\n}\n";
        let edges2 = index_document(&doc_of(text2));
        let refs2: Vec<_> = edges2
            .references
            .iter()
            .filter(|r| r.key == format!("{SCHEMA_KEY_PREFIX}a"))
            .collect();
        assert_eq!(refs2.len(), 1);
        assert_eq!(refs2[0].range.start.line, 4);
        assert_eq!(refs2[0].range.start.character, 5);
    }
}
