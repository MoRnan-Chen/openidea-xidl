//! XIDL language support: lexer, syntax highlighting, outline, folding,
//! document indexing and include-path navigation.

use std::collections::HashSet;
use std::ops::Range as ByteRange;

use openidea_plugin::host;
use openidea_plugin::indexing::{Anchor, Document as IndexDocument, Edges};
use openidea_plugin::language_features::DocumentLink;
use openidea_plugin::providers::Document as ProviderDocument;
use openidea_plugin::syntax::{Fold, Highlight, Symbol, SymbolKind, Token};
use openidea_plugin::{Location, Position, Range, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokKind {
    Ident,
    Annotation,
    Str,
    Backtick,
    Number,
    Comment,
    Punct,
}

#[derive(Clone, Debug)]
pub struct RawTok {
    pub kind: TokKind,
    pub start: usize,
    pub end: usize,
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Classified {
    pub tok: RawTok,
    pub kind: Highlight,
}

const KEYWORDS: &[&str] = &[
    "version", "include", "schema", "endpoints", "cmd", "def", "middleware", "get", "post", "put",
    "delete", "patch", "options", "head", "trace", "connect",
];

const HTTP_VERBS: &[&str] = &[
    "get", "post", "put", "delete", "patch", "options", "head", "trace", "connect",
];

const BUILTINS: &[&str] = &[
    "string", "int", "int8", "int16", "int32", "int64", "uint", "uint8", "uint16", "uint32",
    "uint64", "uintptr", "float32", "float64", "bool", "byte", "rune", "datetime", "time", "any",
    "interface", "map", "error", "void", "nil", "object", "number", "decimal", "json",
    "rawmessage", "complex64", "complex128",
];

fn is_builtin(word: &str) -> bool {
    BUILTINS.contains(&word)
}

/// Tokenize XIDL source. Ranges are UTF-8 byte offsets into `text`.
pub fn lex(text: &str) -> Vec<RawTok> {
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
            toks.push(RawTok { kind: TokKind::Comment, start, end: i, line: start_line });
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
            toks.push(RawTok { kind: TokKind::Str, start, end, line: start_line });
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
            toks.push(RawTok { kind: TokKind::Backtick, start, end: i, line: start_line });
            continue;
        }
        if b == b'@' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(RawTok { kind: TokKind::Annotation, start, end: i, line: start_line });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            toks.push(RawTok { kind: TokKind::Ident, start, end: i, line: start_line });
            continue;
        }
        if b.is_ascii_digit() {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            toks.push(RawTok { kind: TokKind::Number, start, end: i, line: start_line });
            continue;
        }
        if b < 0x80 {
            toks.push(RawTok { kind: TokKind::Punct, start, end: i + 1, line: start_line });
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

pub fn text_of<'a>(text: &'a str, tok: &RawTok) -> &'a str {
    &text[tok.start..tok.end]
}

pub fn unquote(s: &str) -> &str {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

pub fn content_range(tok: &RawTok) -> ByteRange<usize> {
    match tok.kind {
        TokKind::Str | TokKind::Backtick if tok.end > tok.start + 1 => (tok.start + 1)..(tok.end - 1),
        _ => tok.start..tok.end,
    }
}

fn next_code(toks: &[RawTok], i: usize) -> Option<usize> {
    (i + 1..toks.len()).find(|&j| toks[j].kind != TokKind::Comment)
}

fn prev_code(toks: &[RawTok], i: usize) -> Option<usize> {
    (0..i).rev().find(|&j| toks[j].kind != TokKind::Comment)
}

fn collect_schema_names(text: &str, toks: &[RawTok]) -> HashSet<String> {
    let mut names = HashSet::new();
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident && text_of(text, &toks[i]) == "schema" {
            if let Some(j) = next_code(toks, i) {
                let nt = &toks[j];
                match nt.kind {
                    TokKind::Ident => {
                        names.insert(text_of(text, nt).to_string());
                    }
                    TokKind::Str => {
                        names.insert(unquote(text_of(text, nt)).to_string());
                    }
                    _ => {}
                }
            }
        }
    }
    names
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
/// [`lex`] (one entry per raw token, comments included).
pub fn classify(text: &str) -> Vec<Classified> {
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
            out.push(Classified { tok: tok.clone(), kind: Highlight::Comment });
            prev_end = tok.end;
            continue;
        }

        let ctx = *stack.last().unwrap_or(&Ctx::Top);
        let word = text_of(text, tok);
        let next = next_code(&toks, i);
        let next_word = next.map(|j| text_of(text, &toks[j]));
        let next2 = next.and_then(|j| next_code(&toks, j));
        let optional_colon = next_word == Some("?")
            && next2.map(|j| text_of(text, &toks[j]) == ":").unwrap_or(false);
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
                    if ctx == Ctx::Endpoints {
                        if let Ok(n) = word.parse::<u32>() {
                            if (100..=599).contains(&n)
                                && next.map(|j| toks[j].kind == TokKind::Ident).unwrap_or(false)
                            {
                                expect_type = true;
                                type_line = tok.line;
                            }
                        }
                    }
                }
            }
            TokKind::Punct => match word {
                "{" => {
                    let c = if in_path { Ctx::PathParam } else { brace_ctx(text, &toks, i) };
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
                    let popped = if stack.len() > 1 { stack.pop().unwrap_or(Ctx::Top) } else { Ctx::Top };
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
                } else if next_word == Some(":") || optional_colon {
                    kind = Highlight::Property;
                } else if ctx == Ctx::Def || (ctx == Ctx::Schema && next_word == Some("=")) {
                    kind = Highlight::Property;
                } else {
                    kind = Highlight::Variable;
                }
            }
        }

        out.push(Classified { tok: tok.clone(), kind });
        prev_end = tok.end;
    }
    out
}

pub fn highlights(text: &str) -> Vec<Token> {
    classify(text)
        .into_iter()
        .map(|c| Token { range: c.tok.start..c.tok.end, kind: c.kind })
        .collect()
}

pub fn folding(text: &str) -> Vec<Fold> {
    openidea_plugin::syntax::bracket_folds(text, b'{', b'}', &[])
}

fn matching_brace(text: &str, toks: &[RawTok], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for j in open..toks.len() {
        if toks[j].kind == TokKind::Punct {
            match text_of(text, &toks[j]) {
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

pub fn outline(text: &str) -> Vec<Symbol> {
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
                        if let Some(open) = next_code(&toks, j) {
                            if text_of(text, &toks[open]) == "{" {
                                if let Some(close) = matching_brace(text, &toks, open) {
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
                    }
                }
            } else if w == "endpoints" {
                if let Some(open) = next_code(&toks, i) {
                    if text_of(text, &toks[open]) == "{" {
                        if let Some(close) = matching_brace(text, &toks, open) {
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
                                {
                                    if let Some(s) = next_code(&toks, k) {
                                        if s < close && toks[s].kind == TokKind::Str {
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
                                    }
                                }
                                k += 1;
                            }
                            i = close + 1;
                            continue;
                        }
                    }
                }
            } else if w == "cmd" {
                if let Some(j) = next_code(&toks, i) {
                    let nt = &toks[j];
                    if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                        let name = if nt.kind == TokKind::Str {
                            unquote(text_of(text, nt)).to_string()
                        } else {
                            text_of(text, nt).to_string()
                        };
                        let name_range = content_range(nt);
                        let mut end = nt.end;
                        if let Some(open) = next_code(&toks, j) {
                            if text_of(text, &toks[open]) == "{" {
                                if let Some(close) = matching_brace(text, &toks, open) {
                                    end = toks[close].end;
                                }
                            }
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
        }
        i += 1;
    }
    syms
}

pub fn index_document(doc: &IndexDocument) -> Edges {
    let text = &doc.text;
    let toks = lex(text);
    let mut edges = Edges::default();
    let mut def_indices: HashSet<usize> = HashSet::new();
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident && text_of(text, &toks[i]) == "schema" {
            if let Some(j) = next_code(&toks, i) {
                let nt = &toks[j];
                if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                    let name = if nt.kind == TokKind::Str {
                        unquote(text_of(text, nt)).to_string()
                    } else {
                        text_of(text, nt).to_string()
                    };
                    let r = content_range(nt);
                    let range = Range::new(text::position(text, r.start), text::position(text, r.end));
                    edges.definitions.push(Anchor { key: format!("xidl#schema#{name}"), range });
                    def_indices.insert(j);
                }
            }
        }
    }
    let classified = classify(text);
    for (i, c) in classified.iter().enumerate() {
        if c.kind == Highlight::Type && !def_indices.contains(&i) {
            let word = text_of(text, &c.tok);
            if is_builtin(word) {
                continue;
            }
            let range = Range::new(text::position(text, c.tok.start), text::position(text, c.tok.end));
            edges.references.push(Anchor { key: format!("xidl#schema#{word}"), range });
        }
    }
    edges
}

/// String literals inside `include { ... }` blocks, with the byte range of
/// their contents (without the quotes).
pub fn include_strings(text: &str) -> Vec<(String, ByteRange<usize>)> {
    let toks = lex(text);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == TokKind::Ident && text_of(text, &toks[i]) == "include" {
            if let Some(open) = next_code(&toks, i) {
                if text_of(text, &toks[open]) == "{" {
                    let mut depth = 0i32;
                    let mut j = open;
                    while j < toks.len() {
                        if toks[j].kind == TokKind::Punct {
                            let w = text_of(text, &toks[j]);
                            if w == "{" {
                                depth += 1;
                            } else if w == "}" {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                        } else if toks[j].kind == TokKind::Str && depth == 1 {
                            let s = unquote(text_of(text, &toks[j])).to_string();
                            out.push((s, content_range(&toks[j])));
                        }
                        j += 1;
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Resolve an include path relative to the directory of `doc_path`.
pub fn resolve_include(doc_path: &str, include: &str) -> String {
    let last_sep = doc_path.rfind(['\\', '/']);
    let base = match last_sep {
        Some(k) => &doc_path[..k],
        None => "",
    };
    let sep = if doc_path.contains('\\') { '\\' } else { '/' };
    let leading = base.starts_with('/');
    let mut parts: Vec<&str> = base.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    for comp in include.split(['\\', '/']) {
        match comp {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join(&sep.to_string());
    if leading && !joined.starts_with('/') {
        format!("/{joined}")
    } else {
        joined
    }
}

pub fn definition_locations(doc: &ProviderDocument, at: Position) -> Vec<Location> {
    let Some(offset) = text::offset(&doc.text, at) else {
        return Vec::new();
    };
    for (inc, range) in include_strings(&doc.text) {
        if offset >= range.start && offset <= range.end {
            let target = resolve_include(&doc.path, &inc);
            if let Some(project) = host::project_of(&doc.path) {
                if project.exists(&target).unwrap_or(false) {
                    return vec![Location {
                        path: target,
                        range: Range::new(Position::new(0, 0), Position::new(0, 0)),
                    }];
                }
            }
        }
    }
    // Ctrl+click on a schema declaration name: return the declaration itself.
    // The editor treats a target that covers the caret as "this is the declaration"
    // and runs Find Usages, which lists every indexed reference (the document
    // indexer contributes references for the key `xidl#schema#<name>`).
    if let Some(range) = schema_definition_name_at(&doc.text, offset) {
        return vec![Location {
            path: doc.path.clone(),
            range: Range::new(
                text::position(&doc.text, range.start),
                text::position(&doc.text, range.end),
            ),
        }];
    }
    // Fallback for a reference the project index has not picked up yet: resolve a
    // user type name against a schema declaration in the same file.
    if let Some(range) = same_file_schema_reference_at(&doc.text, offset) {
        return vec![Location {
            path: doc.path.clone(),
            range: Range::new(
                text::position(&doc.text, range.start),
                text::position(&doc.text, range.end),
            ),
        }];
    }
    Vec::new()
}

/// Byte range of the name in `schema <name>` declarations when `offset` lies
/// inside it (quotes excluded for quoted names).
pub fn schema_definition_name_at(text: &str, offset: usize) -> Option<ByteRange<usize>> {
    let toks = lex(text);
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident && text_of(text, &toks[i]) == "schema" {
            if let Some(j) = next_code(&toks, i) {
                let nt = &toks[j];
                if matches!(nt.kind, TokKind::Ident | TokKind::Str) {
                    let r = content_range(nt);
                    if offset >= r.start && offset <= r.end {
                        return Some(r);
                    }
                }
            }
        }
    }
    None
}

/// For a user type reference in a field/parameter (classified as `Type` by the
/// lexer and name-matched to a `schema` declaration in the same file), the byte
/// range of that declaration's name.
pub fn same_file_schema_reference_at(text: &str, offset: usize) -> Option<ByteRange<usize>> {
    let toks = lex(text);
    let classified = classify(text);
    let mut at = None;
    for c in &classified {
        if offset >= c.tok.start && offset <= c.tok.end {
            at = Some(c);
            break;
        }
    }
    let c = at?;
    if c.kind != Highlight::Type || c.tok.kind != TokKind::Ident || schema_definition_name_at(text, offset).is_some() {
        return None;
    }
    let word = text_of(text, &c.tok);
    let mut def = None;
    for i in 0..toks.len() {
        if toks[i].kind == TokKind::Ident && text_of(text, &toks[i]) == "schema" {
            if let Some(j) = next_code(&toks, i) {
                let nt = &toks[j];
                let same = match nt.kind {
                    TokKind::Ident => text_of(text, nt) == word,
                    TokKind::Str => unquote(text_of(text, nt)) == word,
                    _ => false,
                };
                if same && nt.start != c.tok.start {
                    def = Some(content_range(nt));
                    break;
                }
            }
        }
    }
    def
}

pub fn document_links(doc: &ProviderDocument) -> Vec<DocumentLink> {
    let mut out = Vec::new();
    let Some(project) = host::project_of(&doc.path) else {
        return out;
    };
    for (inc, range) in include_strings(&doc.text) {
        let target = resolve_include(&doc.path, &inc);
        if project.exists(&target).unwrap_or(false) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;

    fn kind_at(text: &str, needle: &str) -> Option<Highlight> {
        let start = text.find(needle)?;
        classify(text)
            .into_iter()
            .find(|c| c.tok.start <= start && start < c.tok.end)
            .map(|c| c.kind)
    }

    const SAMPLE: &str = r#"version "2.0"
include {
  "common.xidl"
}
@server "public"
@middleware_replace_map {"auth:admin_auth" "cors:cors"}
@dir "admin/mask"
endpoints {
    @summary "解密密文"
    @name "text_decrypt"
    @tags {"后台/加密解密模块"}
    get /act/admin/secret_text/decrypt
    ?{
       text ?: string
    }
      200 text_decrypt_resp
    ;
}
schema text_decrypt_resp{
    result : string
}
"#;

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
        let toks = highlights(SAMPLE);
        let mut last = 0usize;
        for t in &toks {
            assert!(t.range.start >= last, "overlap at {:?}", t.range);
            assert!(t.range.start < t.range.end);
            assert!(t.range.end <= SAMPLE.len());
            last = t.range.end;
        }
    }

    #[test]
    fn indexes_schema_definitions_and_references() {
        let text = r#"schema foo {
    a: bar
}
schema bar {
    b: string
}
endpoints {
    get /x 200 foo;
}
"#;
        let doc = IndexDocument {
            path: "/project/x.xidl".into(),
            text: text.into(),
            symbols: vec![],
        };
        let edges = index_document(&doc);
        let defs: Vec<_> = edges.definitions.iter().map(|a| a.key.clone()).collect();
        assert!(defs.contains(&"xidl#schema#foo".to_string()));
        assert!(defs.contains(&"xidl#schema#bar".to_string()));
        let refs: Vec<_> = edges.references.iter().map(|a| a.key.clone()).collect();
        assert!(refs.contains(&"xidl#schema#bar".to_string()));
        assert!(refs.contains(&"xidl#schema#foo".to_string()));
        assert!(!refs.iter().any(|k| k == "xidl#schema#string"));
    }

    #[test]
    fn resolves_include_paths() {
        let text = "include {\n  \"common.xidl\"\n  \"db/op.xidl\"\n}\n";
        let incs = include_strings(text);
        assert_eq!(incs.len(), 2);
        assert_eq!(incs[0].0, "common.xidl");
        assert_eq!(incs[1].0, "db/op.xidl");
        assert_eq!(
            resolve_include(r"C:\code\go\workspace\src\act\spec\act.xidl", "db/op.xidl"),
            r"C:\code\go\workspace\src\act\spec\db\op.xidl"
        );
        assert_eq!(resolve_include("/a/b/c.xidl", "../d.xidl"), "/a/d.xidl");
    }

    #[test]
    fn definition_jumps_to_included_file() {
        let host = MockHost::install();
        host.set_project_root(Some("/project"));
        host.add_file("/project/act/spec/common.xidl", "version \"2.0\"\n");
        let text = "include {\n  \"common.xidl\"\n}\n";
        host.open_editor("/project/act/spec/act.xidl", "xidl", text, &[]);
        let doc = host.provider_document().unwrap();
        let offset = text.find("common.xidl").unwrap();
        let at = text::position(text, offset);
        let locs = definition_locations(&doc, at);
        assert_eq!(locs.len(), 1);
        assert_eq!(locs[0].path, "/project/act/spec/common.xidl");
    }

    #[test]
    fn definition_on_schema_name_returns_itself() {
        let host = MockHost::install();
        host.set_project_root(Some("/project"));
        let text = "schema foo {\n    a: string\n}\nendpoints {\n    post /x\n    . foo\n    204;\n}\n";
        host.open_editor("/project/x.xidl", "xidl", text, &[]);
        let doc = host.provider_document().unwrap();
        // click on the declaration name `foo` in `schema foo {`
        let at = text::position(text, text.find("schema foo").unwrap() + "schema ".len());
        let locs = definition_locations(&doc, at);
        assert_eq!(locs.len(), 1, "declaration name must resolve to itself so the editor shows usages");
        assert_eq!(locs[0].path, "/project/x.xidl");
        assert_eq!(locs[0].range.start.line, 0);
        assert_eq!(locs[0].range.start.character, 7);
        assert_eq!(locs[0].range.end.character, 10);
        // click on the reference `. foo` finds the same-file schema declaration
        let ref_at = text::position(text, text.rfind(". foo").unwrap() + 3);
        let ref_locs = definition_locations(&doc, ref_at);
        assert_eq!(ref_locs.len(), 1);
        assert_eq!(ref_locs[0].range.start.line, 0);
        assert_eq!(ref_locs[0].range.start.character, 7);
    }

    #[test]
    fn definition_on_activity_schema_definition_name() {
        let path = r"C:\code\go\workspace\src\tcg-server\spec\admin\activity.xidl";
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let host = MockHost::install();
        host.set_project_root(Some("C:/code/go/workspace/src/tcg-server"));
        host.open_editor("C:/code/go/workspace/src/tcg-server/spec/admin/activity.xidl", "xidl", &text, &[]);
        let doc = host.provider_document().unwrap();
        let name = "admin_activity_cancel_req";
        let def_off = text.find("schema admin_activity_cancel_req").unwrap() + "schema ".len() + 3;
        let def_at = text::position(&text, def_off);
        let locs = definition_locations(&doc, def_at);
        assert_eq!(locs.len(), 1, "schema declaration name should point at itself");
        assert_eq!(locs[0].range.start.line, 220);
        // the reference line `. admin_activity_cancel_req` resolves to the declaration line
        let ref_off = text.find(". admin_activity_cancel_req").unwrap() + 4;
        let ref_at = text::position(&text, ref_off);
        let ref_locs = definition_locations(&doc, ref_at);
        assert_eq!(ref_locs.len(), 1);
        assert_eq!(ref_locs[0].range.start.line, 220);
        // a word unrelated to any schema must not resolve
        let other_off = text.find("version").unwrap() + 2;
        let other_at = text::position(&text, other_off);
        assert!(definition_locations(&doc, other_at).is_empty());
        let _ = name;
    }

    #[test]
    fn outline_lists_schemas_and_endpoints() {
        let syms = outline(SAMPLE);
        assert!(syms.iter().any(|s| s.name == "text_decrypt_resp" && s.kind == SymbolKind::Struct));
        assert!(syms.iter().any(|s| s.name == "text_decrypt" && s.kind == SymbolKind::Function));
        assert!(syms.iter().any(|s| s.name == "endpoints" && s.kind == SymbolKind::Namespace));
    }

    #[test]
    fn folds_braces() {
        let folds = folding(SAMPLE);
        assert!(!folds.is_empty());
        assert!(folds.iter().any(|f| f.start_line == 7 && f.end_line == 17));
    }

    #[test]
    fn corpus_audit() {
        let root = std::path::Path::new(r"C:\code\go\workspace\src");
        if !root.exists() {
            return;
        }
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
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
        let mut files = Vec::new();
        walk(root, &mut files);
        assert!(files.len() > 400, "expected corpus, found {}", files.len());
        let mut total_defs = 0usize;
        let mut total_refs = 0usize;
        let mut total_incs = 0usize;
        for p in &files {
            let text = std::fs::read_to_string(p).unwrap_or_default();
            let toks = highlights(&text);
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
            let doc = IndexDocument {
                path: p.to_string_lossy().to_string(),
                text: text.clone(),
                symbols: vec![],
            };
            let edges = index_document(&doc);
            total_defs += edges.definitions.len();
            total_refs += edges.references.len();
            total_incs += include_strings(&text).len();
            let _ = outline(&text);
            let _ = folding(&text);
        }
        eprintln!(
            "corpus: {} files, {} defs, {} refs, {} includes",
            files.len(),
            total_defs,
            total_refs,
            total_incs
        );
        assert!(total_defs > 2000);
        assert!(total_refs > 2000);
        assert!(total_incs > 400);
    }

    #[test]
    fn real_act_spec_end_to_end() {
        let spec = std::path::Path::new(r"C:\code\go\workspace\src\act\spec");
        let act_path = spec.join("act.xidl");
        if !act_path.exists() {
            return;
        }
        let text = std::fs::read_to_string(&act_path).unwrap();
        let includes = include_strings(&text);
        assert!(includes.len() > 20, "act.xidl includes: {}", includes.len());
        for (inc, _) in &includes {
            let target = resolve_include(r"C:\code\go\workspace\src\act\spec\act.xidl", inc);
            assert!(
                std::path::Path::new(&target).exists(),
                "missing include target {inc} -> {target}"
            );
        }

        // definition + document links on the real include list through the SDK's mock host
        let host = MockHost::install();
        host.set_project_root(Some("/project/act/spec"));
        for (inc, _) in &includes {
            let p = format!("/project/act/spec/{}", inc.replace('\\', "/"));
            host.add_file(&p, "version \"2.0\"\n");
        }
        host.open_editor("/project/act/spec/act.xidl", "xidl", &text, &[]);
        let doc = host.provider_document().unwrap();
        let offset = text.find("db/op.xidl").unwrap();
        let at = text::position(&text, offset);
        let locs = definition_locations(&doc, at);
        assert_eq!(locs.len(), 1);
        assert!(locs[0].path.ends_with("db/op.xidl"), "{}", locs[0].path);
        let links = document_links(&doc);
        assert_eq!(links.len(), includes.len());

        // a real admin file: outline, syntax and index
        let mask = std::fs::read_to_string(spec.join("admin").join("mask.xidl")).unwrap();
        let syms = outline(&mask);
        let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"text_decrypt"));
        assert!(names.contains(&"text_decrypt_resp"));
        assert_eq!(kind_at(&mask, "/act/admin/secret_text/decrypt"), Some(Highlight::StringSpecial));
        assert_eq!(kind_at(&mask, "result"), Some(Highlight::Property));
        let doc = IndexDocument {
            path: r"C:\code\go\workspace\src\act\spec\admin\mask.xidl".into(),
            text: mask.clone(),
            symbols: vec![],
        };
        let edges = index_document(&doc);
        let defs: Vec<String> = edges.definitions.iter().map(|a| a.key.clone()).collect();
        assert!(defs.contains(&"xidl#schema#mask_field".to_string()));
        let refs: Vec<String> = edges.references.iter().map(|a| a.key.clone()).collect();
        assert!(refs.contains(&"xidl#schema#text_decrypt_resp".to_string()));
    }
}
