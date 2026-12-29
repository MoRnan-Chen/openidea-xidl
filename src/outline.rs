//! Structure outline: `schema` blocks, `endpoints` blocks with their `@name`
//! endpoints, and `cmd` declarations.

use openidea_plugin::syntax::{Symbol, SymbolKind};

use crate::lexer::{RawTok, TokKind, lex};
use crate::text::{content_range, next_code, text_of, unquote};

/// Index of the token that closes the `{` at `open`, or `None` if unclosed.
fn matching_brace(text: &str, toks: &[RawTok], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (j, tok) in toks.iter().enumerate().skip(open) {
        if tok.kind == TokKind::Punct {
            match text_of(text, tok) {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(j);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

pub(crate) fn outline(text: &str) -> Vec<Symbol> {
    let toks = lex(text);
    let mut syms: Vec<Symbol> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        let t = &toks[i];
        if t.kind == TokKind::Ident {
            let w = text_of(text, t);
            if w == "schema" {
                if let Some(j) = next_code(&toks, i) {
                    let nt = &toks[j];
                    if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                        let name = if nt.kind == TokKind::Str {
                            unquote(text_of(text, nt)).to_string()
                        } else {
                            text_of(text, nt).to_string()
                        };
                        let name_range = content_range(nt);
                        if let Some(open) = next_code(&toks, j)
                            && text_of(text, &toks[open]) == "{"
                            && let Some(close) = matching_brace(text, &toks, open)
                        {
                            syms.push(Symbol {
                                name,
                                detail: Some("schema".into()),
                                kind: SymbolKind::Struct,
                                range: t.start..toks[close].end,
                                name_range,
                                parent: None,
                            });
                            i = close + 1;
                            continue;
                        }
                    }
                }
            } else if w == "endpoints" {
                if let Some(open) = next_code(&toks, i)
                    && text_of(text, &toks[open]) == "{"
                    && let Some(close) = matching_brace(text, &toks, open)
                {
                    let block_idx = syms.len();
                    syms.push(Symbol {
                        name: "endpoints".into(),
                        detail: Some("endpoints".into()),
                        kind: SymbolKind::Namespace,
                        range: t.start..toks[close].end,
                        name_range: t.start..t.end,
                        parent: None,
                    });
                    let mut k = open + 1;
                    while k < close {
                        if toks[k].kind == TokKind::Annotation
                            && text_of(text, &toks[k]) == "@name"
                            && let Some(s) = next_code(&toks, k)
                            && s < close
                            && toks[s].kind == TokKind::Str
                        {
                            let name = unquote(text_of(text, &toks[s])).to_string();
                            let name_range = content_range(&toks[s]);
                            let mut depth = 0i32;
                            let mut end_tok = s;
                            let mut m = s + 1;
                            while m < close {
                                if toks[m].kind == TokKind::Punct {
                                    let mw = text_of(text, &toks[m]);
                                    if mw == "{" {
                                        depth += 1;
                                    } else if mw == "}" {
                                        depth -= 1;
                                    } else if mw == ";" && depth == 0 {
                                        end_tok = m;
                                        break;
                                    }
                                }
                                end_tok = m;
                                m += 1;
                            }
                            syms.push(Symbol {
                                name,
                                detail: Some("endpoint".into()),
                                kind: SymbolKind::Function,
                                range: toks[k].start..toks[end_tok].end,
                                name_range,
                                parent: Some(block_idx),
                            });
                            k = end_tok + 1;
                            continue;
                        }
                        k += 1;
                    }
                    i = close + 1;
                    continue;
                }
            } else if w == "cmd"
                && let Some(j) = next_code(&toks, i)
            {
                let nt = &toks[j];
                if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                    let name = if nt.kind == TokKind::Str {
                        unquote(text_of(text, nt)).to_string()
                    } else {
                        text_of(text, nt).to_string()
                    };
                    let name_range = content_range(nt);
                    let mut end = nt.end;
                    if let Some(open) = next_code(&toks, j)
                        && text_of(text, &toks[open]) == "{"
                        && let Some(close) = matching_brace(text, &toks, open)
                    {
                        end = toks[close].end;
                    }
                    syms.push(Symbol {
                        name,
                        detail: Some("cmd".into()),
                        kind: SymbolKind::Function,
                        range: t.start..end,
                        name_range,
                        parent: None,
                    });
                }
            }
        }
        i += 1;
    }
    syms
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folding::folding;

    const SAMPLE: &str = include_str!("../tests/fixtures/highlight_sample.xidl");

    #[test]
    fn outline_lists_schemas_and_endpoints() {
        let syms = outline(SAMPLE);
        assert!(
            syms.iter()
                .any(|s| s.name == "text_decrypt_resp" && s.kind == SymbolKind::Struct)
        );
        assert!(
            syms.iter()
                .any(|s| s.name == "text_decrypt" && s.kind == SymbolKind::Function)
        );
        assert!(
            syms.iter()
                .any(|s| s.name == "endpoints" && s.kind == SymbolKind::Namespace)
        );
    }

    #[test]
    fn outline_handles_quoted_schema_and_nested_cmds() {
        let syms = outline(include_str!("../tests/fixtures/quoted_schema.xidl"));
        let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"test_push_order_resp"), "{names:?}");
        assert!(names.contains(&"version"));
        assert!(names.contains(&"root"));
        assert!(names.contains(&"bash"));
        assert!(names.contains(&"zsh"));
    }

    #[test]
    fn folds_braces() {
        let folds = folding(SAMPLE);
        assert!(!folds.is_empty());
        assert!(folds.iter().any(|f| f.start_line == 7 && f.end_line == 17));
    }

    #[test]
    fn outline_and_folding_on_empty_or_comment_only_text_is_empty() {
        assert!(outline(include_str!("../tests/fixtures/edge_comments_only.xidl")).is_empty());
        assert!(outline("").is_empty());
        assert!(folding(include_str!("../tests/fixtures/edge_comments_only.xidl")).is_empty());
    }
}
