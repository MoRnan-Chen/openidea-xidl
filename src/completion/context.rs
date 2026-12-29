//! Caret-context classification for completion.
//!
//! A single forward scan over the text up to the caret (lexer-like, but tolerant
//! of incomplete input such as an unclosed string or a half-typed `@de`) works
//! out which construct the caret is in and the byte ranges a completion item
//! must replace. No host calls, no full parser.

use std::ops::Range as ByteRange;

/// Where the caret sits and what should be completed there.
pub(crate) enum Site<'a> {
    /// Nothing to complete (comments, string literals with no completion,
    /// numbers, backtick literals, …).
    None,
    /// `@` followed by an optional annotation name prefix. `replace` covers the
    /// identifier prefix after `@` but never the `@` itself.
    Annotation {
        prefix: &'a str,
        replace: ByteRange<usize>,
    },
    /// An XIDL keyword or HTTP verb at a statement boundary.
    Keyword {
        prefix: &'a str,
        replace: ByteRange<usize>,
        scope: KeywordScope,
    },
    /// A built-in type in a type position (`: T`, `. T`, `200 T`, `[]T`).
    Type {
        prefix: &'a str,
        replace: ByteRange<usize>,
    },
    /// Inside an `include { "…" }` string. `content` is the range between the
    /// quotes (or up to the end of the line when unclosed); `typed` is the part
    /// before the caret.
    IncludePath {
        typed: &'a str,
        content: ByteRange<usize>,
        closed: bool,
    },
    /// Inside an `@middlewares { "…" }` string (or the bare argument string).
    MiddlewareList {
        typed: &'a str,
        replace: ByteRange<usize>,
    },
    /// Inside an `@middleware_replace_map { "slot:name" }` string. With a colon
    /// before the caret, `replace` covers only the value part after the last
    /// colon; without one, it covers the whole string content (slot position).
    MiddlewareReplace {
        typed: &'a str,
        replace: ByteRange<usize>,
        has_colon: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeywordScope {
    /// Top level: every declaration keyword and HTTP verbs.
    Top,
    /// Inside an `endpoints { … }` block: HTTP verbs only.
    Endpoints,
}

#[derive(Clone, PartialEq, Eq)]
enum Block {
    Top,
    Include,
    Endpoints,
    Schema,
    Query,
    Def,
    Cmd,
    Other,
    Annotation(String),
}

#[derive(Clone)]
enum PrevKind<'a> {
    Ident(&'a str),
    Annotation(&'a str),
    Str,
    Backtick,
    Number(u32),
    Punct(char),
}

#[derive(Clone)]
struct PrevTok<'a> {
    kind: PrevKind<'a>,
    end: usize,
}

impl<'a> PrevTok<'a> {
    fn new(kind: PrevKind<'a>, end: usize) -> Self {
        Self { kind, end }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StringOwner {
    Include,
    MiddlewareList,
    ReplaceMap,
    Other,
}

fn annotation_owner(name: &str) -> StringOwner {
    match name {
        "middlewares" => StringOwner::MiddlewareList,
        "middleware_replace_map" => StringOwner::ReplaceMap,
        _ => StringOwner::Other,
    }
}

fn set_prev<'a>(prev2: &mut Option<PrevTok<'a>>, prev: &mut Option<PrevTok<'a>>, tok: PrevTok<'a>) {
    *prev2 = prev.take();
    *prev = Some(tok);
}

/// Classify the caret at byte `offset` of `text`.
pub(crate) fn context_at(text: &str, offset: usize) -> Site<'_> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    // Clamp to a char boundary so every slice below is valid even if a caller
    // passes an offset that is not on a boundary.
    let mut offset = offset.min(len);
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }

    let mut blocks: Vec<Block> = vec![Block::Top];
    let mut prev: Option<PrevTok<'_>> = None;
    let mut prev2: Option<PrevTok<'_>> = None;

    let mut i = 0usize;
    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if i >= offset {
            break;
        }
        // `//` line comment: everything to the end of the line.
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let mut j = i;
            while j < len && bytes[j] != b'\n' {
                j += 1;
            }
            if offset <= j {
                return Site::None;
            }
            i = j;
            continue;
        }
        // Double-quoted string, possibly unclosed. An unclosed string is treated
        // as ending at the end of its line so a missing quote cannot swallow the
        // rest of the document into a replacement range.
        if b == b'"' {
            let (close, closed, next) = scan_string(bytes, i);
            if offset < next || (!closed && offset <= close) {
                let content = (i + 1)..close.min(len);
                return string_site(text, &blocks, prev.as_ref(), content, offset, closed);
            }
            set_prev(&mut prev2, &mut prev, PrevTok::new(PrevKind::Str, next));
            i = next.max(i + 1);
            continue;
        }
        // Backtick literal: no completion inside.
        if b == b'`' {
            let mut j = i + 1;
            while j < len && bytes[j] != b'`' {
                j += 1;
            }
            let closed = j < len;
            let next = if closed { j + 1 } else { len };
            if !closed || offset < next {
                return Site::None;
            }
            set_prev(
                &mut prev2,
                &mut prev,
                PrevTok::new(PrevKind::Backtick, next),
            );
            i = next;
            continue;
        }
        // `@name` annotation token (possibly only `@` so far).
        if b == b'@' {
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if offset <= j {
                return Site::Annotation {
                    prefix: &text[i + 1..offset],
                    replace: (i + 1)..j,
                };
            }
            set_prev(
                &mut prev2,
                &mut prev,
                PrevTok::new(PrevKind::Annotation(&text[i + 1..j]), j),
            );
            i = j;
            continue;
        }
        // Identifier: may be the word being typed.
        if b.is_ascii_alphabetic() || b == b'_' {
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if offset <= j {
                return code_site(text, &blocks, prev.as_ref(), &text[i..offset], i..j, i);
            }
            set_prev(
                &mut prev2,
                &mut prev,
                PrevTok::new(PrevKind::Ident(&text[i..j]), j),
            );
            i = j;
            continue;
        }
        // Number literal: no completion inside.
        if b.is_ascii_digit() {
            let mut j = i + 1;
            while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if offset <= j {
                return Site::None;
            }
            let number = text[i..j].parse::<u32>().unwrap_or(0);
            set_prev(
                &mut prev2,
                &mut prev,
                PrevTok::new(PrevKind::Number(number), j),
            );
            i = j;
            continue;
        }
        // ASCII punctuation (all XIDL structural tokens).
        if b < 0x80 {
            let ch = b as char;
            let j = i + 1;
            match ch {
                '{' => {
                    let block = brace_block(prev.as_ref(), prev2.as_ref());
                    blocks.push(block);
                }
                '}' if blocks.len() > 1 => {
                    blocks.pop();
                }
                _ => {}
            }
            set_prev(&mut prev2, &mut prev, PrevTok::new(PrevKind::Punct(ch), j));
            i = j;
            continue;
        }
        // Other Unicode characters (not identifiers in XIDL) are skipped as text.
        let mut j = i + 1;
        while j < len && (bytes[j] & 0xC0) == 0x80 {
            j += 1;
        }
        i = j;
    }

    // The caret is in whitespace or at a token boundary: empty word prefix.
    code_site(text, &blocks, prev.as_ref(), "", offset..offset, offset)
}

/// Scan a double-quoted string starting at `start` (the opening quote).
/// Returns `(close, closed, next)`: `close` is the byte offset where the content
/// ends (the closing quote, or the end of the line / EOF when unclosed); `next`
/// is where scanning resumes after the literal.
fn scan_string(bytes: &[u8], start: usize) -> (usize, bool, usize) {
    let len = bytes.len();
    let mut j = start + 1;
    while j < len {
        match bytes[j] {
            b'\\' => j += 2,
            b'"' => return (j, true, j + 1),
            b'\n' => return (j, false, j),
            _ => j += 1,
        }
    }
    (len, false, len)
}

fn brace_block(prev: Option<&PrevTok<'_>>, prev2: Option<&PrevTok<'_>>) -> Block {
    match prev.map(|p| &p.kind) {
        Some(PrevKind::Ident("include")) => Block::Include,
        Some(PrevKind::Ident("endpoints")) => Block::Endpoints,
        Some(PrevKind::Ident("def")) => Block::Def,
        Some(PrevKind::Punct('?')) => Block::Query,
        Some(PrevKind::Annotation(name)) => Block::Annotation((*name).to_string()),
        Some(PrevKind::Ident(_)) | Some(PrevKind::Str) | Some(PrevKind::Backtick) => {
            match prev2.map(|p| &p.kind) {
                Some(PrevKind::Ident("schema")) => Block::Schema,
                Some(PrevKind::Ident("cmd")) => Block::Cmd,
                _ => Block::Other,
            }
        }
        _ => Block::Other,
    }
}

fn string_site<'a>(
    text: &'a str,
    blocks: &[Block],
    prev: Option<&PrevTok<'a>>,
    content: ByteRange<usize>,
    offset: usize,
    closed: bool,
) -> Site<'a> {
    let owner = match blocks.last() {
        Some(Block::Include) => StringOwner::Include,
        Some(Block::Annotation(name)) => annotation_owner(name),
        _ => match prev.map(|p| &p.kind) {
            Some(PrevKind::Annotation(name)) => annotation_owner(name),
            _ => StringOwner::Other,
        },
    };
    match owner {
        StringOwner::Include => Site::IncludePath {
            typed: &text[content.start..offset.min(content.end)],
            content,
            closed,
        },
        StringOwner::MiddlewareList => Site::MiddlewareList {
            typed: &text[content.start..offset.min(content.end)],
            replace: content,
        },
        StringOwner::ReplaceMap => match text[content.start..offset.min(content.end)].rfind(':') {
            Some(rel) => {
                let colon = content.start + rel;
                Site::MiddlewareReplace {
                    typed: &text[colon + 1..offset.min(content.end)],
                    replace: (colon + 1)..content.end,
                    has_colon: true,
                }
            }
            None => Site::MiddlewareReplace {
                typed: &text[content.start..offset.min(content.end)],
                replace: content,
                has_colon: false,
            },
        },
        StringOwner::Other => Site::None,
    }
}

fn code_site<'a>(
    text: &'a str,
    blocks: &[Block],
    prev: Option<&PrevTok<'a>>,
    prefix: &'a str,
    replace: ByteRange<usize>,
    word_start: usize,
) -> Site<'a> {
    let block = blocks.last().unwrap_or(&Block::Top);
    // A type position wins over keyword suggestions (e.g. a type typed after
    // `field:`); built-in types are only offered where a type fits.
    if is_type_context(block, prev, word_start) {
        return Site::Type { prefix, replace };
    }
    let scope = match block {
        Block::Top => Some(KeywordScope::Top),
        Block::Endpoints => Some(KeywordScope::Endpoints),
        _ => None,
    };
    if let Some(scope) = scope
        && at_boundary(text, word_start, prev)
    {
        return Site::Keyword {
            prefix,
            replace,
            scope,
        };
    }
    Site::None
}

fn is_type_context(block: &Block, prev: Option<&PrevTok<'_>>, word_start: usize) -> bool {
    if matches!(block, Block::Include | Block::Annotation(_)) {
        return false;
    }
    match prev.map(|p| &p.kind) {
        Some(PrevKind::Punct(':')) => true,
        Some(PrevKind::Punct('.')) => matches!(block, Block::Endpoints | Block::Top),
        Some(PrevKind::Punct(']')) => prev.is_some_and(|p| p.end == word_start),
        Some(PrevKind::Number(n)) => {
            (200..=599).contains(n) && matches!(block, Block::Endpoints | Block::Top)
        }
        _ => false,
    }
}

fn at_boundary(text: &str, word_start: usize, prev: Option<&PrevTok<'_>>) -> bool {
    let line_start = text[..word_start].rfind('\n').map_or(0, |i| i + 1);
    if text[line_start..word_start]
        .chars()
        .all(|c| c == ' ' || c == '\t' || c == '\r')
    {
        return true;
    }
    matches!(
        prev.map(|p| &p.kind),
        Some(PrevKind::Punct('{') | PrevKind::Punct('}') | PrevKind::Punct(';'))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at<'a>(text: &'a str, needle: &str, extra: usize) -> Site<'a> {
        let offset = text.find(needle).expect("needle") + extra;
        context_at(text, offset)
    }

    fn is_none(site: &Site<'_>) -> bool {
        matches!(site, Site::None)
    }

    #[test]
    fn annotation_prefix_is_after_the_at_sign() {
        let text = "schema foo {\n  @de\n}\n";
        let Site::Annotation { prefix, replace } = at(text, "@de", 3) else {
            panic!("expected annotation site");
        };
        assert_eq!(prefix, "de");
        assert_eq!(&text[replace.clone()], "de");
        // Right after `@` there is no prefix yet.
        let Site::Annotation { prefix, replace } = at(text, "@de", 1) else {
            panic!("expected annotation site");
        };
        assert_eq!(prefix, "");
        assert_eq!(&text[replace], "de");
        // In the middle of a typed annotation name the whole word is replaced.
        let Site::Annotation { prefix, replace } = at(text, "@de", 1) else {
            panic!("expected annotation site");
        };
        assert_eq!(prefix, "");
        assert_eq!(&text[replace], "de");
    }

    #[test]
    fn annotations_are_not_completed_in_comments_or_strings() {
        assert!(is_none(&at("// @de\n", "@de", 3)));
        assert!(is_none(&at("\"@de\"\n", "@de", 3)));
        assert!(is_none(&at("x: \"abc @de\"\n", "@de", 3)));
    }

    #[test]
    fn include_strings_are_classified_with_content_range_and_prefix() {
        let text = "include {\n  \"shar\"\n}\n";
        let Site::IncludePath {
            typed,
            content,
            closed,
        } = at(text, "shar", 4)
        else {
            panic!("expected include site");
        };
        assert_eq!(typed, "shar");
        assert_eq!(&text[content], "shar");
        assert!(closed);
        // Between the auto-inserted empty quotes.
        let text = "include {\n  \"\"\n}\n";
        let Site::IncludePath {
            typed,
            content,
            closed,
        } = at(text, "\"\"", 1)
        else {
            panic!("expected include site");
        };
        assert_eq!(typed, "");
        assert_eq!(&text[content], "");
        assert!(closed);
        // Unclosed string: content runs to the end of the line.
        let text = "include {\n  \"shar";
        let Site::IncludePath {
            typed,
            content,
            closed,
        } = at(text, "shar", 4)
        else {
            panic!("expected include site");
        };
        assert_eq!(typed, "shar");
        assert_eq!(&text[content.clone()], "shar");
        assert!(!closed);
        assert_eq!(content.end, text.len());
    }

    #[test]
    fn strings_outside_include_are_not_path_sites() {
        assert!(is_none(&at("schema foo {\n  \"abc\"\n}\n", "abc", 2)));
        assert!(is_none(&at("@desc \"abc\"\n", "abc", 2)));
        assert!(is_none(&at("version \"2.0\"\n", "2.0", 1)));
    }

    #[test]
    fn include_blocks_nested_in_other_blocks_and_comments() {
        let text = "// include \"ignored.xidl\"\ninclude { // c\n \"a.xidl\"\n}\n";
        let Site::IncludePath { typed, .. } = at(text, "a.xidl", 1) else {
            panic!("expected include site");
        };
        assert_eq!(typed, "a");
        assert!(is_none(&at(text, "ignored.xidl", 1)));
    }

    #[test]
    fn middleware_value_contexts_are_recognized() {
        let text = "@middlewares {\"si\"}\n";
        let Site::MiddlewareList { typed, replace } = at(text, "si", 2) else {
            panic!("expected middleware list");
        };
        assert_eq!(typed, "si");
        assert_eq!(&text[replace], "si");

        let text = "@middleware_replace_map {\"auth:admin\"}\n";
        let Site::MiddlewareReplace {
            typed,
            replace,
            has_colon,
        } = at(text, "admin", 5)
        else {
            panic!("expected replace map");
        };
        assert!(has_colon);
        assert_eq!(typed, "admin");
        assert_eq!(&text[replace], "admin");

        let text = "@middleware_replace_map {\"auth\"}\n";
        let Site::MiddlewareReplace {
            typed, has_colon, ..
        } = at(text, "auth", 2)
        else {
            panic!("expected replace map");
        };
        assert!(!has_colon);
        assert_eq!(typed, "au");
    }

    #[test]
    fn keywords_are_offered_at_statement_boundaries_only() {
        let text = "version \"2.0\"\nschema foo {\n}\n";
        let Site::Keyword {
            prefix,
            replace,
            scope,
        } = at(text, "schema", 3)
        else {
            panic!("expected keyword site");
        };
        assert_eq!(prefix, "sch");
        assert_eq!(&text[replace], "schema");
        assert_eq!(scope, KeywordScope::Top);

        // After `version "2.0"` on the same line a word is not at a statement boundary.
        let text = "version \"2.0\" x\n";
        assert!(is_none(&at(text, "x", 1)));

        // Inside endpoints only verbs; inside schema no keywords.
        let text = "endpoints {\n  po\n}\n";
        let po = text.find("\n  po").unwrap() + 5;
        let Site::Keyword { prefix, scope, .. } = context_at(text, po) else {
            panic!("expected keyword site");
        };
        assert_eq!(prefix, "po");
        assert_eq!(scope, KeywordScope::Endpoints);
        let text = "schema foo {\n  sch\n}\n";
        let sch = text.find("\n  sch").unwrap() + 4;
        assert!(is_none(&context_at(text, sch)));
    }

    #[test]
    fn type_positions_offer_builtin_types() {
        let text = "schema foo {\n  a: str\n}\n";
        let Site::Type { prefix, replace } = at(text, "str", 3) else {
            panic!("expected type site");
        };
        assert_eq!(prefix, "str");
        assert_eq!(&text[replace], "str");

        let text = "schema foo {\n  a?: str\n}\n";
        let Site::Type { prefix, .. } = at(text, "str", 2) else {
            panic!("expected optional field type site");
        };
        assert_eq!(prefix, "st");

        let text = "endpoints {\n  get /x\n  200 res\n  ;\n}\n";
        let Site::Type { prefix, .. } = at(text, "res", 3) else {
            panic!("expected response type site");
        };
        assert_eq!(prefix, "res");

        let text = "schema foo {\n  list: []us\n}\n";
        let Site::Type { prefix, .. } = at(text, "us", 2) else {
            panic!("expected slice element type site");
        };
        assert_eq!(prefix, "us");

        // Inside a comment or a string a type word is not a type site.
        assert!(is_none(&at("schema foo {\n  a: \"str\"\n}\n", "str", 3)));
        assert!(is_none(&at("schema foo {\n  // a: str\n}\n", "str", 3)));
    }

    #[test]
    fn no_completion_in_numbers_and_backticks() {
        assert!(is_none(&at("schema foo {\n  a: int64[100]\n}\n", "100", 2)));
        assert!(is_none(&at("get /`tcg`\n", "tcg", 1)));
    }

    #[test]
    fn empty_word_at_line_start_is_a_keyword_site() {
        let text = "version \"2.0\"\n \n";
        let offset = text.rfind(" \n").unwrap() + 1;
        let Site::Keyword { prefix, scope, .. } = context_at(text, offset) else {
            panic!("expected keyword site at empty line");
        };
        assert_eq!(prefix, "");
        assert_eq!(scope, KeywordScope::Top);
    }

    #[test]
    fn unclosed_structures_do_not_panic() {
        for text in [
            "",
            "schema foo {",
            "include { \"abc",
            "@middlewares {\"",
            "schema foo {\n  a:",
            "get /x\n  200",
            "endpoints {",
            "cmd root {",
            "def {",
            "?{",
            "include {\n  \"shar\n}\n",
        ] {
            for offset in 0..=text.len() {
                if text.is_char_boundary(offset) {
                    let _ = context_at(text, offset);
                }
            }
        }
    }
}
