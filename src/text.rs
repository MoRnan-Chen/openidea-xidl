//! Text helpers over raw tokens: slicing, unquoting, content ranges and
//! scanning for the previous/next non-comment token.

use std::ops::Range as ByteRange;

use crate::lexer::{RawTok, TokKind};

pub(crate) fn text_of<'a>(text: &'a str, tok: &RawTok) -> &'a str {
    &text[tok.start..tok.end]
}

/// Strip one pair of surrounding double quotes, if present.
pub(crate) fn unquote(s: &str) -> &str {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

/// The inner content range of a token: quoted/backticked strings exclude their
/// delimiters; everything else is the token range itself.
pub(crate) fn content_range(tok: &RawTok) -> ByteRange<usize> {
    match tok.kind {
        TokKind::Str | TokKind::Backtick if tok.end > tok.start + 1 => {
            (tok.start + 1)..(tok.end - 1)
        }
        _ => tok.start..tok.end,
    }
}

/// Index of the next non-comment token after `i`.
pub(crate) fn next_code(toks: &[RawTok], i: usize) -> Option<usize> {
    (i + 1..toks.len()).find(|&j| toks[j].kind != TokKind::Comment)
}

/// Index of the previous non-comment token before `i`.
pub(crate) fn prev_code(toks: &[RawTok], i: usize) -> Option<usize> {
    (0..i).rev().find(|&j| toks[j].kind != TokKind::Comment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn unquote_strips_matching_quotes_only() {
        assert_eq!(unquote("\"abc\""), "abc");
        assert_eq!(unquote("\"a"), "\"a");
        assert_eq!(unquote("abc"), "abc");
        assert_eq!(unquote("\"\""), "");
    }

    #[test]
    fn content_range_excludes_delimiters_for_strings_and_backticks() {
        let toks = lex("\"abc\" `x` foo");
        assert_eq!(content_range(&toks[0]), 1..4);
        assert_eq!(content_range(&toks[1]), 7..8);
        assert_eq!(content_range(&toks[2]), 10..13);
    }

    #[test]
    fn next_and_prev_code_skip_comments() {
        let toks = lex("a // c\n b");
        assert_eq!(next_code(&toks, 0), Some(2));
        assert_eq!(prev_code(&toks, 2), Some(0));
    }
}
