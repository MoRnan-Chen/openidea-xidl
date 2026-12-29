//! Lexer for XIDL source: token kinds, raw tokens, keyword tables and [`lex`].
//!
//! All token ranges are UTF-8 byte offsets into the input text; `line` is the
//! zero-based line where the token starts. Tokens never overlap and always lie
//! inside the input.

/// Kind of a raw token produced by [`lex`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokKind {
    Ident,
    Annotation,
    Str,
    Backtick,
    Number,
    Comment,
    Punct,
}

/// One raw token with its byte range and starting line.
#[derive(Clone, Debug)]
pub(crate) struct RawTok {
    pub kind: TokKind,
    pub start: usize,
    pub end: usize,
    pub line: u32,
}

/// Words that are keywords in XIDL (including HTTP verbs used in `endpoints`).
pub(crate) const KEYWORDS: &[&str] = &[
    "version",
    "include",
    "schema",
    "endpoints",
    "cmd",
    "def",
    "middleware",
    "get",
    "post",
    "put",
    "delete",
    "patch",
    "options",
    "head",
    "trace",
    "connect",
];

/// HTTP verbs that start an endpoint route in `endpoints { ... }`.
pub(crate) const HTTP_VERBS: &[&str] = &[
    "get", "post", "put", "delete", "patch", "options", "head", "trace", "connect",
];

/// Built-in scalar/aggregate type names; references to these never become schema links.
pub(crate) const BUILTINS: &[&str] = &[
    "string",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
    "float32",
    "float64",
    "bool",
    "byte",
    "rune",
    "datetime",
    "time",
    "any",
    "interface",
    "map",
    "error",
    "void",
    "nil",
    "object",
    "number",
    "decimal",
    "json",
    "rawmessage",
    "complex64",
    "complex128",
];

pub(crate) fn is_builtin(word: &str) -> bool {
    BUILTINS.contains(&word)
}

/// Tokenize XIDL source. Ranges are UTF-8 byte offsets into `text`.
pub(crate) fn lex(text: &str) -> Vec<RawTok> {
    let bytes = text.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0usize;
    let mut line = 0u32;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let start_line = line;
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            toks.push(RawTok {
                kind: TokKind::Comment,
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        if b == b'"' {
            i += 1;
            while i < bytes.len() {
                let c = bytes[i];
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == b'"' {
                    i += 1;
                    break;
                }
                if c == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            let end = i.min(bytes.len());
            toks.push(RawTok {
                kind: TokKind::Str,
                start,
                end,
                line: start_line,
            });
            continue;
        }
        if b == b'`' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'`' {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            toks.push(RawTok {
                kind: TokKind::Backtick,
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        if b == b'@' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(RawTok {
                kind: TokKind::Annotation,
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(RawTok {
                kind: TokKind::Ident,
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        if b.is_ascii_digit() {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            toks.push(RawTok {
                kind: TokKind::Number,
                start,
                end: i,
                line: start_line,
            });
            continue;
        }
        if b < 0x80 {
            toks.push(RawTok {
                kind: TokKind::Punct,
                start,
                end: i + 1,
                line: start_line,
            });
            i += 1;
        } else {
            i += 1;
            while i < bytes.len() && (bytes[i] & 0xC0) == 0x80 {
                i += 1;
            }
        }
    }
    toks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::text_of;

    #[test]
    fn lexes_keywords_strings_backticks_and_comments() {
        let text = "version \"2.0\"\n// note\nschema `url`: string\n@desc \"x\"\n";
        let toks = lex(text);
        let kinds: Vec<TokKind> = toks.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokKind::Ident,      // version
                TokKind::Str,        // "2.0"
                TokKind::Comment,    // // note
                TokKind::Ident,      // schema
                TokKind::Backtick,   // `url`
                TokKind::Punct,      // :
                TokKind::Ident,      // string
                TokKind::Annotation, // @desc
                TokKind::Str,        // "x"
            ]
        );
        assert_eq!(text_of(text, &toks[4]), "`url`");
        assert_eq!(toks[0].line, 0);
        assert_eq!(toks[2].line, 1);
    }

    #[test]
    fn lex_ranges_are_inside_text_and_do_not_overlap() {
        let text = include_str!("../tests/fixtures/highlight_sample.xidl");
        let toks = lex(text);
        assert!(!toks.is_empty());
        let mut last = 0usize;
        for t in &toks {
            assert!(t.start >= last, "overlap at {t:?}");
            assert!(t.start < t.end);
            assert!(t.end <= text.len());
            last = t.end;
        }
    }
}
