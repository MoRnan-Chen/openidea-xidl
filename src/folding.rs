//! Code folding: every `{ ... }` block, delegated to the SDK's bracket folders.

use openidea_plugin::syntax::Fold;

pub(crate) fn folding(text: &str) -> Vec<Fold> {
    openidea_plugin::syntax::bracket_folds(text, b'{', b'}', &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_handles_unclosed_braces_without_panicking() {
        let folds = folding(include_str!("../tests/fixtures/edge_unclosed.xidl"));
        let _ = folds;
        let _ = folding("");
    }

    #[test]
    fn folding_reports_nested_blocks() {
        let text = include_str!("../tests/fixtures/activity_cancel.xidl");
        let folds = folding(text);
        assert!(!folds.is_empty());
        for f in &folds {
            assert!(f.start_line <= f.end_line);
        }
    }
}
