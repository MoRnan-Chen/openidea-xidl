# Architecture

This document describes the internal structure of the XIDL Support plugin
(`openidea-xidl`). The plugin is a single Rust crate compiled to one
`wasm32-wasip2` component and loaded by the OpenIDEA plugin host. It asks for
exactly one capability: `project.read`.

## Layering

```
                     ┌──────────────────────────────────────────────────────────────┐
 OpenIDEA host ──►   │ src/lib.rs: XidlPlugin (trait forwarding)                     │
                     └───┬───────────────┬───────────────┬──────────┬─────────────┘
                         │syntax         │documentIndexer │definition/document-links
                         ▼               ▼               ▼                        │ completion
                    highlight.rs      index.rs       navigation.rs / links.rs     ▼
                    lexer.rs ─►       lexer+highlight   include.rs + project_files│ completion/mod.rs
                    outline.rs        + schema.rs       + schema.rs + lexer       │ context.rs
                    folding.rs                                                    │ annotations.rs
                                                                                  │ keywords.rs
                                                                                  │ include_paths.rs
                                                                                  │ middleware.rs
                                                                                  │ (ProjectFiles port)
```

Dependency rules (one direction only; enforced by review):

| Layer | Modules | May depend on | Must not depend on |
| --- | --- | --- | --- |
| helpers | `text`, `lexer` | std only (`text` uses `lexer` token types) | any other crate module, `openidea_plugin` types except `syntax::Highlight`/`Token` |
| language logic | `schema`, `highlight`, `outline`, `folding`, `index`, `include` | `lexer`, `text`, `schema`, SDK data types | `lib`, `navigation`, `links`, `project_files`, `openidea_plugin::host` |
| navigation | `navigation`, `links` | `include`, `schema`, `highlight`, `lexer`, `text`, `project_files`, SDK types | `lib`, `index`, `openidea_plugin::host` directly |
| completion | `completion` (`mod`, `context`, `annotations`, `keywords`, `include_paths`, `middleware`) | `lexer`, `text`, `project_files` (the `ProjectFiles` trait only), SDK data types (`providers`, `text::position/offset`) | `lib`, `navigation`, `links`, `openidea_plugin::host` directly |
| host port | `project_files` | `openidea_plugin::host` | all other crate modules |
| integration | `lib` | all modules + SDK traits | — |

No module forms a cycle. `project_files` is the **only** place that calls
`openidea_plugin::host` (`host::project_of(...).exists(...)`,
`.find_files(...)`, `.search_text(...)`); every other module either is a pure
function over text/tokens or receives a `&dyn ProjectFiles` port. This keeps
navigation, links and completion testable without a running IDE (see the
in-memory substitutes in `src/navigation.rs`, `src/links.rs` and
`src/completion/*`).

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
| `project_files` | Host port for project-scoped existence checks and read-only completion queries. | `trait ProjectFiles` (`exists`, `find_files`, `search_text`), `HostProjectFiles` |
| `navigation` | Definition target decisions: include target (if exists) → schema declaration name itself (editor then offers Find Usages) → same-file type reference fallback. | `definition_locations`, `definition_locations_with`, `schema_definition_name_at`, `same_file_schema_reference_at` |
| `links` | `document-links`: `include` targets that exist in the open project become clickable links. | `document_links`, `document_links_with` |
| `completion/mod.rs` | `Providers::completion`: convert `Position` with `text::offset`, classify the caret, dispatch to the item builders, dedup. | `completions`, `items_at`, `apply_item` (test helper) |
| `completion/context.rs` | Tolerant forward scan to the caret: annotation / keyword / type / include-string / middleware-string contexts and replacement byte ranges. Unclosed strings end at the line end; comments/strings/backticks/numbers yield `Site::None`. | `Site`, `KeywordScope`, `context_at` |
| `completion/annotations.rs` | Annotation catalogue (`@desc`, `@summary`, … `@escape`) with snippet templates; `label` `@name`, `filter_text` name, insert text without `@`. | `items` |
| `completion/keywords.rs` | Top-level keyword snippets, HTTP-verb skeletons (also inside `endpoints`) and built-in types in type positions, sourced from `lexer` tables. | `keyword_items`, `type_items` |
| `completion/include_paths.rs` | Project `.xidl` paths via `ProjectFiles::find_files("**/*.xidl", 2000)`: relative to the document directory, `/`-separated, prefix/segment filtered, sorted by file name (same names prefer the current directory, then relative path), self excluded, ≤ 200 items and given numeric `sort_text`; replacement replaces string content and keeps quotes. | `items`, `items_for_files`, `relative_path`, `MAX_ITEMS` |
| `completion/middleware.rs` | `middleware <name>` declarations from the current document plus `ProjectFiles::search_text` (`^\s*middleware\s+\S`, include `*.xidl`, limit 500); items for `@middlewares` values and the part after a colon in `@middleware_replace_map` values; degrades to the current document. | `declarations`, `declared_names`, `list_items`, `replace_items` |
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
- **`providers#completion`** (`completion::completions`, since 0.3.0): receives
  a document, a UTF-16 `Position` and an optional trigger string. Position is
  converted with `text::offset` (invalid → empty list). `context_at` returns a
  `Site`; builders produce `CompletionItem`s with `replace` ranges converted
  back with `text::position`:
  - `Annotation` (`@` + name prefix): `@desc` etc., snippet insert text without
    the `@`, `filter_text = name`, replace only the name prefix;
  - `Keyword` (statement boundary): declaration snippets at top level, HTTP verbs
    in `endpoints`; `Type` (after `:`, `.`, `]`, `200`…): built-in types;
  - `IncludePath` (inside an `include` string): project `.xidl` relative paths,
    whole-content replacement, a closing quote added when the string is unclosed;
  - `MiddlewareList` / `MiddlewareReplace` (inside `@middlewares` /
    `@middleware_replace_map` values): declared middleware names; replace-map only
    after a colon. `None` elsewhere (comments, ordinary strings, backticks).
  In 0.4.0 the host also asks for completion on `"` in XIDL because the provider
  declares it in `triggerCharacters` (API 1.28). Trigger strings are not relied
  on for correctness: manual completion and prefix-typed triggers produce the
  same items, and the context scan still decides whether candidates exist.
  Provider budget: ~50 ms soft / 500 ms hard; `find_files` asks for 2000 files,
  `search_text` for 500 matches, results capped at 200 path items.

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
- `tests/completion_test.rs`: MockHost integration for `Providers::completion`:
  annotations (ranges in UTF-16), keyword/type snippet items, `include` paths from
  `MockHost::add_file`, middleware names from `MockHost::on_search` and the
  degradation cases (search failure, document outside a project).
- `tests/corpus_audit.rs`: optional audit over a real `.xidl` corpus; skipped
  with a notice unless `XIDL_CORPUS_ROOT` is set. It checks token
  ordering/range invariants and anchor ordering across every file.
- Fixtures (`tests/fixtures/`): `highlight_sample.xidl`, `schema_graph.xidl`,
  `quoted_schema.xidl`, `activity_cancel.xidl`, `unicode_literals.xidl`,
  `edge_comments_only.xidl`, `edge_unclosed.xidl`, the `include/` tree and
  `completion/{annotations,middleware,include}.xidl`.
- Test counts in 0.4.0: 84 library unit tests, 7 completion MockHost tests, 7
  navigation MockHost tests, 1 optional corpus audit.

## Completion contracts (0.4.0)

1. **`@` is kept in the document**: annotation items have `label` `@name`,
   `insert_text` without the leading `@`, `replace` covering only the identifier
   after `@`, and `filter_text` equal to the name (the editor filters by the word
   before the caret, which never includes `@`).
2. **Replacement ranges are UTF-16 `Range`s** computed from byte ranges with
   `text::position`; callers pass `Position`s converted with `text::offset`.
3. **`include` paths replace the string content, not the quotes**; an unclosed
   string gets a closing quote appended to `insert_text`. Paths are relative to
   the document directory, `/`-separated, and the document itself is excluded.
   Candidates are sorted by file name (ASCII case-insensitive); same-named files
   prefer the current directory, then their relative path. The sorted order is
   carried to the host as a compact numeric `sort_text` (up to three digits for
   200 items).
4. **Middleware names come only from `middleware <name>` declaration lines**; in
   `@middleware_replace_map` only the value after the colon is completed.
5. **Host failures degrade**: `find_files` error/absent project → no path items;
   `search_text` error/absent → current-document middleware declarations only.
6. **WASM budget**: the completion catalogue/data tables are sized to stay under
   306,090 bytes; per-item optional `detail` strings are omitted and `sort_text`
   is only the compact numeric rank for `include` items (0.4.0 artifact:
   305,732 bytes with release `opt-level = "z"`, one codegen unit).
7. **Provider trigger characters**: the XIDL completion provider declares `"` in
   `[[contributes.providers]].triggerCharacters` (API 1.28). Older hosts reject
   the field; typing `"` then needs `Ctrl+Space` or a path prefix as in 0.3.0.

## Build and release tooling

- `.github/workflows/ci.yml` — fmt, clippy (`-D warnings`), test, build, check,
  WASM size budget (limit 306,090 bytes).
- `scripts/verify.ps1` / `scripts/verify.sh` — same checks locally.
- `scripts/release.ps1` — test → build → check → signed `pack` → check package →
  SHA-256; signing key path is passed via `-KeyPath` or `XIDL_KEY_PATH`, never
  stored in the repo.

## Out of scope (0.4.0)

A full parser / AST, diagnostics, hover, formatting, LSP and additional
capabilities are not part of 0.4.0, and neither are schema/field/query-parameter
name completion or `@middleware_replace_map` slot completion.
