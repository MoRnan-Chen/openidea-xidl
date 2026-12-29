//! XIDL annotation completion: static catalogue of the annotations seen in
//! real `.xidl` files, with parameter templates (`snippet` placeholders).

use openidea_plugin::Range;
use openidea_plugin::providers::{CompletionItem, CompletionKind};

/// One annotation in the catalogue.
///
/// `insert_text` never starts with `@`: the `@` is already in the document and
/// the replace range only covers the name typed after it.
struct Annotation {
    name: &'static str,
    /// Snippet text with `$1`/`${1:default}` placeholders, or plain insertion.
    insert_text: &'static str,
    snippet: bool,
}

const ANNOTATIONS: &[Annotation] = &[
    Annotation {
        name: "desc",
        insert_text: "desc \"${1:描述}\"",
        snippet: true,
    },
    Annotation {
        name: "summary",
        insert_text: "summary \"${1:摘要}\"",
        snippet: true,
    },
    Annotation {
        name: "name",
        insert_text: "name \"${1:接口名}\"",
        snippet: true,
    },
    Annotation {
        name: "tags",
        insert_text: "tags {\"${1:标签}\"}",
        snippet: true,
    },
    Annotation {
        name: "column",
        insert_text: "column \"${1:列名}\"",
        snippet: true,
    },
    Annotation {
        name: "title",
        insert_text: "title \"${1:标题}\"",
        snippet: true,
    },
    Annotation {
        name: "noescape",
        insert_text: "noescape",
        snippet: false,
    },
    Annotation {
        name: "dir",
        insert_text: "dir \"${1:目录}\"",
        snippet: true,
    },
    Annotation {
        name: "middleware_replace_map",
        insert_text: "middleware_replace_map {\"${1:slot}:${2:middleware}\"}",
        snippet: true,
    },
    Annotation {
        name: "type",
        insert_text: "type \"${1:type}\"",
        snippet: true,
    },
    Annotation {
        name: "server",
        insert_text: "server \"${1:public}\"",
        snippet: true,
    },
    Annotation {
        name: "middlewares",
        insert_text: "middlewares {\"${1:middleware}\"}",
        snippet: true,
    },
    Annotation {
        name: "table",
        insert_text: "table \"${1:表名}\"",
        snippet: true,
    },
    Annotation {
        name: "gotags",
        insert_text: "gotags {\"${1:标签}\"}",
        snippet: true,
    },
    Annotation {
        name: "omitempty",
        insert_text: "omitempty",
        snippet: false,
    },
    Annotation {
        name: "pflagenv",
        insert_text: "pflagenv",
        snippet: false,
    },
    Annotation {
        name: "format",
        insert_text: "format \"${1:format}\"",
        snippet: true,
    },
    Annotation {
        name: "deprecated",
        insert_text: "deprecated",
        snippet: false,
    },
    Annotation {
        name: "escape",
        insert_text: "escape",
        snippet: false,
    },
];

/// Completion items for `@prefix`; `replace` covers the typed prefix (not `@`).
pub(crate) fn items(prefix: &str, replace: Range) -> Vec<CompletionItem> {
    let lowered = prefix.to_ascii_lowercase();
    ANNOTATIONS
        .iter()
        .filter(|a| a.name.starts_with(&lowered))
        .map(|a| {
            let mut item = CompletionItem::new(&format!("@{}", a.name), CompletionKind::Property);
            item.filter_text = Some(a.name.to_string());
            item.insert_text = a.insert_text.to_string();
            item.snippet = a.snippet;
            item.replace = Some(replace);
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{Position, Range};

    fn range() -> Range {
        Range::new(Position::new(0, 0), Position::new(0, 0))
    }

    #[test]
    fn catalogue_has_the_corpus_annotations() {
        let names: Vec<&str> = ANNOTATIONS.iter().map(|a| a.name).collect();
        for expected in [
            "desc",
            "summary",
            "name",
            "tags",
            "column",
            "title",
            "noescape",
            "dir",
            "middleware_replace_map",
            "type",
            "server",
            "middlewares",
            "table",
            "gotags",
            "omitempty",
            "pflagenv",
            "format",
            "deprecated",
            "escape",
        ] {
            assert!(names.contains(&expected), "missing @{expected}");
        }
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "duplicate annotation names");
    }

    #[test]
    fn labels_filter_text_and_insert_text_avoid_double_at() {
        for a in ANNOTATIONS {
            let item = &items(a.name, range())[0];
            assert_eq!(item.label, format!("@{}", a.name));
            assert_eq!(item.filter_text.as_deref(), Some(a.name));
            assert!(
                !item.insert_text.starts_with('@'),
                "@{} would produce @@: {}",
                a.name,
                item.insert_text
            );
            assert!(
                item.insert_text.starts_with(a.name),
                "@{} insert text should start with the name: {}",
                a.name,
                item.insert_text
            );
            assert_eq!(item.snippet, a.snippet);
            assert_eq!(item.snippet, item.insert_text.contains('$'));
            assert_eq!(item.kind, Some(CompletionKind::Property));
            assert_eq!(item.replace, Some(range()));
        }
    }

    #[test]
    fn prefix_filters_names_case_insensitively() {
        let all = items("", range());
        assert_eq!(all.len(), ANNOTATIONS.len());
        let de = items("de", range());
        let labels: Vec<&str> = de.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"@desc"));
        assert!(labels.contains(&"@deprecated"));
        let noe = items("NOE", range());
        assert_eq!(noe.len(), 1);
        assert_eq!(noe[0].label, "@noescape");
        assert_eq!(noe[0].insert_text, "noescape");
        assert!(!noe[0].snippet);
        let map = items("middleware_replace", range());
        assert_eq!(map.len(), 1);
        assert_eq!(map[0].label, "@middleware_replace_map");
        assert!(map[0].insert_text.contains("${1:slot}:${2:middleware}"));
    }
}
