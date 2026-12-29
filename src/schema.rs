//! Schema-name collection and the shared index key format.
//!
//! The document indexer publishes schema definitions and references under
//! [`SCHEMA_KEY_PREFIX`] + name. Navigation (declaration self-target) and tests
//! rely on that same key format.

use std::collections::HashSet;

use crate::lexer::{RawTok, TokKind};
use crate::text::{next_code, text_of, unquote};

/// Prefix of every schema navigation key: `xidl#schema#<name>`.
pub(crate) const SCHEMA_KEY_PREFIX: &str = "xidl#schema#";

/// Build the navigation key for a schema name.
pub(crate) fn schema_key(name: &str) -> String {
    format!("{SCHEMA_KEY_PREFIX}{name}")
}

/// Collect every `schema <name>` / `schema "<name>"` declaration name in the document.
pub(crate) fn collect_schema_names(text: &str, toks: &[RawTok]) -> HashSet<String> {
    let mut names = HashSet::new();
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident
            && text_of(text, &toks[i]) == "schema"
            && let Some(j) = next_code(toks, i)
        {
            let nt = &toks[j];
            match nt.kind {
                TokKind::Ident => {
                    names.insert(text_of(text, nt).to_string());
                }
                TokKind::Str => {
                    names.insert(unquote(text_of(text, nt)).to_string());
                }
                _ => {}
            }
        }
    }
    names
}

/// Whether `text` declares `schema <name>` (identifier or quoted form).
#[cfg(test)]
pub(crate) fn declares_schema(text: &str, toks: &[RawTok], name: &str) -> bool {
    collect_schema_names(text, toks).contains(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn collects_identifier_and_quoted_schema_names() {
        let text = include_str!("../tests/fixtures/quoted_schema.xidl");
        let toks = lex(text);
        let names = collect_schema_names(text, &toks);
        assert!(names.contains("test_push_order_resp"));
        assert!(declares_schema(text, &toks, "test_push_order_resp"));
        assert!(!declares_schema(text, &toks, "missing"));
        assert_eq!(schema_key("foo"), "xidl#schema#foo");
        assert_eq!(SCHEMA_KEY_PREFIX, "xidl#schema#");
    }
}
