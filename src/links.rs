//! `document-links`: expose `include { "..." }` string contents that exist
//! inside the project as clickable document links.

use openidea_plugin::language_features::DocumentLink;
use openidea_plugin::providers::Document as ProviderDocument;
use openidea_plugin::{Range, text};

use crate::include::{include_strings, resolve_include};
use crate::project_files::{HostProjectFiles, ProjectFiles};

/// Document links for every `include` target present in the project.
pub(crate) fn document_links_with(
    doc: &ProviderDocument,
    files: &dyn ProjectFiles,
) -> Vec<DocumentLink> {
    let mut out = Vec::new();
    for (inc, range) in include_strings(&doc.text) {
        let target = resolve_include(&doc.path, &inc);
        if files.exists(&target) {
            out.push(DocumentLink {
                range: Range::new(
                    text::position(&doc.text, range.start),
                    text::position(&doc.text, range.end),
                ),
                target,
            });
        }
    }
    out
}

/// Convenience entry point: uses the real host port bound to the document.
pub(crate) fn document_links(doc: &ProviderDocument) -> Vec<DocumentLink> {
    document_links_with(doc, &HostProjectFiles::for_document(&doc.path))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn document_links_only_for_existing_targets() {
        let text = include_str!("../tests/fixtures/include/act.xidl");
        let d = doc("/project/act/spec/act.xidl", text);
        let files = FixedFiles(&[
            "/project/act/spec/common.xidl",
            "/project/act/spec/db/op.xidl",
        ]);
        let links = document_links_with(&d, &files);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, "/project/act/spec/common.xidl");
        assert_eq!(links[1].target, "/project/act/spec/db/op.xidl");
        assert_eq!(
            (links[0].range.start.line, links[0].range.start.character),
            (3, 3)
        );
        assert_eq!(
            (links[0].range.end.line, links[0].range.end.character),
            (3, 14)
        );
    }

    #[test]
    fn document_links_omit_missing_targets_and_empty_includes() {
        let text = include_str!("../tests/fixtures/include/act.xidl");
        let d = doc("/project/act/spec/act.xidl", text);
        let only_common = FixedFiles(&["/project/act/spec/common.xidl"]);
        let links = document_links_with(&d, &only_common);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "/project/act/spec/common.xidl");
        let none = document_links_with(&doc("/p/x.xidl", "version \"2.0\"\n"), &only_common);
        assert!(none.is_empty());
    }
}
