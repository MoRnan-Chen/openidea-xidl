//! XIDL keyword, HTTP verb and built-in type completion.
//!
//! Keywords and verbs insert a code skeleton with snippet placeholders; types
//! insert the type name. Keyword/verb/type tables come from the same lexer
//! tables used for highlighting so the two cannot drift apart.

use openidea_plugin::Range;
use openidea_plugin::providers::{CompletionItem, CompletionKind};

use super::context::KeywordScope;
use crate::lexer::{BUILTINS, HTTP_VERBS};

struct KeywordSnippet {
    keyword: &'static str,
    insert_text: &'static str,
}

/// Declaration keywords offered at the top level.
const TOP_KEYWORDS: &[KeywordSnippet] = &[
    KeywordSnippet {
        keyword: "version",
        insert_text: "version \"${1:2.0}\"",
    },
    KeywordSnippet {
        keyword: "include",
        insert_text: "include {\n  \"$0\"\n}",
    },
    KeywordSnippet {
        keyword: "schema",
        insert_text: "schema ${1:name} {\n  $0\n}",
    },
    KeywordSnippet {
        keyword: "endpoints",
        insert_text: "endpoints {\n  $0\n}",
    },
    KeywordSnippet {
        keyword: "cmd",
        insert_text: "cmd ${1:root} {\n  $0\n}",
    },
    KeywordSnippet {
        keyword: "def",
        insert_text: "def {\n  $0\n}",
    },
    KeywordSnippet {
        keyword: "middleware",
        insert_text: "middleware ${1:name}",
    },
];

/// The verb skeleton, e.g. `post /${1:path}\n  200 $0\n;`.
fn verb_insert_text(verb: &'static str) -> String {
    format!("{verb} /${{1:path}}\n  200 $0\n;")
}

/// Keyword/verb completion items for a statement-boundary prefix.
pub(crate) fn keyword_items(
    prefix: &str,
    replace: Range,
    scope: KeywordScope,
) -> Vec<CompletionItem> {
    let mut out = Vec::new();
    if scope == KeywordScope::Top {
        for k in TOP_KEYWORDS {
            if !k.keyword.starts_with(prefix) {
                continue;
            }
            let mut item = CompletionItem::new(k.keyword, CompletionKind::Keyword);
            item.insert_text = k.insert_text.to_string();
            item.snippet = true;
            item.replace = Some(replace);
            out.push(item);
        }
    }
    for verb in HTTP_VERBS {
        if !verb.starts_with(prefix) {
            continue;
        }
        let mut item = CompletionItem::new(verb, CompletionKind::Keyword);
        item.insert_text = verb_insert_text(verb);
        item.snippet = true;
        item.replace = Some(replace);
        out.push(item);
    }
    out
}

/// Built-in type completion items for a type-position prefix.
pub(crate) fn type_items(prefix: &str, replace: Range) -> Vec<CompletionItem> {
    BUILTINS
        .iter()
        .filter(|t| t.starts_with(prefix))
        .map(|t| {
            let mut item = CompletionItem::new(t, CompletionKind::TypeParameter);
            item.insert_text = (*t).to_string();
            item.snippet = false;
            item.replace = Some(replace);
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::KEYWORDS;
    use openidea_plugin::{Position, Range};

    fn range() -> Range {
        Range::new(Position::new(0, 0), Position::new(0, 0))
    }

    #[test]
    fn top_level_offers_every_keyword_and_every_verb() {
        let items = keyword_items("", range(), KeywordScope::Top);
        for k in KEYWORDS {
            assert!(items.iter().any(|i| i.label == *k), "missing keyword {k}");
        }
        for v in HTTP_VERBS {
            assert!(items.iter().any(|i| i.label == *v), "missing verb {v}");
        }
    }

    #[test]
    fn endpoints_scope_offers_only_http_verbs() {
        let items = keyword_items("", range(), KeywordScope::Endpoints);
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        for v in HTTP_VERBS {
            assert!(labels.contains(v));
        }
        for k in TOP_KEYWORDS {
            assert!(!labels.contains(&k.keyword), "{} in endpoints", k.keyword);
        }
        assert_eq!(items.len(), HTTP_VERBS.len());
    }

    #[test]
    fn prefixes_filter_keywords_and_verbs() {
        let sch = keyword_items("sch", range(), KeywordScope::Top);
        assert_eq!(sch.len(), 1);
        assert_eq!(sch[0].label, "schema");
        assert!(sch[0].insert_text.starts_with("schema ${1:name} {"));
        assert!(sch[0].snippet);
        assert_eq!(sch[0].replace, Some(range()));
        assert_eq!(sch[0].kind, Some(CompletionKind::Keyword));

        let po = keyword_items("po", range(), KeywordScope::Endpoints);
        let labels: Vec<&str> = po.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["post"]);
        assert!(
            po[0]
                .insert_text
                .starts_with("post /${1:path}\n  200 $0\n;")
        );

        let inc = keyword_items("inc", range(), KeywordScope::Top);
        assert_eq!(inc.len(), 1);
        assert_eq!(inc[0].insert_text, "include {\n  \"$0\"\n}");

        let none = keyword_items("zzz", range(), KeywordScope::Top);
        assert!(none.is_empty());
    }

    #[test]
    fn every_snippet_is_snippet_true_and_starts_with_its_label() {
        for scope in [KeywordScope::Top, KeywordScope::Endpoints] {
            for item in keyword_items("", range(), scope) {
                assert!(item.snippet, "{} must be a snippet", item.label);
                assert!(item.insert_text.contains('$'));
                assert!(item.insert_text.starts_with(&item.label));
            }
        }
    }

    #[test]
    fn types_cover_all_builtins_and_are_plain_text() {
        let items = type_items("", range());
        assert_eq!(items.len(), BUILTINS.len());
        for t in BUILTINS {
            let item = items.iter().find(|i| i.label == *t).expect("builtin");
            assert_eq!(item.insert_text, *t);
            assert!(!item.snippet);
            assert_eq!(item.kind, Some(CompletionKind::TypeParameter));
            assert_eq!(item.replace, Some(range()));
        }
        let ints_items = type_items("int", range());
        let ints: Vec<&str> = ints_items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            ints,
            vec!["int", "int8", "int16", "int32", "int64", "interface"]
        );
        let none = type_items("notatype", range());
        assert!(none.is_empty());
    }
}
