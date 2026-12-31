# AGENTS.md

Guidance for AI coding agents working on this repository.

## Project overview

- **What it is:** an [OpenIDEA](https://openidea.sh) language plugin for `.xidl` files — a go-zero `.api`-style interface description language.
- **What it does:** syntax highlighting, completion (annotations, keyword snippets, built-in types, middleware names, `include` paths), document outline, code folding, schema-definition indexing and go-to-definition, plus `.xidl` file icons and a plugin icon.
- **How it runs:** Rust compiled to a WebAssembly component (`wasm32-wasip2`), executed by OpenIDEA's wasmtime-based plugin host. No native code, no network, no subprocesses.
- **Structure (since 0.2.0, completion added in 0.3.0):** one crate, one WASM component, small layered modules under `src/`. See `docs/architecture.md` for the dependency rules — read it before changing module boundaries.

## Repository layout

| Path | Purpose |
| --- | --- |
| `plugin.toml` | Plugin manifest: id (`mornan-chen.xidl`), capabilities, contributions (language, file icons, document indexer, editor providers). |
| `Cargo.toml` / `Cargo.lock` | Rust crate definition and pinned dependencies. |
| `src/lib.rs` | Plugin entry point; the only place implementing/forwarding OpenIDEA traits and calling `register_plugin!(XidlPlugin, syntax, providers, indexing, language_features)`. |
| `src/lexer.rs` | Token kinds, raw tokens, keyword/verb/builtin tables, `lex()`. UTF-8 byte offsets. |
| `src/text.rs` | Token text helpers: `text_of`, `unquote`, `content_range`, `next_code`, `prev_code`. |
| `src/schema.rs` | Schema name collection and the single source of the `xidl#schema#` key prefix (`SCHEMA_KEY_PREFIX`, `schema_key`). |
| `src/highlight.rs` | Context-aware `classify()` state machine and `highlights()` tokens. Highest-risk file: behaviour-sensitive. |
| `src/outline.rs` | Structure outline (`schema`, `cmd`, `endpoints` with `@name` endpoints); `matching_brace`. |
| `src/folding.rs` | Brace folding via SDK `bracket_folds`. |
| `src/index.rs` | `DocumentIndexer` edges: definitions and references (UTF-16 positions). |
| `src/include.rs` | `include { "..." }` parsing and `resolve_include()` path normalization. |
| `src/project_files.rs` | `ProjectFiles` port — **the only module that calls `openidea_plugin::host`**; real impl `HostProjectFiles` (`exists`, `find_files`, `search_text`). |
| `src/navigation.rs` | Definition decisions: include target → schema declaration name itself → same-file type reference fallback. |
| `src/links.rs` | `document_links`: include targets that exist in the project. |
| `src/completion/mod.rs` | `Providers::completion` orchestration: classify caret, call annotation/keyword/type/include/middleware builders, dedup. |
| `src/completion/context.rs` | Caret-context classification (`Site`) and replacement byte ranges; tolerant of unclosed strings; no host calls. |
| `src/completion/annotations.rs` | Annotation catalogue with snippet templates (`label` `@name`, `filter_text` name, insert text without `@`). |
| `src/completion/keywords.rs` | Keyword / HTTP-verb / built-in-type items and snippets from the lexer tables. |
| `src/completion/include_paths.rs` | Project `.xidl` paths relative to the document, prefix filtering, self exclusion, `MAX_ITEMS`; quote-keeping replacement. |
| `src/completion/middleware.rs` | `middleware <name>` declaration parsing and `@middlewares` / `@middleware_replace_map` value completion. |
| `languages/xidl.toml` | Language definition: `.xidl` extension, `//` line comments, indentation and bracket pairing. |
| `icons/plugin.svg` | Plugin icon (Settings › Plugins and marketplace), ≤ 16 KiB. |
| `icons/xidl.svg` | `.xidl` file icon contributed through `[[contributes.fileIcons]]`. |
| `tests/fixtures/` | Committed, sanitised `.xidl` samples used by unit/integration tests. |
| `tests/navigation_test.rs` | Host integration tests through `MockHost` using only `XidlPlugin` public traits. |
| `tests/completion_test.rs` | MockHost integration tests for `Providers::completion` (annotations, keywords/types, `include` paths, middleware, UTF-16 ranges, degradation). |
| `tests/fixtures/` | Committed, sanitised `.xidl` samples used by unit/integration tests, including `completion/annotations.xidl`, `completion/middleware.xidl`, `completion/include.xidl`. |
| `tests/corpus_audit.rs` | Optional audit over a real corpus; runs only when `XIDL_CORPUS_ROOT` is set. |
| `docs/architecture.md` | Layering, dependency rules, data flow, coordinate/key contracts, testing map. |
| `docs/adr/` | Architecture decision records (0001 single crate, 0002 project-files port, 0003 coordinates & keys, 0004 completion module/port, 0005 completion trigger and file-name order). |
| `scripts/verify.ps1`, `scripts/verify.sh` | Local gate mirroring CI: fmt check, clippy -D warnings, test, build, check, wasm size budget. |
| `scripts/release.ps1` | One-shot release packaging: test → build → check → signed pack → check package → SHA-256 + next steps. |
| `.github/workflows/ci.yml` | CI: fmt, clippy, test, build, check, wasm size budget. |
| `CHANGELOG.md` | Keep a Changelog history (0.1.0, 0.1.1, 0.2.0, …). |
| `dist/plugin.wasm` | Build output (`openidea-plugin build`); not committed. |
| `*.oiplugin` | Signed release package (`openidea-plugin pack`); attached to GitHub Releases, not committed. |

## Build and test

Requirements: Rust (stable) with the `wasm32-wasip2` target, and `openidea-plugin` from an OpenIDEA revision with plugin API 1.28 completion-provider `triggerCharacters` support. The plugin's runtime SDK dependency is still `v0.1.63` because the trigger declaration is manifest-only; update that pin when the host API is available in a tagged release.

```powershell
cargo install --locked --git https://github.com/l0ng-ai/openidea ide-host --bin openidea-plugin --branch main
rustup target add wasm32-wasip2
```

Then, from the repository root:

```powershell
cargo test                  # unit + integration tests against the SDK mock host
openidea-plugin build       # builds dist/plugin.wasm and validates the package
openidea-plugin check       # validates manifest and component as installation would
cargo fmt --all -- --check  # formatting gate
cargo clippy --all-targets -- -D warnings  # lint gate (must stay clean)
```

One-shot gate (same as CI):

```powershell
pwsh -File scripts/verify.ps1
# or: powershell -ExecutionPolicy Bypass -File scripts\verify.ps1
```

On a machine where rustup/cargo are not on PATH (for example this workspace), set:

```powershell
$env:RUSTUP_HOME = "C:\enviroment\Rust\.rustup"
$env:CARGO_HOME  = "C:\enviroment\Rust\.cargo"
$env:Path = "C:\enviroment\Rust\.cargo\bin;$env:Path"
```

Development loop: `openidea-plugin build`, then either `openidea-plugin link` (first time) and **Reload from Disk** / **Reload Plugins** in Settings › Plugins. Linked plugin folders are reloaded automatically when files change.

## Testing notes

- `cargo test` runs without OpenIDEA: the SDK provides a mock host.
- Module unit tests live in each `src/*.rs` (`#[cfg(test)] mod tests`) and use `tests/fixtures/` via `include_str!`. Host-integration tests live in `tests/navigation_test.rs`. `tests/corpus_audit.rs` is optional: it only runs when `XIDL_CORPUS_ROOT` points at a directory of `.xidl` files; otherwise it prints a notice and returns. Never hardcode machine paths such as `C:\code\...` in tests.
- Keep all token ranges non-overlapping and within the document; the host drops invalid/overlapping tokens.
- The highlighter classifies comments and strings first, then assigns types/properties/keywords by context (`schema`, `endpoints`, `cmd`, `include`, query `? { ... }`, path parameters). Any change to `highlight.rs` must keep the existing tests and the corpus audit (517 files / 2391 defs / 3840 refs / 471 includes on the reference corpus) green.
- Navigation decisions must stay testable through the `ProjectFiles` port (`navigation.rs`/`links.rs` tests use `NoFiles`/`FixedFiles`); only `project_files.rs` may call `openidea_plugin::host`.
- Completion logic (`src/completion/*`) receives `&dyn ProjectFiles` too: pure context/table/path/middleware helpers are unit-tested with in-memory substitutes (`NoProject`, `TestFiles`, `SearchProject`); `find_files`/`search_text` failures degrade to empty/current-document results. `completion_test.rs` drives `XidlPlugin.completion` through `MockHost` (`open_editor`, `add_file`, `on_search`).
- Completion items: annotations show `label` `@name`, use `filter_text = name` and insert text without the leading `@`, replacing only the typed prefix after `@`; keyword/verb snippets start with the keyword and use `$1`/`${1:…}`/`$0`; include items replace the whole string content and keep quotes, and carry a compact numeric `sort_text` for file-name ordering (same-named files prefer the current directory, then relative path); middleware replace-map completion is only offered after a colon. The WASM size budget is tight (306,090 bytes): optional per-item `detail` strings were intentionally omitted, so do not add back long static text without measuring `openidea-plugin build`.
- Schema keys: always `schema_key(name)` / `SCHEMA_KEY_PREFIX` from `src/schema.rs`; anchors use UTF-16 line/column (`openidea_plugin::text::position`), syntax tokens use UTF-8 byte offsets.

## Code principles

- Keep the plugin a **single WebAssembly component** with minimal capabilities. The only declared capability is `project.read` (low risk); it is used by the document indexer and by include-path resolution. Do not add network, filesystem or process capabilities without a strong reason and a README explanation.
- Do not pull in OpenIDEA sources or patch the IDE; this plugin uses the public plugin API only.
- The wasm exports must stay in sync with the manifest: `syntax-provider`, `document-indexer`, `providers#definition`, `language-features#document-links`. `register_plugin!(XidlPlugin, syntax, providers, indexing, language_features)` handles this.
- Keep `engines.openidea` at or below the API actually needed; it is currently `^1.28` for the manifest-only completion `triggerCharacters` contribution.
- Respect the layering in `docs/architecture.md`: `text`/`lexer` → `schema`/`highlight`/`outline`/`folding`/`index`/`include` → `navigation`/`links` → `lib`; no cycles, no `openidea_plugin::host` outside `project_files.rs`.
- Keep `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean; do not add `#[allow]` without a reason comment.
- Do not commit secrets. Publisher signing keys live outside the repository (for this workspace: `C:\code\rust\keys\mornan-chen.key`) and must never be pushed.

## Release / marketplace publication

This repo is listed in the community registry [l0ng-ai/openidea-plugins](https://github.com/l0ng-ai/openidea-plugins). The listing pins a package URL and SHA-256.

1. Bump the version in `plugin.toml`, `Cargo.toml` (and `Cargo.lock` via `cargo test`/build) and add a `CHANGELOG.md` entry.
2. Build and sign (or use `scripts/release.ps1 -KeyPath <key>`): `openidea-plugin build`, then `openidea-plugin pack . --key <publisher key> --publisher mornan-chen` → produces `mornan-chen.xidl-<version>.oiplugin`.
3. Verify: `openidea-plugin check mornan-chen.xidl-<version>.oiplugin` and record SHA-256.
4. Commit + push to `main`, tag `v<version>`, create a GitHub Release tagged with the version and attach the `.oiplugin` file.
5. Update `plugins/mornan-chen.xidl.toml` in the registry via pull request by **appending** a new `[[versions]]` entry (`version`, `package` URL, `sha256`); keep older entries for older IDEs. The publisher entry `publishers/mornan-chen.toml` lists GitHub owner `MoRnan-Chen` and the publisher's Ed25519 public key. Sync the fork's `main` with upstream before branching.

Version bumps require a new release and a registry PR; older version entries are kept for older OpenIDEA releases.
