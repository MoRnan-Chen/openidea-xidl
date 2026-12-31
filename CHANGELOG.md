# Changelog

All notable changes to the XIDL Support plugin are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.4.0] - 2026-12-31

### Added

- **`"` completion trigger inside `include`** (requires OpenIDEA with plugin API
  1.28 provider `triggerCharacters` support): the XIDL completion provider
  declares `"` in `[[contributes.providers]].triggerCharacters`, so typing an
  opening quote in `include { "" }` opens the project `.xidl` path list without
  `Ctrl+Space` or a typed prefix. The existing `@` trigger and all candidate
  generation/replacement rules are unchanged.

### Changed

- **`include` candidate order**: project `.xidl` paths are sorted by file name
  (ASCII case-insensitive), regardless of directory. Same-named files prefer
  the current directory and then their full relative path. Up to 200 candidates
  are selected only after filtering and sorting; each item carries a compact
  three-digit `sort_text` for the default relevance order.
- Minimum manifest requirement is now plugin API `^1.28` for the
  `triggerCharacters` contribution. The runtime SDK dependency remains
  `v0.1.63` until a tagged OpenIDEA release includes that host API.

### Notes

- On OpenIDEA 0.1.63/0.1.64, plugin-declared trigger characters are not
  recognised; keep the plugin at 0.3.0 there, or press `Ctrl+Space` / type a
  path prefix after updating. With the editor's sort-alphabetically option on,
  the editor orders `include` paths by their full relative path instead of the
  plugin's file-name `sort_text`.

## [0.3.0] - 2026-12-29

### Added

- **Completion provider** (`completion` kind in `[[contributes.providers]]`,
  `Providers::completion`): caret context drives annotations, keywords/types,
  middleware names and `include` paths, without adding a capability (`project.read`
  only; no language server).
- `@` annotation completion: `@desc`, `@summary`, `@name`, `@tags`, `@column`,
  `@title`, `@noescape`, `@dir`, `@middleware_replace_map`, `@type`, `@server`,
  `@middlewares`, `@table`, `@gotags`, `@omitempty`, `@pflagenv`, `@format`,
  `@deprecated`, `@escape` with snippet templates. The `@` already typed is kept;
  only the name prefix after it is replaced.
- Keyword and HTTP-verb snippets (`version`, `include`, `schema`, `endpoints`,
  `cmd`, `def`, `middleware`, `get`/`post`/…), filtered by context (top level vs.
  `endpoints`, type positions) and built-in type completion in type positions.
- Middleware-name completion inside `@middlewares { "…" }` and after the colon in
  `@middleware_replace_map { "slot:…" }`; names come from `middleware <name>`
  declarations in the current document and in the open project (host
  `ProjectFiles::search_text`, degrading to the current document).
- `include { "…" }` path completion from project `.xidl` files
  (`ProjectFiles::find_files`): relative to the current document directory,
  `/`-separated, prefix-filtered, self excluded, up to 200 items; accepting
  replaces the string content and keeps the quotes (an unclosed string gets a
  closing quote).
- `ProjectFiles` port extended with read-only `find_files` and `search_text`;
  `project_files` remains the only host-calling module.
- New `src/completion/` modules, `tests/completion_test.rs` MockHost integration
  tests and `tests/fixtures/completion/` fixtures; `docs/adr/0004-completion-module.md`.

### Changed

- `plugin.toml` provider kinds: `["completion", "definition", "document-links"]`;
  `description` mentions completion.
- Release profile uses `opt-level = "z"` and one codegen unit to stay under the
  WASM size budget: `dist/plugin.wasm` is 305,385 bytes (0.2.0: 278,600 bytes;
  budget 306,090).
- Test count: 82 library unit tests + 7 completion MockHost tests + 7 navigation
  MockHost tests + 1 optional corpus audit.

### Notes / known limitations

- OpenIDEA 0.1.63 auto-triggers on `@` but not on `"` in plain XIDL documents:
  in `include { "" }` the list opens on `Ctrl+Space` or after typing path letters.
- `@middleware_replace_map` slot (left of the colon) completion is not offered;
  only middleware names after the colon.
- If project text search fails or is unavailable, middleware completion degrades
  to declarations in the current document. If project file listing is unavailable,
  `include` path completion returns no items.
- Completion items carry `label`, `kind`, `insert_text`, `snippet`, `replace` and
  `filter_text` where needed (annotations); optional per-item `detail` strings are
  omitted to keep the WASM within budget.
- Real-corpus audit unchanged: `517 files, 2391 defs, 3840 refs, 471 includes`.

## [0.2.0] - 2026-12-29

Internal engineering refactoring with **no user-visible behavior change**.

### Changed

- Split the single `src/xidl.rs` module (1237 lines) into small, single-purpose
  modules: `lexer`, `text`, `schema`, `highlight`, `outline`, `folding`, `index`,
  `include`, `project_files` (the only module calling the OpenIDEA host),
  `navigation`, and `links`. `src/lib.rs` stays the sole extension entry point.
- `documentIndexers` schema keys now come from one shared constant
  (`SCHEMA_KEY_PREFIX` in `src/schema.rs`) instead of repeated string literals.
- Tests were moved out of the implementation file: host-free unit tests live in
  their modules, host integration tests in `tests/navigation_test.rs`, and the
  optional real-corpus audit in `tests/corpus_audit.rs`.
- Replaced machine-specific absolute paths in tests with committed fixtures
  (`tests/fixtures/`); the real-corpus audit now runs only when
  `XIDL_CORPUS_ROOT` points at a directory of `.xidl` files.
- Added edge-case tests (empty/comment-only text, unclosed string/braces,
  quoted schema names, Unicode annotations, separator/path normalization) and
  more precise index anchor assertions.
- Added CI (`.github/workflows/ci.yml`): `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  `openidea-plugin build`, `openidea-plugin check`, and a WASM size budget.
- Added `scripts/verify.ps1`, `scripts/verify.sh` (same checks locally) and
  `scripts/release.ps1` (signed pack + SHA-256 with manual next steps).
- Added `docs/architecture.md`, `docs/adr/` (single crate, project-files port,
  coordinate/key contracts) and updated `README.md` / `AGENTS.md`.
- Clippy clean: collapsed redundant nested `if`s, iterator-based loop; no
  semantic change.

### Compatibility

- Plugin id `mornan-chen.xidl`, publisher `mornan-chen`, icon, language
  definition, file icon, contributions and the single capability
  `project.read` are unchanged.
- `engines.openidea = "^1.26"`; built against OpenIDEA 0.1.63 / plugin API 1.26.
- WASM size 278,600 bytes (0.1.1 baseline 278,264 bytes, +0.12%).

## [0.1.1] - 2026-12-28

### Fixed

- `Ctrl+B` / `Ctrl+Click` on a `schema` declaration name now shows its usages
  (including the cross-file indexed references) instead of reporting
  "No language server available".
- Added a same-file fallback: a user type reference jumps to the matching
  `schema` declaration before the project index is ready.

### Changed

- Ignore IDE-generated `.openidea/` directory.

## [0.1.0] - 2026-12-28

### Added

- Initial release: XIDL (`.xidl`) language support for OpenIDEA.
- Syntax highlighting (`syntax-provider`): keywords, HTTP verbs, annotations,
  strings, backtick literals, comments, numbers, HTTP paths, built-in types,
  user schema types, field/parameter names.
- Structure outline (`schema`, `cmd`, `endpoints` with `@name` endpoints) and
  code folding.
- Cross-file schema navigation via `documentIndexers` (go to definition, find
  usages, rename) and `include { "…" }` jump/document links.
- Plugin icon and `.xidl` file icon (`[[contributes.fileIcons]]`).
