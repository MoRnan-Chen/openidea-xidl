# Architecture

This document describes the internal structure of the XIDL Support plugin
(`openidea-xidl`). The plugin is a single Rust crate compiled to one
`wasm32-wasip2` component and loaded by the OpenIDEA plugin host. It asks for
exactly one capability: `project.read`.

## Layering

```
                     ┌──────────────────────────────────────────────┐
 OpenIDEA host ──►   │ src/lib.rs: XidlPlugin (trait forwarding)     │
                     └───┬───────────────┬───────────────┬──────────┘
                         │syntax         │documentIndexer │definition/document-links
                         ▼               ▼               ▼
                    highlight.rs      index.rs       navigation.rs / links.rs
                    lexer.rs ─►       lexer+highlight   include.rs + project_files
                    outline.rs        + schema.rs       + schema.rs + lexer
                    folding.rs
```

Dependency rules (one direction only; enforced by review):

| Layer | Modules | May depend on | Must not depend on |
| --- | --- | --- | --- |
| helpers | `text`, `lexer` | std only (`text` uses `lexer` token types) | any other crate module, `openidea_plugin` types except `syntax::Highlight`/`Token` |
| language logic | `schema`, `highlight`, `outline`, `folding`, `index`, `include` | `lexer`, `text`, `schema`, SDK data types | `lib`, `navigation`, `links`, `project_files`, `openidea_plugin::host` |
| navigation | `navigation`, `links` | `include`, `schema`, `highlight`, `lexer`, `text`, `project_files`, SDK types | `lib`, `index`, `openidea_plugin::host` directly |
| host port | `project_files` | `openidea_plugin::host` | all other crate modules |
| integration | `lib` | all modules + SDK traits | — |

No module forms a cycle. `project_files` is the **only** place that calls
`openidea_plugin::host` (`host::project_of(...).exists(...)`); every other
module either is a pure function over text/tokens or receives a
`&dyn ProjectFiles` port. This keeps navigation and links testable without a
running IDE (see `src/navigation.rs` / `src/links.rs` tests with in-memory
`NoFiles` / `FixedFiles` substitutes).

## Modules

| Module | Responsibility | Key entry points |
| --- | --- | --- |
| `lexer` | Tokenize XIDL: comments, strings, backtick literals, annotations, identifiers, numbers, punctuation, UTF-8 bytes. Keyword/verb/builtin tables live here. | `lex`, `RawTok`, `TokKind`, `KEYWORDS`, `HTTP_VERBS`, `BUILTINS`, `is_builtin` |
| `text` | Token text helpers: slicing, unquote, content range (inside quotes/backticks), previous/next non-comment token. | `text_of`, `unquote`, `content_range`, `next_code`, `prev_code` |
| `schema` | Collect schema declaration names and build the shared navigation key. | `SCHEMA_KEY_PREFIX`, `schema_key`, `collect_schema_names` |
| `highlight` | One-pass context-aware classification (`Ctx` stack: schema/endpoints/query/path params/def/cmd/include/annotation value) and highlight tokens. | `classify`, `highlights`, `Classified` |
| `outline` | Structure outline: `schema` blocks, `cmd` declarations, `endpoints` blocks with `@name` endpoints and parent links. | `outline`, `matching_brace` |
| `folding` | `{ ... }` folds via SDK `bracket_folds`. | `folding` |
| `index` | Document indexer edges: `definitions` and `references` anchors (UTF-16 line/column). References are non-builtin `Highlight::Type` tokens; the declaration index itself is excluded. | `index_document` |
| `include` | Parse `include { "…" }` string literals and normalize relative paths (`\`/`/`, `.`, `..`). | `include_strings`, `resolve_include` |
| `project_files` | Host port for project-scoped existence checks. | `trait ProjectFiles`, `HostProjectFiles` |
| `navigation` | Definition target decisions: include target (if exists) → schema declaration name itself (editor then offers Find Usages) → same-file type reference fallback. | `definition_locations`, `definition_locations_with`, `schema_definition_name_at`, `same_file_schema_reference_at` |
| `links` | `document-links`: `include` targets that exist in the open project become clickable links. | `document_links`, `document_links_with` |
| `lib` | Plugin type + OpenIDEA traits + `register_plugin!(XidlPlugin, syntax, providers, indexing, language_features)`. | `XidlPlugin` |

## Data flow (unchanged from 0.1.x)

- **`syntax-provider`** (`highlights`, `outline`, `folding`): host passes the whole
  document text; all returned ranges are **UTF-8 byte offsets** into `text`
  (`std::ops::Range<usize>`); lines are 0-based. Tokens must not overlap and
  must stay inside the text (the host drops invalid/overlapping ones).
- **`documentIndexers`** (`index_document`): returns `Edges` whose `Anchor` keys
  are `xidl#schema#<name>` and whose ranges are **UTF-16 line/column**
  (`Position`/`Range`), built with `openidea_plugin::text::position`. The same
  key format is shared by declaration self-targeting and reference lookup:
  - definition anchor covers the schema name inside `schema <name>` (quotes
    excluded for quoted names);
  - reference anchors cover each user type token classified as `Highlight::Type`
    and not a builtin.
- **`providers#definition`** (`definition_locations`): receives a document plus
  a UTF-16 `Position`; returns `Location`s. Order:
  1. offset inside an `include` string content range → the resolved target file
     (only when it exists in the project via the `ProjectFiles` port);
  2. offset on a `schema` declaration name → the same range in the same file
     (the editor's "self-target" rule then invokes Find Usages, listing indexed
     references);
  3. offset on a same-file user type reference → matching `schema` declaration
     (fallback while the project index is not ready);
  4. otherwise empty.
- **`language-features#document-links`** (`document_links`): every `include`
  string whose resolved target exists becomes `DocumentLink { range, target }`.

## Coordinate and key contracts (ADR 0003)

1. **Byte vs UTF-16**: syntax tokens/folds and the indexer's internal scanning
   use UTF-8 byte offsets; anything returned as `Location`/`Anchor`/`DocumentLink`
   ranges or accepted as a `Position` uses 0-based lines and **UTF-16 columns**
   (`text::position` / `text::offset`).
2. **Schema key**: always `SCHEMA_KEY_PREFIX` (`"xidl#schema#"`) + the unquoted
   schema name. Defined in `src/schema.rs`; never write the literal elsewhere.
3. **Line-based resets in `highlight::classify`**: state that must not leak
   across lines (`after_schema_kw`, `after_cmd_kw`, `after_middleware_kw`,
   `expect_type`, `in_map`) is reset when the next token starts on a new line;
   the behavior is intentionally preserved from 0.1.x.
4. **Failure degradation**: malformed or incomplete input never panics; scanners
   return partial/empty results and every host return is validated by the SDK /
   host (invalid ranges dropped).

## Testing map

- Module unit tests (`#[cfg(test)] mod tests` inside each `src/*.rs`): pure
  functions over committed fixtures under `tests/fixtures/`.
- `tests/navigation_test.rs`: host integration through `openidea_plugin::mock::MockHost`
  using only the public `XidlPlugin` trait implementations.
- `tests/corpus_audit.rs`: optional audit over a real `.xidl` corpus; skipped
  with a notice unless `XIDL_CORPUS_ROOT` is set. It checks token
  ordering/range invariants and anchor ordering across every file.
- Fixtures (`tests/fixtures/`): `highlight_sample.xidl`, `schema_graph.xidl`,
  `quoted_schema.xidl`, `activity_cancel.xidl`, `unicode_literals.xidl`,
  `edge_comments_only.xidl`, `edge_unclosed.xidl`, and `include/` tree.

## Build and release tooling

- `.github/workflows/ci.yml` — fmt, clippy (`-D warnings`), test, build, check,
  WASM size budget (limit 306,090 bytes; 0.1.1 baseline 278,264 bytes +10%).
- `scripts/verify.ps1` / `scripts/verify.sh` — same checks locally.
- `scripts/release.ps1` — test → build → check → signed `pack` → check package →
  SHA-256; signing key path is passed via `-KeyPath` or `XIDL_KEY_PATH`, never
  stored in the repo.

## Out of scope

A full parser / AST, diagnostics, completion, hover, formatting and additional
capabilities are future features (0.3+), not part of the 0.2.0 refactor.
