//! Host port for checking whether a path exists inside the open project.
//!
//! This is the only module that calls `openidea_plugin::host`. Keeping the host
//! lookup behind a small trait lets navigation and link logic be unit-tested
//! with an in-memory substitute instead of relying on the global mock host.

use openidea_plugin::host;

/// Answers whether `path` exists inside the project owning the current document.
pub(crate) trait ProjectFiles {
    fn exists(&self, path: &str) -> bool;
}

/// Real implementation backed by the OpenIDEA host: resolves the project for
/// `doc_path` and asks it whether `target` exists. Any host error is treated as
/// "not present" (degrade gracefully).
pub(crate) struct HostProjectFiles<'a> {
    doc_path: &'a str,
}

impl<'a> HostProjectFiles<'a> {
    /// Create a port bound to the document being navigated.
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
}
