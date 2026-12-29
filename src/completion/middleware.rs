//! Middleware-name completion.
//!
//! Names are declared in XIDL as `middleware <name>` lines. Completion looks at
//! declarations in the current document and in the open project (via the
//! [`ProjectFiles`] text search) and offers them inside the string values of
//! `@middlewares { "…" }` and `@middleware_replace_map { "slot:name" }`.

use openidea_plugin::providers::{CompletionItem, CompletionKind};
use openidea_plugin::{Range, TextQuery, TextSearch};

use crate::lexer::{TokKind, lex};
use crate::project_files::ProjectFiles;
use crate::text::{next_code, text_of, unquote};

/// How many search matches to ask the host for.
const SEARCH_LIMIT: u32 = 500;

/// Names declared as `middleware <name>` at the start of a line in `text`.
pub(crate) fn declared_names(text: &str) -> Vec<String> {
    let toks = lex(text);
    let mut out: Vec<String> = Vec::new();
    let mut leading_line: Option<u32> = None;
    for i in 0..toks.len() {
        let tok = &toks[i];
        if tok.kind == TokKind::Comment {
            continue;
        }
        let first_on_line = leading_line != Some(tok.line);
        if first_on_line {
            leading_line = Some(tok.line);
        }
        if !first_on_line || tok.kind != TokKind::Ident || text_of(text, tok) != "middleware" {
            continue;
        }
        let Some(name_tok) = next_code(&toks, i).map(|j| &toks[j]) else {
            continue;
        };
        let name = match name_tok.kind {
            TokKind::Ident => text_of(text, name_tok).to_string(),
            TokKind::Str => unquote(text_of(text, name_tok)).to_string(),
            _ => continue,
        };
        if is_middleware_name(&name) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn is_middleware_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// One middleware declaration with the file it was found in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Declared {
    pub name: String,
    pub path: String,
}

/// Middleware declarations in the document and (when available) the project.
/// Current-document declarations come first, then the rest sorted by path.
pub(crate) fn declarations(
    text: &str,
    doc_path: &str,
    project: &dyn ProjectFiles,
) -> Vec<Declared> {
    let mut out: Vec<Declared> = declared_names(text)
        .into_iter()
        .map(|name| Declared {
            name,
            path: doc_path.to_string(),
        })
        .collect();
    let query = TextQuery {
        pattern: r"^\s*middleware\s+\S".to_string(),
        regex: true,
        case_sensitive: true,
        whole_word: false,
        include: vec!["*.xidl".to_string()],
        exclude: Vec::new(),
    };
    if let Some(search) = project.search_text(&query, SEARCH_LIMIT) {
        let mut found: Vec<(String, String)> = declared_from_search(&search, doc_path);
        found.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        for (name, path) in found {
            if !out.iter().any(|d| d.name == name) {
                out.push(Declared { name, path });
            }
        }
    }
    out
}

/// Extract declarations from host search matches (pure for tests).
pub(crate) fn declared_from_search(search: &TextSearch, doc_path: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for m in &search.matches {
        if m.location.path == doc_path {
            continue;
        }
        for name in declared_names(&m.line) {
            out.push((name, m.location.path.clone()));
        }
    }
    out
}

fn build_items(
    decls: &[Declared],
    _doc_path: &str,
    typed: &str,
    replace: Range,
) -> Vec<CompletionItem> {
    let lowered = typed.to_ascii_lowercase();
    decls
        .iter()
        .filter(|d| d.name.to_ascii_lowercase().starts_with(&lowered))
        .map(|d| {
            let mut item = CompletionItem::new(&d.name, CompletionKind::Reference);
            item.insert_text = d.name.clone();
            item.snippet = false;
            item.replace = Some(replace);
            item
        })
        .collect()
}

/// Items for an `@middlewares { "…" }` string value.
pub(crate) fn list_items(
    text: &str,
    doc_path: &str,
    project: &dyn ProjectFiles,
    typed: &str,
    replace: Range,
) -> Vec<CompletionItem> {
    let decls = declarations(text, doc_path, project);
    build_items(&decls, doc_path, typed, replace)
}

/// Items for an `@middleware_replace_map { "slot:…" }` string value.
///
/// Only offered after a colon (the middleware value), not in slot position.
pub(crate) fn replace_items(
    text: &str,
    doc_path: &str,
    project: &dyn ProjectFiles,
    typed: &str,
    replace: Range,
    has_colon: bool,
) -> Vec<CompletionItem> {
    if !has_colon {
        return Vec::new();
    }
    let decls = declarations(text, doc_path, project);
    build_items(&decls, doc_path, typed, replace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{Location, Position, Range, TextMatch, TextSearch};

    fn range() -> Range {
        Range::new(Position::new(0, 0), Position::new(0, 0))
    }

    struct NoProject;
    impl ProjectFiles for NoProject {
        fn exists(&self, _path: &str) -> bool {
            false
        }
    }

    struct SearchProject {
        result: Option<TextSearch>,
    }
    impl ProjectFiles for SearchProject {
        fn exists(&self, _path: &str) -> bool {
            false
        }
        fn search_text(&self, _query: &TextQuery, _limit: u32) -> Option<TextSearch> {
            self.result.clone()
        }
    }

    fn hit(path: &str, line: &str) -> TextMatch {
        TextMatch {
            location: Location {
                path: path.to_string(),
                range: Range::new(Position::new(0, 0), Position::new(0, 0)),
            },
            line: line.to_string(),
        }
    }

    #[test]
    fn collects_declared_names_only_from_declaration_lines() {
        let text = "\
version \"2.0\"

middleware sign
middleware admin_auth
middleware \"quoted_name\"
// middleware fake_comment
@middlewares {\"use_only\"}
@server \"public\"
middleware app_auth
middleware sign
";
        assert_eq!(
            declared_names(text),
            vec![
                "sign".to_string(),
                "admin_auth".to_string(),
                "quoted_name".to_string(),
                "app_auth".to_string()
            ]
        );
        assert!(declared_names("schema foo {\n  middleware: string\n}\n").is_empty());
        assert!(declared_names("@middlewares{\"middleware1\",\"middleware2\"}\n").is_empty());
        assert!(declared_names("// middleware nope\n").is_empty());
    }

    #[test]
    fn declaration_may_be_indented_or_follow_annotations() {
        let text = "@server \"public\"\n  middleware admin_auth\n@middlewares {\"sign\"}\n";
        assert_eq!(declared_names(text), vec!["admin_auth"]);
    }

    #[test]
    fn current_document_declarations_are_offered_first() {
        let text = "middleware sign\nmiddleware admin_auth\n";
        let project = NoProject;
        let decls = declarations(text, "/project/spec/a.xidl", &project);
        let names: Vec<&str> = decls.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["sign", "admin_auth"]);
        let items = list_items(text, "/project/spec/a.xidl", &project, "", range());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "sign");
        assert_eq!(items[0].kind, Some(CompletionKind::Reference));
        assert!(!items[0].snippet);
        assert_eq!(items[0].insert_text, "sign");
        assert_eq!(items[0].replace, Some(range()));
    }

    #[test]
    fn project_search_results_are_merged_and_deduplicated() {
        let text = "middleware sign\n";
        let search = TextSearch {
            matches: vec![
                hit(
                    "/project/spec/middleware/middleware.xidl",
                    "middleware admin_auth",
                ),
                hit(
                    "/project/spec/middleware/middleware.xidl",
                    "middleware sign",
                ),
                hit(
                    "/project/spec/middleware/middleware.xidl",
                    "middleware cors",
                ),
                hit("/project/spec/other.xidl", "@middlewares {\"admin_auth\"}"),
            ],
            limit_hit: false,
        };
        let project = SearchProject {
            result: Some(search),
        };
        let decls = declarations(text, "/project/spec/act.xidl", &project);
        let names: Vec<&str> = decls.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["sign", "admin_auth", "cors"]);
        assert_eq!(decls[1].path, "/project/spec/middleware/middleware.xidl");
        let items = list_items(text, "/project/spec/act.xidl", &project, "ad", range());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "admin_auth");
    }

    #[test]
    fn search_results_from_the_current_document_are_ignored() {
        let search = TextSearch {
            matches: vec![hit("/project/spec/act.xidl", "middleware local_only")],
            limit_hit: false,
        };
        let project = SearchProject {
            result: Some(search),
        };
        let decls = declarations("", "/project/spec/act.xidl", &project);
        assert!(decls.is_empty());
    }

    #[test]
    fn degrades_to_document_names_when_search_is_unavailable() {
        let text = "middleware sign\n";
        let project = SearchProject { result: None };
        let items = list_items(text, "/project/spec/a.xidl", &project, "s", range());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "sign");
    }

    #[test]
    fn replace_map_only_completes_after_a_colon() {
        let text = "middleware sign\nmiddleware admin_auth\n";
        let project = NoProject;
        let after = replace_items(text, "/p/a.xidl", &project, "adm", range(), true);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].label, "admin_auth");
        let before = replace_items(text, "/p/a.xidl", &project, "au", range(), false);
        assert!(before.is_empty());
    }

    #[test]
    fn prefixes_filter_case_insensitively() {
        let text = "middleware sign\nmiddleware admin_auth\nmiddleware Sign_2\n";
        let project = NoProject;
        let items = list_items(text, "/p/a.xidl", &project, "SIG", range());
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["sign", "Sign_2"]);
    }

    #[test]
    fn parsing_search_matches_without_project_files() {
        let search = TextSearch {
            matches: vec![
                hit("/p/mw.xidl", "  middleware one"),
                hit("/p/mw.xidl", "middleware two"),
                hit("/p/mw.xidl", "// middleware commented"),
            ],
            limit_hit: false,
        };
        let found = declared_from_search(&search, "/p/other.xidl");
        assert_eq!(
            found,
            vec![
                ("one".to_string(), "/p/mw.xidl".to_string()),
                ("two".to_string(), "/p/mw.xidl".to_string()),
            ]
        );
    }
}
