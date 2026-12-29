# 0004 — Completion as a pure module over an extended project port

## Status

Accepted (0.3.0)

## Context

0.3.0 adds editor completion: annotations after `@`, declaration keywords and
HTTP-verb snippets, built-in types in type positions, project middleware names
inside `@middlewares` / `@middleware_replace_map` values, and project `.xidl`
paths inside `include { "…" }`.

Host constraints found while planning (OpenIDEA 0.1.63 / plugin API 1.26):

- completion runs on the editing path: about 50 ms soft (later results are
  dropped), 500 ms hard interrupt;
- `@` is an auto-trigger character, but a plain `"` is not one for XIDL
  documents, so `include { "" }` needs `Ctrl+Space` or a typed prefix;
- the editor filters items by the word before the caret
  (`[\p{L}\p{N}_$]`, never containing `@`, `/`, `.`) and uses `filter_text`
  instead of `label` when set; `replace_range` decides what is replaced;
- the plugin may keep only `project.read`: `Project::find_files` (globset,
  `**/*.xidl`) and `Project::search_text` (ripgrep-style regex, `*.xidl` name
  masks, unsaved text, includes) are available without new capabilities;
- the WASM size budget (306,090 bytes) leaves little room after 0.2.0
  (278,600 bytes); adding ~20 KB of code and data pushed it near the limit.

## Decision

1. Add `src/completion/` as a **pure module** (`mod`, `context`, `annotations`,
   `keywords`, `include_paths`, `middleware`). It never touches
   `openidea_plugin::host`; it receives `&dyn ProjectFiles` and SDK data types
   (`providers::CompletionItem`, `Position`/`Range`, `text::offset/position`).
2. Extend the existing `ProjectFiles` port in `src/project_files.rs` with
   read-only `find_files(glob, limit) -> Vec<String>` and
   `search_text(&TextQuery, limit) -> Option<TextSearch>`; all errors degrade to
   empty/`None`. `project_files` stays the only host-calling module.
3. Implement the feature through the existing `Providers::completion` export
   (same `providers` registration; manifest gains the `completion` kind). Do not
   register `completion_list`/`incomplete` or resolve; candidate lists are small
   (19 annotations, < 20 keywords, ≤ 200 paths) and returned once.
4. Context classification is a tolerant word-level forward scan to the caret
   (`context_at`), not a parser: it understands comments, strings (unclosed
   strings end at the line end), backticks, numbers, annotations and the brace
   blocks `include`/`endpoints`/`schema`/`cmd`/`def`/`query`/annotation values,
   and returns byte ranges converted to UTF-16 `Range`s at the boundary.
5. `@` stays in the document: annotation items have `label` `@<name>`,
   `filter_text` `<name>`, insert text without the leading `@`, and `replace`
   only the identifier prefix after `@` (prevents `@@desc`, and lets the editor
   filter by the typed word).
6. Include paths are relative to the doc directory, `/`-separated, prefix and
   path-segment filtered (case-insensitive), sorted same-directory first, self
   excluded, capped at 200; insertion replaces the whole string content and adds
   a closing quote for unclosed strings. Middleware names come only from
   `middleware <name>` declaration lines found in the current document and in
   `Project::search_text` (`^\s*middleware\s+\S`, include `*.xidl`, limit 500);
   `@middleware_replace_map` completes only after a colon.
7. To fit the WASM budget: release profile uses `opt-level = "z"` and
   `codegen-units = 1`, annotation/verb details are static/short, and optional
   per-item `detail`/`sort_text` strings are omitted (0.3.0: 305,385 bytes).

## Consequences

- Completion logic is testable with in-memory `ProjectFiles` substitutes; only
  `completion_test.rs` drives the plugin through `MockHost`.
- No new capability, no LSP, no change to highlight/index/navigation/link
  behavior; the existing 42 tests and corpus counts are unchanged.
- The context scan is intentionally conservative: inside ordinary strings,
  comments, backticks and numbers it offers nothing; type/slot positions it does
  not understand return no items rather than wrong edits.
- Trigger strings are not required for correctness: manual completion and prefix
  typing return the same candidates.
- `find_files`/`search_text` costs count against the 50 ms edit-path budget; if
  a large project exceeds it, the host drops the late result and the user can
  retry (the queries are bounded and never block on disk reads in plugin code).
- Losing per-item `detail` text is a cosmetic trade-off recorded in CHANGELOG.

## Rejected alternatives

- **`completion_list` with `incomplete: true`**: extra export and repeated host
  calls for candidate sets that fit comfortably in one response.
- **Reading every project `.xidl` with `read_file` on each completion**: 85 files
  / ~300 KB for one project, far beyond the edit budget; host search is the right
  entry point.
- **New capabilities (events, fs.read) or a background cache**: violates the
  single `project.read` permission; current-document degradation is enough.
- **Using `replace` ranges that include `@`/quotes**: mixes the editor's
  word-based filtering/`serverTokenStart` logic and risks doubled characters;
  the chosen ranges keep `@` and quotes in place.
