# AGENTS.md

Guidance for AI coding agents working on this repository.

## Project overview

- **What it is:** an [OpenIDEA](https://openidea.sh) language plugin for `.xidl` files — a go-zero `.api`-style interface description language.
- **What it does:** syntax highlighting, document outline, code folding, schema-definition indexing and go-to-definition, plus `.xidl` file icons and a plugin icon.
- **How it runs:** Rust compiled to a WebAssembly component (`wasm32-wasip2`), executed by OpenIDEA's wasmtime-based plugin host. No native code, no network, no subprocesses.

## Repository layout

| Path | Purpose |
| --- | --- |
| `plugin.toml` | Plugin manifest: id (`mornan-chen.xidl`), capabilities, contributions (language, file icons, document indexer, editor providers). |
| `Cargo.toml` / `Cargo.lock` | Rust crate definition and pinned dependencies. |
| `src/lib.rs` | Plugin entry point; wires the extension traits to the host and calls `register_plugin!`. |
| `src/xidl.rs` | Lexer, context-aware highlighter, outline, folding, schema definition/reference indexer, include-path resolution. Contains the unit tests. |
| `languages/xidl.toml` | Language definition: `.xidl` extension, `//` line comments, indentation and bracket pairing. |
| `icons/plugin.svg` | Plugin icon (Settings › Plugins and marketplace), ≤ 16 KiB. |
| `icons/xidl.svg` | `.xidl` file icon contributed through `[[contributes.fileIcons]]`. |
| `dist/plugin.wasm` | Build output (`openidea-plugin build`); not required to be committed. |
| `*.oiplugin` | Signed release package (`openidea-plugin pack`); attached to GitHub Releases, not committed. |

## Build and test

Requirements: Rust (stable) with the `wasm32-wasip2` target, and `openidea-plugin` aligned with the OpenIDEA release you target (this repo targets plugin API 1.26 / OpenIDEA 0.1.63):

```powershell
cargo install --locked --git https://github.com/l0ng-ai/openidea ide-host --bin openidea-plugin --tag v0.1.63
rustup target add wasm32-wasip2
```

Then, from the repository root:

```powershell
cargo test                  # unit tests against the SDK mock host
openidea-plugin build       # builds dist/plugin.wasm and validates the package
openidea-plugin check       # validates manifest and component as installation would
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
- `xidl::tests::corpus_audit` and `xidl::tests::real_act_spec_end_to_end` optionally read a real corpus from `C:\code\go\workspace\src` and return early when that directory is absent; they are safe to run anywhere.
- Keep all token ranges non-overlapping and within the document; the host drops invalid/overlapping tokens.
- The highlighter classifies comments and strings first, then assigns types/properties/keywords by context (`schema`, `endpoints`, `cmd`, `include`, query `? { ... }`, path parameters). When changing the lexer, add or update tests in `src/xidl.rs`.

## Code principles

- Keep the plugin a **single WebAssembly component** with minimal capabilities. The only declared capability is `project.read` (low risk); it is used by the document indexer and by include-path resolution. Do not add network, filesystem or process capabilities without a strong reason and a README explanation.
- Do not pull in OpenIDEA sources or patch the IDE; this plugin uses the public plugin API only.
- The wasm exports must stay in sync with the manifest: `syntax-provider`, `document-indexer`, `providers#definition`, `language-features#document-links`. `register_plugin!(XidlPlugin, syntax, providers, indexing, language_features)` handles this.
- Keep `engines.openidea` at or below the API actually used; it is currently `^1.26`.
- Do not commit secrets. Publisher signing keys live outside the repository (for this workspace: `C:\code\rust\keys\mornan-chen.key`) and must never be pushed.

## Release / marketplace publication

This repo is listed in the community registry [l0ng-ai/openidea-plugins](https://github.com/l0ng-ai/openidea-plugins). The listing pins a package URL and SHA-256.

1. If the plugin id changes, bump the publisher prefix consistently in `plugin.toml`, the registry entry and the signing command.
2. Build and sign: `openidea-plugin build`, then `openidea-plugin pack . --key <publisher key> --publisher mornan-chen` → produces `mornan-chen.xidl-<version>.oiplugin`.
3. Verify: `openidea-plugin check mornan-chen.xidl-<version>.oiplugin` and record SHA-256.
4. Create a GitHub Release tagged with the version (for example `v0.1.0`) and attach the `.oiplugin` file.
5. Update `plugins/mornan-chen.xidl.toml` in the registry via pull request with the new `[[versions]]` entry (`version`, `package` URL, `sha256`). The publisher entry `publishers/mornan-chen.toml` lists GitHub owner `MoRnan-Chen` and the publisher's Ed25519 public key.

Version bumps require a new release and a registry PR; keep older version entries for older OpenIDEA releases.
