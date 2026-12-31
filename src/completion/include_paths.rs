//! Project `.xidl` paths for `include { "…" }` completion.
//!
//! Paths come from the host project through [`ProjectFiles`] (no host call
//! here). They are turned into paths relative to the document's directory,
//! filtered by the prefix typed inside the string, sorted by file name, and
//! offered as plain-text insertions that replace the string content while
//! keeping the quotes.

use openidea_plugin::Range;
use openidea_plugin::providers::{CompletionItem, CompletionKind};

use crate::project_files::ProjectFiles;

/// How many project files to ask the host for.
const FIND_LIMIT: u32 = 2000;
/// Maximum number of candidates returned to the editor.
pub(crate) const MAX_ITEMS: usize = 200;
/// Include files are always this extension (case-insensitive when matching).
const EXTENSION: &str = ".xidl";

/// Completion items for an `include` string.
///
/// `typed` is the text between the opening quote and the caret; `replace` covers
/// the whole string content (quotes excluded). When the string is unclosed
/// (`closed == false`) the inserted path also closes the quote.
pub(crate) fn items(
    project: &dyn ProjectFiles,
    doc_path: &str,
    typed: &str,
    closed: bool,
    replace: Range,
) -> Vec<CompletionItem> {
    let files = project.find_files("**/*.xidl", FIND_LIMIT);
    items_for_files(&files, doc_path, typed, closed, replace)
}

/// Pure core separated from the host port for direct unit tests.
pub(crate) fn items_for_files(
    files: &[String],
    doc_path: &str,
    typed: &str,
    closed: bool,
    replace: Range,
) -> Vec<CompletionItem> {
    let lowered = typed.to_ascii_lowercase();
    let mut candidates: Vec<String> = Vec::new();
    for file in files {
        if !has_xidl_extension(file) || same_path(file, doc_path) {
            continue;
        }
        let Some(rel) = relative_path(doc_path, file) else {
            continue;
        };
        let rel_lower = rel.to_ascii_lowercase();
        if prefix_match(&rel_lower, &lowered).is_none() {
            continue;
        }
        candidates.push(rel);
    }
    candidates.sort_by(|a, b| compare_paths(a, b));
    candidates.dedup();

    candidates
        .into_iter()
        .take(MAX_ITEMS)
        .enumerate()
        .map(|(index, rel)| {
            let mut item = CompletionItem::new(&rel, CompletionKind::File);
            item.insert_text = if closed { rel } else { format!("{rel}\"") };
            item.snippet = false;
            item.replace = Some(replace);
            item.sort_text = Some(format!("{index:03}"));
            item
        })
        .collect()
}

/// Sort by file name first, ignoring ASCII case. Same-named files prefer the
/// document's directory, then follow the full relative path.
fn compare_paths(a: &str, b: &str) -> std::cmp::Ordering {
    let a_name = a.rsplit('/').next().unwrap_or(a);
    let b_name = b.rsplit('/').next().unwrap_or(b);
    a_name
        .to_ascii_lowercase()
        .cmp(&b_name.to_ascii_lowercase())
        .then_with(|| {
            let a_current = !a.contains('/');
            let b_current = !b.contains('/');
            b_current.cmp(&a_current)
        })
        .then_with(|| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()))
        .then_with(|| a.cmp(b))
}

/// Whether the relative path matches the typed prefix: either the whole
/// relative path starts with it, or (without a `/` in the prefix) a path
/// segment does. Matching is case-insensitive.
fn prefix_match(rel_lower: &str, typed_lower: &str) -> Option<u8> {
    if typed_lower.is_empty() {
        return Some(0);
    }
    if rel_lower.starts_with(typed_lower) {
        return Some(0);
    }
    if !typed_lower.contains('/')
        && rel_lower
            .split('/')
            .any(|segment| segment.starts_with(typed_lower))
    {
        return Some(1);
    }
    None
}

fn has_xidl_extension(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        ext.len() == EXTENSION.len() - 1 && ext.eq_ignore_ascii_case(&EXTENSION[1..])
    })
}

fn to_slash(path: &str) -> String {
    path.replace('\\', "/")
}

fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn path_eq(a: &str, b: &str, ignore_case: bool) -> bool {
    if ignore_case {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// Whether two absolute-ish paths denote the same file.
fn same_path(a: &str, b: &str) -> bool {
    let a = to_slash(a);
    let b = to_slash(b);
    path_eq(&a, &b, is_windows_path(&a) || is_windows_path(&b))
}

/// Path of `candidate` relative to the directory of `doc_path`, `/` separated.
/// Returns `None` when no sensible relative path exists (different roots/drives
/// or the candidate is the document's own directory).
pub(crate) fn relative_path(doc_path: &str, candidate: &str) -> Option<String> {
    let doc = to_slash(doc_path);
    let cand = to_slash(candidate);
    let ignore_case = is_windows_path(&doc) || is_windows_path(&cand);
    let doc_dir = match doc.rfind('/') {
        Some(i) => &doc[..i],
        None => "",
    };
    let doc_abs = doc.starts_with('/');
    let cand_abs = cand.starts_with('/');
    if doc_abs != cand_abs {
        return None;
    }
    let doc_parts: Vec<&str> = doc_dir.split('/').filter(|p| !p.is_empty()).collect();
    let cand_parts: Vec<&str> = cand.split('/').filter(|p| !p.is_empty()).collect();
    if cand_parts.is_empty() {
        return None;
    }
    // A Windows drive is the first component; a different drive cannot be
    // expressed relative to the document.
    if ignore_case && !doc_parts.is_empty() && !doc_parts[0].eq_ignore_ascii_case(cand_parts[0]) {
        return None;
    }
    let mut common = 0;
    while common < doc_parts.len()
        && common < cand_parts.len()
        && path_eq(doc_parts[common], cand_parts[common], ignore_case)
    {
        common += 1;
    }
    if common == 0 && !doc_parts.is_empty() {
        return None;
    }
    let mut out = String::new();
    for _ in 0..(doc_parts.len() - common) {
        out.push_str("../");
    }
    out.push_str(&cand_parts[common..].join("/"));
    if out.is_empty() || out.ends_with('/') {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{Position, Range};

    fn range() -> Range {
        Range::new(Position::new(0, 0), Position::new(0, 0))
    }

    const DOC: &str = "/project/spec/tcg-server.xidl";
    const FILES: &[&str] = &[
        "/project/spec/tcg-server.xidl",
        "/project/spec/common.xidl",
        "/project/spec/healthz.xidl",
        "/project/spec/shared/image.xidl",
        "/project/spec/shared/key_url.xidl",
        "/project/spec/db/banner.xidl",
        "/project/spec/middleware/middleware.xidl",
        "/project/spec/admin/cors.xidl",
        "/project/root.xidl",
        "/other/outside.xidl",
        "/project/spec/notes.txt",
    ];

    fn files() -> Vec<String> {
        FILES.iter().map(|s| (*s).to_string()).collect()
    }

    fn labels(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn lists_project_xidl_paths_relative_to_the_document_and_excludes_self() {
        let items = items_for_files(&files(), DOC, "", true, range());
        assert!(items.iter().all(|i| i.label != "tcg-server.xidl"));
        assert!(items.iter().all(|i| !i.label.contains("outside")));
        assert!(items.iter().all(|i| !i.label.ends_with(".txt")));
        let labels = labels(&items);
        assert!(labels.contains(&"common.xidl"));
        assert!(labels.contains(&"shared/image.xidl"));
        assert!(labels.contains(&"db/banner.xidl"));
        assert!(labels.contains(&"middleware/middleware.xidl"));
        assert!(labels.contains(&"../root.xidl"));
        assert!(items.iter().all(|i| !i.insert_text.contains('\\')));
        assert!(items.iter().all(|i| !i.label.contains('\\')));
        let first = &items[0];
        assert_eq!(first.label, "db/banner.xidl");
        assert_eq!(first.kind, Some(CompletionKind::File));
        assert!(!first.snippet);
        assert_eq!(first.replace, Some(range()));
        assert_eq!(first.insert_text, first.label);
        assert!(items.windows(2).all(|pair| {
            pair[0].sort_text.as_deref().unwrap() < pair[1].sort_text.as_deref().unwrap()
        }));
    }

    #[test]
    fn prefix_filters_whole_relative_path() {
        let items = items_for_files(&files(), DOC, "shar", true, range());
        assert_eq!(
            labels(&items),
            vec!["shared/image.xidl", "shared/key_url.xidl"]
        );
        let items = items_for_files(&files(), DOC, "shared/im", true, range());
        assert_eq!(labels(&items), vec!["shared/image.xidl"]);
        let items = items_for_files(&files(), DOC, "db/ba", true, range());
        assert_eq!(labels(&items), vec!["db/banner.xidl"]);
        let items = items_for_files(&files(), DOC, "SHAR", true, range());
        assert_eq!(items.len(), 2, "prefix match is case-insensitive");
        assert!(items_for_files(&files(), DOC, "zzz", true, range()).is_empty());
    }

    #[test]
    fn bare_file_name_prefix_matches_a_path_segment() {
        let items = items_for_files(&files(), DOC, "image", true, range());
        assert_eq!(labels(&items), vec!["shared/image.xidl"]);
        let items = items_for_files(&files(), DOC, "middle", true, range());
        assert_eq!(labels(&items), vec!["middleware/middleware.xidl"]);
        // With a `/` typed only relative-path prefixes match.
        assert!(
            items_for_files(&files(), DOC, "shared/imag", true, range())
                .iter()
                .all(|i| i.label == "shared/image.xidl")
        );
    }

    #[test]
    fn file_names_sort_first_regardless_of_directory() {
        let items = items_for_files(&files(), DOC, "", true, range());
        assert_eq!(
            labels(&items),
            vec![
                "db/banner.xidl",
                "common.xidl",
                "admin/cors.xidl",
                "healthz.xidl",
                "shared/image.xidl",
                "shared/key_url.xidl",
                "middleware/middleware.xidl",
                "../root.xidl",
            ]
        );
        assert_eq!(items[0].sort_text.as_deref(), Some("000"));
        assert_eq!(items.last().unwrap().sort_text.as_deref(), Some("007"));
    }

    #[test]
    fn same_file_name_prefers_the_current_directory_then_relative_path() {
        let files = [
            "/project/spec/admin/common.xidl".to_string(),
            "/project/common.xidl".to_string(),
            "/project/spec/common.xidl".to_string(),
        ];
        let items = items_for_files(&files, DOC, "", true, range());
        assert_eq!(
            labels(&items),
            vec!["common.xidl", "../common.xidl", "admin/common.xidl"]
        );
    }

    #[test]
    fn file_name_sort_ignores_ascii_case() {
        let files = [
            "/project/spec/zeta.xidl".to_string(),
            "/project/spec/Alpha.xidl".to_string(),
            "/project/spec/beta.xidl".to_string(),
        ];
        let items = items_for_files(&files, DOC, "", true, range());
        assert_eq!(labels(&items), vec!["Alpha.xidl", "beta.xidl", "zeta.xidl"]);
    }

    #[test]
    fn unclosed_string_closes_the_quote() {
        let items = items_for_files(&files(), DOC, "comm", false, range());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "common.xidl");
        assert_eq!(items[0].insert_text, "common.xidl\"");
        // Closed strings never add a quote.
        let items = items_for_files(&files(), DOC, "comm", true, range());
        assert_eq!(items[0].insert_text, "common.xidl");
    }

    #[test]
    fn windows_paths_become_slash_separated_relative_paths() {
        let doc = r"C:\proj\spec\tcg-server.xidl";
        let files: Vec<String> = [
            r"C:\proj\spec\tcg-server.xidl",
            r"C:\proj\spec\common.xidl",
            r"C:\proj\spec\shared\image.xidl",
            r"C:\proj\root.xidl",
            r"D:\other\image.xidl",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let items = items_for_files(&files, doc, "", true, range());
        assert_eq!(
            labels(&items),
            vec!["common.xidl", "shared/image.xidl", "../root.xidl"]
        );
        let upper = items_for_files(
            &[r"C:\PROJ\Spec\Common.xidl".to_string()],
            doc,
            "",
            true,
            range(),
        );
        assert_eq!(labels(&upper), vec!["Common.xidl"]);
    }

    #[test]
    fn limit_and_dedup() {
        let many: Vec<String> = (0..MAX_ITEMS + 50)
            .map(|i| format!("/project/spec/f{i:03}.xidl"))
            .collect();
        let items = items_for_files(&many, DOC, "", true, range());
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(items[0].label, "f000.xidl");
        assert_eq!(items[199].label, "f199.xidl");
        assert_eq!(items[199].sort_text.as_deref(), Some("199"));
        let dup = [
            "/project/spec/common.xidl".to_string(),
            "/project/spec/common.xidl".to_string(),
        ];
        let items = items_for_files(&dup, DOC, "", true, range());
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn relative_path_edge_cases() {
        assert_eq!(
            relative_path("/project/spec/act.xidl", "/project/spec/db/op.xidl"),
            Some("db/op.xidl".to_string())
        );
        assert_eq!(
            relative_path("/project/spec/act.xidl", "/project/common.xidl"),
            Some("../common.xidl".to_string())
        );
        assert_eq!(
            relative_path("/act.xidl", "/x.xidl"),
            Some("x.xidl".to_string())
        );
        assert_eq!(relative_path("act.xidl", "/project/x.xidl"), None);
        assert_eq!(relative_path(r"C:\a\b\act.xidl", r"D:\x.xidl"), None);
        // A document's own path resolves to its relative filename; the include
        // candidate list filters the document itself out by full path.
        assert_eq!(
            relative_path(r"C:\a\act.xidl", r"C:\a\act.xidl"),
            Some("act.xidl".to_string())
        );
    }
}
