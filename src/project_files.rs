//! Host port for read-only project information used by navigation, links and
//! completion: whether a path exists, which files match a glob, and text search.
//!
//! This is the only module that calls `openidea_plugin::host`. Keeping the host
//! lookups behind a small trait lets navigation, link and completion logic be
//! unit-tested with in-memory substitutes instead of relying on the global mock
//! host. Every host error degrades to an empty/false answer.

use openidea_plugin::host;
use openidea_plugin::{TextQuery, TextSearch};

/// Answers read-only questions about the project owning the current document.
pub(crate) trait ProjectFiles {
    fn exists(&self, path: &str) -> bool;

    /// Project files matching `glob`, as absolute paths. Empty on error.
    fn find_files(&self, _glob: &str, _limit: u32) -> Vec<String> {
        Vec::new()
    }

    /// Project text search results. `None` when the search failed.
    fn search_text(&self, _query: &TextQuery, _limit: u32) -> Option<TextSearch> {
        None
    }
}

/// Real implementation backed by the OpenIDEA host: resolves the project for
/// `doc_path` and asks it the read-only project queries. Any host error is
/// treated as "nothing found" (degrade gracefully).
pub(crate) struct HostProjectFiles<'a> {
    doc_path: &'a str,
}

impl<'a> HostProjectFiles<'a> {
    /// Create a port bound to the document being edited or navigated.
    pub(crate) fn for_document(doc_path: &'a str) -> Self {
        Self { doc_path }
    }
}

impl ProjectFiles for HostProjectFiles<'_> {
    fn exists(&self, path: &str) -> bool {
        host::project_of(self.doc_path)
            .map(|project| project.exists(path).unwrap_or(false))
            .unwrap_or(false)
    }

    fn find_files(&self, glob: &str, limit: u32) -> Vec<String> {
        host::project_of(self.doc_path)
            .and_then(|project| project.find_files(glob, limit).ok())
            .unwrap_or_default()
    }

    fn search_text(&self, query: &TextQuery, limit: u32) -> Option<TextSearch> {
        host::project_of(self.doc_path).and_then(|project| project.search_text(query, limit).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    #[test]
    fn host_port_uses_the_open_project_for_exists_checks() {
        let host = MockHost::install();
        host.set_project_root(Some("/project"));
        host.add_file("/project/act/spec/common.xidl", "version \"2.0\"\n");
        let doc_path = "/project/act/spec/act.xidl";
        let files = HostProjectFiles::for_document(doc_path);
        assert!(files.exists("/project/act/spec/common.xidl"));
        assert!(!files.exists("/project/act/spec/missing.xidl"));
        // A document outside any open project has no files.
        let outside = HostProjectFiles::for_document("/nonexistent/project/x.xidl");
        assert!(!outside.exists("/nonexistent/project/y.xidl"));
    }

    #[test]
    fn host_port_finds_xidl_files_including_project_root() {
        let host = MockHost::install();
        host.set_project_root(Some("/project"));
        host.add_file("/project/spec/act.xidl", "version \"2.0\"\n");
        host.add_file("/project/spec/common.xidl", "version \"2.0\"\n");
        host.add_file("/project/spec/db/op.xidl", "version \"2.0\"\n");
        host.add_file("/project/spec/not_xidl.go", "package spec\n");
        host.add_file("/project/root.xidl", "version \"2.0\"\n");
        let files = HostProjectFiles::for_document("/project/spec/act.xidl");
        let mut found = files.find_files("**/*.xidl", 100);
        found.sort();
        assert_eq!(
            found,
            vec![
                "/project/root.xidl",
                "/project/spec/act.xidl",
                "/project/spec/common.xidl",
                "/project/spec/db/op.xidl",
            ]
        );
        // The limit is respected and a document outside the project has no files.
        assert_eq!(files.find_files("**/*.xidl", 2).len(), 2);
        let outside = HostProjectFiles::for_document("/nonexistent/project/x.xidl");
        assert!(outside.find_files("**/*.xidl", 100).is_empty());
    }
}
