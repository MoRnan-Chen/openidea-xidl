# Changelog

All notable changes to the XIDL Support plugin are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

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
