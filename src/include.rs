//! Pure parsing of `include { "..." }` blocks and path resolution relative to
//! the including document. No host calls here.

use std::ops::Range as ByteRange;

use crate::lexer::{TokKind, lex};
use crate::text::{content_range, next_code, text_of, unquote};

/// String literals inside `include { ... }` blocks, with the byte range of
/// their contents (without the quotes).
pub(crate) fn include_strings(text: &str) -> Vec<(String, ByteRange<usize>)> {
    let toks = lex(text);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == TokKind::Ident
            && text_of(text, &toks[i]) == "include"
            && let Some(open) = next_code(&toks, i)
            && text_of(text, &toks[open]) == "{"
        {
            let mut depth = 0i32;
            let mut j = open;
            while j < toks.len() {
                if toks[j].kind == TokKind::Punct {
                    let w = text_of(text, &toks[j]);
                    if w == "{" {
                        depth += 1;
                    } else if w == "}" {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                } else if toks[j].kind == TokKind::Str && depth == 1 {
                    let s = unquote(text_of(text, &toks[j])).to_string();
                    out.push((s, content_range(&toks[j])));
                }
                j += 1;
            }
            i = j + 1;
            continue;
        }
        i += 1;
    }
    out
}

/// Resolve an include path relative to the directory of `doc_path`.
///
/// Handles both `\` and `/` separators, ignoring empty and `.` components and
/// popping a component for `..`. The result uses the separator style of
/// `doc_path` (`\` if it contains a backslash, else `/`).
pub(crate) fn resolve_include(doc_path: &str, include: &str) -> String {
    let last_sep = doc_path.rfind(['\\', '/']);
    let base = match last_sep {
        Some(k) => &doc_path[..k],
        None => "",
    };
    let sep = if doc_path.contains('\\') { '\\' } else { '/' };
    let leading = base.starts_with('/');
    let mut parts: Vec<&str> = base.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    for comp in include.split(['\\', '/']) {
        match comp {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join(&sep.to_string());
    if leading && !joined.starts_with('/') {
        format!("/{joined}")
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_include_paths() {
        let text = include_str!("../tests/fixtures/include/act.xidl");
        let incs = include_strings(text);
        assert_eq!(incs.len(), 2);
        assert_eq!(incs[0].0, "common.xidl");
        assert_eq!(incs[1].0, "db/op.xidl");
        assert_eq!(
            resolve_include(r"C:\code\go\workspace\src\act\spec\act.xidl", "db/op.xidl"),
            r"C:\code\go\workspace\src\act\spec\db\op.xidl"
        );
        assert_eq!(resolve_include("/a/b/c.xidl", "../d.xidl"), "/a/d.xidl");
    }

    #[test]
    fn resolve_include_normalizes_separators_dots_and_parents() {
        assert_eq!(
            resolve_include("/a/b/c.xidl", "./d/../e.xidl"),
            "/a/b/e.xidl"
        );
        assert_eq!(
            resolve_include(r"C:\repo\spec\act.xidl", r"db\op.xidl"),
            r"C:\repo\spec\db\op.xidl"
        );
        assert_eq!(
            resolve_include(r"C:\repo\spec\act.xidl", "../common.xidl"),
            r"C:\repo\common.xidl"
        );
        assert_eq!(
            resolve_include("relative/act.xidl", "sub/x.xidl"),
            "relative/sub/x.xidl"
        );
        assert_eq!(
            resolve_include("/a/b/c.xidl", "/abs/x.xidl"),
            "/a/b/abs/x.xidl"
        );
    }

    #[test]
    fn include_strings_handles_comments_and_nested_braces() {
        let text = "// include \"ignored.xidl\"\ninclude { // c\n \"a.xidl\"\n}\n";
        let incs = include_strings(text);
        assert_eq!(incs.len(), 1);
        assert_eq!(incs[0].0, "a.xidl");
        assert_eq!(&text[incs[0].1.clone()], "a.xidl");
        assert!(include_strings("include { }\n").is_empty());
    }
}
