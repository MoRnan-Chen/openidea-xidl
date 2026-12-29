//! Optional audit over a real corpus of `.xidl` files.
//!
//! Disabled unless `XIDL_CORPUS_ROOT` names a directory of `.xidl` files (for
//! example the local company monorepo). Without it, the test prints a notice
//! and returns, so CI and contributors do not depend on machine-specific paths.
//!
//! Run locally:
//!   `$env:XIDL_CORPUS_ROOT = 'C:\code\go\workspace\src'; cargo test --test corpus_audit -- --nocapture`

use std::path::{Path, PathBuf};

use openidea_plugin::indexing::{Document as IndexDocument, DocumentIndexer};
use openidea_plugin::syntax::SyntaxProvider;
use openidea_plugin_xidl::XidlPlugin;

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("xidl"))
                .unwrap_or(false)
            {
                out.push(p);
            }
        }
    }
}

fn corpus_files() -> Option<Vec<PathBuf>> {
    let Some(root) = std::env::var_os("XIDL_CORPUS_ROOT") else {
        eprintln!("skipping corpus audit: set XIDL_CORPUS_ROOT to a directory of .xidl files");
        return None;
    };
    let root = PathBuf::from(root);
    assert!(
        root.is_dir(),
        "XIDL_CORPUS_ROOT does not point to a directory: {}",
        root.display()
    );
    let mut files = Vec::new();
    walk(&root, &mut files);
    assert!(
        !files.is_empty(),
        "XIDL_CORPUS_ROOT contains no .xidl files: {}",
        root.display()
    );
    Some(files)
}

#[test]
fn corpus_audit() {
    let Some(files) = corpus_files() else { return };
    let mut plugin = XidlPlugin;
    let mut total_defs = 0usize;
    let mut total_refs = 0usize;
    let mut total_incs = 0usize;
    for p in &files {
        let text = std::fs::read_to_string(p).unwrap_or_default();
        // Syntax tokens: ordered, non-overlapping, inside the text.
        let toks = plugin.highlights("xidl", &text);
        let mut last = 0usize;
        for t in &toks {
            assert!(t.range.start >= last, "overlap in {:?}", p);
            assert!(
                t.range.start < t.range.end && t.range.end <= text.len(),
                "bad range in {:?}",
                p
            );
            last = t.range.end;
        }
        // Index edges: both definitions and references are located inside the text.
        let doc = IndexDocument {
            path: p.to_string_lossy().to_string(),
            text: text.clone(),
            symbols: vec![],
        };
        let edges = plugin.index(&doc);
        for a in edges.definitions.iter().chain(edges.references.iter()) {
            assert!(
                a.range.start.line <= a.range.end.line,
                "bad anchor order in {:?}",
                p
            );
        }
        total_defs += edges.definitions.len();
        total_refs += edges.references.len();
        total_incs += count_includes(&text);
        // Outline and folding must not panic on any real file.
        let _ = plugin.outline("xidl", &text);
        let _ = plugin.folding("xidl", &text);
    }
    eprintln!(
        "corpus: {} files, {} defs, {} refs, {} includes",
        files.len(),
        total_defs,
        total_refs,
        total_incs
    );
    // Loose sanity floors: the corpus may grow or shrink over time, but an empty
    // scan (broken walker / wrong variable) must fail loudly.
    assert!(!files.is_empty());
    assert!(total_defs >= 1, "no schema definitions found in corpus");
    assert!(total_refs >= 1, "no schema references found in corpus");
}

/// Count `include { ... }` string literals without reaching into the crate internals.
/// Operates on ASCII delimiters only and walks by bytes safely (non-ASCII bytes are
/// skipped as ordinary bytes, so no UTF-8 boundary panic can occur).
fn count_includes(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    while i + 7 <= bytes.len() {
        if &bytes[i..i + 7] == b"include" {
            let before_ok =
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if before_ok {
                let mut j = i + 7;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'{' {
                    let start = j + 1;
                    let mut quotes = 0usize;
                    let mut k = start;
                    while k < bytes.len() && bytes[k] != b'}' {
                        if bytes[k] == b'"' {
                            quotes += 1;
                        }
                        k += 1;
                    }
                    if k < bytes.len() && bytes[k] == b'}' {
                        count += quotes / 2;
                        i = k + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    count
}
