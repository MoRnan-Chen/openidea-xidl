//! Context-aware syntax classification and highlighting tokens.
//!
//! [`classify`] walks the raw token stream once, tracking brace contexts
//! (`schema`, `endpoints`, `? { ... }` query params, path params, `def`, `cmd`,
//! `include`, annotation values) and the lexical states (`expect_type`,
//! `after_http_verb`, `after_schema_kw`, ...). The result is aligned one entry
//! per raw token (comments included). [`highlights`] maps it to the host's
//! [`Token`] list; ranges are UTF-8 byte offsets.

use openidea_plugin::syntax::{Highlight, Token};

use crate::lexer::{HTTP_VERBS, KEYWORDS, RawTok, TokKind, is_builtin, lex};
use crate::schema::collect_schema_names;
use crate::text::{next_code, prev_code, text_of};

/// A raw token together with the highlight category assigned by [`classify`].
#[derive(Clone, Debug)]
pub(crate) struct Classified {
    pub tok: RawTok,
    pub kind: Highlight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ctx {
    Top,
    Schema,
    Endpoints,
    Query,
    Def,
    Cmd,
    Include,
    AnnotationValue,
    PathParam,
    Other,
}

fn brace_ctx(text: &str, toks: &[RawTok], i: usize) -> Ctx {
    let Some(p) = prev_code(toks, i) else {
        return Ctx::Other;
    };
    let pw = text_of(text, &toks[p]);
    match toks[p].kind {
        TokKind::Annotation => Ctx::AnnotationValue,
        TokKind::Punct if pw == "?" => Ctx::Query,
        TokKind::Ident | TokKind::Str | TokKind::Backtick => {
            match pw {
                "include" => return Ctx::Include,
                "def" => return Ctx::Def,
                "endpoints" => return Ctx::Endpoints,
                _ => {}
            }
            let pp = prev_code(toks, p);
            let ppw = pp.map(|j| text_of(text, &toks[j]));
            match ppw {
                Some("schema") => Ctx::Schema,
                Some("cmd") => Ctx::Cmd,
                _ => Ctx::Other,
            }
        }
        _ => Ctx::Other,
    }
}

/// Classify every token with a highlight category. The result is aligned with
/// [`crate::lexer::lex`] (one entry per raw token, comments included).
pub(crate) fn classify(text: &str) -> Vec<Classified> {
    let toks = lex(text);
    let schema_names = collect_schema_names(text, &toks);
    let mut out = Vec::with_capacity(toks.len());
    let mut stack: Vec<Ctx> = vec![Ctx::Top];
    let mut expect_type = false;
    let mut type_line = 0u32;
    let mut after_http_verb = false;
    let mut path_started = false;
    let mut after_schema_kw = false;
    let mut after_cmd_kw = false;
    let mut after_middleware_kw = false;
    let mut in_map = 0u32;
    let mut prev_end = 0usize;

    for i in 0..toks.len() {
        let tok = &toks[i];
        let gap = &text[prev_end..tok.start];
        let new_line = gap.contains('\n');
        let has_ws = gap.chars().any(|c| c.is_whitespace());
        if new_line {
            after_schema_kw = false;
            after_cmd_kw = false;
            after_middleware_kw = false;
            if expect_type && tok.line > type_line {
                expect_type = false;
            }
            if in_map > 0 && tok.line > type_line {
                in_map = 0;
            }
        }
        if after_http_verb && path_started && has_ws {
            after_http_verb = false;
            path_started = false;
        }
        if tok.kind == TokKind::Comment {
            out.push(Classified {
                tok: tok.clone(),
                kind: Highlight::Comment,
            });
            prev_end = tok.end;
            continue;
        }

        let ctx = *stack.last().unwrap_or(&Ctx::Top);
        let word = text_of(text, tok);
        let next = next_code(&toks, i);
        let next_word = next.map(|j| text_of(text, &toks[j]));
        let next2 = next.and_then(|j| next_code(&toks, j));
        let optional_colon = next_word == Some("?")
            && next2
                .map(|j| text_of(text, &toks[j]) == ":")
                .unwrap_or(false);
        let prev = prev_code(&toks, i);
        let prev_word = prev.map(|j| text_of(text, &toks[j]));
        let in_path = after_http_verb && ctx != Ctx::PathParam;
        let kind: Highlight;

        match tok.kind {
            TokKind::Comment => unreachable!(),
            TokKind::Annotation => {
                kind = Highlight::Attribute;
                after_schema_kw = false;
                after_cmd_kw = false;
                after_middleware_kw = false;
                after_http_verb = false;
                path_started = false;
            }
            TokKind::Str => {
                if after_schema_kw {
                    kind = Highlight::Type;
                    after_schema_kw = false;
                } else if after_cmd_kw {
                    kind = Highlight::Function;
                    after_cmd_kw = false;
                } else if in_path {
                    kind = Highlight::StringSpecial;
                    path_started = true;
                } else {
                    kind = Highlight::String;
                }
            }
            TokKind::Backtick => {
                if in_path {
                    kind = Highlight::StringSpecial;
                    path_started = true;
                } else if next_word == Some(":") || optional_colon {
                    kind = Highlight::Property;
                } else {
                    kind = Highlight::StringSpecial;
                }
            }
            TokKind::Number => {
                if in_path {
                    kind = Highlight::StringSpecial;
                    path_started = true;
                } else {
                    kind = Highlight::Number;
                    if ctx == Ctx::Endpoints
                        && let Ok(n) = word.parse::<u32>()
                        && (100..=599).contains(&n)
                        && next
                            .map(|j| toks[j].kind == TokKind::Ident)
                            .unwrap_or(false)
                    {
                        expect_type = true;
                        type_line = tok.line;
                    }
                }
            }
            TokKind::Punct => match word {
                "{" => {
                    let c = if in_path {
                        Ctx::PathParam
                    } else {
                        brace_ctx(text, &toks, i)
                    };
                    stack.push(c);
                    if c == Ctx::PathParam {
                        path_started = true;
                    } else {
                        after_http_verb = false;
                        path_started = false;
                    }
                    expect_type = false;
                    kind = Highlight::Punctuation;
                }
                "}" => {
                    let popped = if stack.len() > 1 {
                        stack.pop().unwrap_or(Ctx::Top)
                    } else {
                        Ctx::Top
                    };
                    if popped != Ctx::PathParam {
                        after_http_verb = false;
                        path_started = false;
                    }
                    expect_type = false;
                    kind = Highlight::Punctuation;
                }
                ":" => {
                    after_http_verb = false;
                    path_started = false;
                    if matches!(ctx, Ctx::Schema | Ctx::Query | Ctx::PathParam) {
                        expect_type = true;
                        type_line = tok.line;
                    }
                    kind = Highlight::Punctuation;
                }
                "," => {
                    after_http_verb = false;
                    path_started = false;
                    if in_map > 0 {
                        expect_type = true;
                        type_line = tok.line;
                    } else if expect_type {
                        expect_type = false;
                    }
                    kind = Highlight::Punctuation;
                }
                ";" => {
                    after_http_verb = false;
                    path_started = false;
                    expect_type = false;
                    kind = Highlight::Punctuation;
                }
                "." => {
                    after_http_verb = false;
                    path_started = false;
                    if ctx == Ctx::Endpoints {
                        expect_type = true;
                        type_line = tok.line;
                    }
                    kind = Highlight::Punctuation;
                }
                "?" => {
                    after_http_verb = false;
                    path_started = false;
                    kind = Highlight::Punctuation;
                }
                "=" => {
                    after_http_verb = false;
                    path_started = false;
                    expect_type = false;
                    kind = Highlight::Operator;
                }
                "*" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        kind = Highlight::Operator;
                    }
                }
                "<" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        if prev_word == Some("map") {
                            in_map += 1;
                            expect_type = true;
                            type_line = tok.line;
                        }
                        kind = Highlight::Operator;
                    }
                }
                ">" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        if in_map > 0 {
                            in_map -= 1;
                            if in_map == 0 {
                                expect_type = false;
                            }
                        }
                        kind = Highlight::Operator;
                    }
                }
                "[" | "]" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        kind = Highlight::Punctuation;
                    }
                }
                "/" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        kind = Highlight::Punctuation;
                    }
                }
                "-" | "+" | "!" | "&" | "|" => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        kind = Highlight::Operator;
                    }
                }
                _ => {
                    if in_path {
                        kind = Highlight::StringSpecial;
                        path_started = true;
                    } else {
                        kind = Highlight::Punctuation;
                    }
                }
            },
            TokKind::Ident => {
                if in_path {
                    kind = Highlight::StringSpecial;
                    path_started = true;
                } else if after_schema_kw {
                    kind = Highlight::Type;
                    after_schema_kw = false;
                } else if after_cmd_kw {
                    kind = Highlight::Function;
                    after_cmd_kw = false;
                } else if after_middleware_kw {
                    kind = Highlight::Function;
                    after_middleware_kw = false;
                } else if KEYWORDS.contains(&word) {
                    kind = Highlight::Keyword;
                    if HTTP_VERBS.contains(&word) && ctx == Ctx::Endpoints {
                        after_http_verb = true;
                        path_started = false;
                    }
                    if word == "schema" {
                        after_schema_kw = true;
                    }
                    if word == "cmd" {
                        after_cmd_kw = true;
                    }
                    if word == "middleware" {
                        after_middleware_kw = true;
                    }
                } else if is_builtin(word) {
                    kind = Highlight::Builtin;
                    if expect_type {
                        expect_type = false;
                    }
                } else if expect_type {
                    kind = Highlight::Type;
                    expect_type = false;
                } else if schema_names.contains(word) {
                    kind = Highlight::Type;
                } else if next_word == Some(":")
                    || optional_colon
                    || ctx == Ctx::Def
                    || (ctx == Ctx::Schema && next_word == Some("="))
                {
                    kind = Highlight::Property;
                } else {
                    kind = Highlight::Variable;
                }
            }
        }

        out.push(Classified {
            tok: tok.clone(),
            kind,
        });
        prev_end = tok.end;
    }
    out
}

/// Highlight tokens for the whole document, in source order.
pub(crate) fn highlights(text: &str) -> Vec<Token> {
    classify(text)
        .into_iter()
        .map(|c| Token {
            range: c.tok.start..c.tok.end,
            kind: c.kind,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_at(text: &str, needle: &str) -> Option<Highlight> {
        let start = text.find(needle)?;
        classify(text)
            .into_iter()
            .find(|c| c.tok.start <= start && start < c.tok.end)
            .map(|c| c.kind)
    }

    const SAMPLE: &str = include_str!("../tests/fixtures/highlight_sample.xidl");

    #[test]
    fn highlights_keywords_annotations_strings_and_types() {
        assert_eq!(kind_at(SAMPLE, "version"), Some(Highlight::Keyword));
        assert_eq!(kind_at(SAMPLE, "include"), Some(Highlight::Keyword));
        assert_eq!(kind_at(SAMPLE, "common.xidl"), Some(Highlight::String));
        assert_eq!(kind_at(SAMPLE, "@summary"), Some(Highlight::Attribute));
        assert_eq!(kind_at(SAMPLE, "解密密文"), Some(Highlight::String));
        assert_eq!(kind_at(SAMPLE, "get"), Some(Highlight::Keyword));
        assert_eq!(
            kind_at(SAMPLE, "/act/admin/secret_text/decrypt"),
            Some(Highlight::StringSpecial)
        );
        assert_eq!(kind_at(SAMPLE, "text ?: string"), Some(Highlight::Property));
        assert_eq!(kind_at(SAMPLE, "string"), Some(Highlight::Builtin));
        assert_eq!(kind_at(SAMPLE, "text_decrypt_resp"), Some(Highlight::Type));
        assert_eq!(kind_at(SAMPLE, "result"), Some(Highlight::Property));
        assert_eq!(kind_at(SAMPLE, "schema"), Some(Highlight::Keyword));
    }

    #[test]
    fn tokens_are_sorted_and_non_overlapping() {
        for sample in [
            SAMPLE,
            include_str!("../tests/fixtures/schema_graph.xidl"),
            include_str!("../tests/fixtures/quoted_schema.xidl"),
            include_str!("../tests/fixtures/unicode_literals.xidl"),
            include_str!("../tests/fixtures/activity_cancel.xidl"),
            include_str!("../tests/fixtures/edge_unclosed.xidl"),
            include_str!("../tests/fixtures/edge_comments_only.xidl"),
        ] {
            let toks = highlights(sample);
            let mut last = 0usize;
            for t in &toks {
                assert!(t.range.start >= last, "overlap at {:?}", t.range);
                assert!(t.range.start < t.range.end);
                assert!(t.range.end <= sample.len());
                last = t.range.end;
            }
        }
    }

    #[test]
    fn highlights_unicode_annotations_and_string_ranges() {
        let text = include_str!("../tests/fixtures/unicode_literals.xidl");
        let toks = highlights(text);
        // Tokens must stay within the UTF-8 text and not overlap; every token is a valid slice.
        for t in &toks {
            assert!(
                text.get(t.range.clone()).is_some(),
                "invalid UTF-8 boundary: {:?}",
                t.range
            );
        }
        assert!(toks.iter().any(|t| t.kind == Highlight::Attribute));
        assert!(toks.iter().any(|t| t.kind == Highlight::Property));
    }

    #[test]
    fn highlights_quoted_schema_and_commands() {
        let text = include_str!("../tests/fixtures/quoted_schema.xidl");
        assert_eq!(
            kind_at(text, "\"test_push_order_resp\""),
            Some(Highlight::Type)
        );
        assert_eq!(kind_at(text, "cmd"), Some(Highlight::Keyword));
        assert_eq!(kind_at(text, "root"), Some(Highlight::Function));
    }
}
