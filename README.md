# XIDL Support for OpenIDEA

An [OpenIDEA](https://openidea.sh) language plugin for `.xidl` files — a go-zero `.api`-style interface description language. It adds syntax highlighting, structure outline, folding, schema navigation and file icons so `.xidl` files are comfortable to read and navigate in OpenIDEA.

## Features

- **Syntax highlighting** (`syntax-provider`)
  - Keywords: `version`, `include`, `schema`, `endpoints`, `cmd`, `def`, `middleware`, HTTP verbs (`get`/`post`/`put`/`delete`/`patch`/`options`/`head` …)
  - Annotations: `@desc`, `@summary`, `@name`, `@tags`, `@server`, `@dir`, `@type`, `@gotags`, `@column`, `@table`, `@title`, `@middleware_replace_map` and any other `@…` annotation
  - Strings, backtick literals, `//` line comments, numbers and HTTP paths
  - Built-in types (`string`, `int64`, `bool`, `float64`, `datetime`, …) and user schema types
  - Field and parameter names (`name:`, `name?:`)
- **Structure outline**: `schema`, `cmd`, and every `@name` endpoint inside `endpoints { … }`
- **Code folding**: `{ … }` blocks
- **Go to definition**
  - Cross-file: `schema` definitions and type references (field types, query parameters, path parameters, request/response types) are published through `documentIndexers`; `Ctrl+B` / `Ctrl+Click` jumps to the declaration, and Find Usages / Rename work as well
  - `Ctrl+B` / `Ctrl+Click` on a `schema` declaration name shows its usages (including the indexed references) instead of reporting a missing language server
  - Same-file fallback: a user type reference jumps to the matching `schema` declaration in the same file even before the project index is ready
  - `include { "path/to/file.xidl" }`: `Ctrl+B` / `Ctrl+Click` jumps to the included file, and the path is shown as a clickable link
- **Language definition**: `.xidl` extension, `//` line comments, indentation and bracket pairing
- **Icons**: plugin icon (`icons/plugin.svg`, shown in Settings › Plugins and the marketplace) and `.xidl` file icon (`icons/xidl.svg`, contributed via `[[contributes.fileIcons]]`, shown in the project tree and editor tabs regardless of the active icon theme)

## Installation

From the marketplace: open **Settings › Plugins**, search for **XIDL Support**, install and allow the `project.read` permission.

For local development, see [Development](#development).

## Permissions

The plugin requests exactly one capability:

| Capability | Risk | Why it is needed |
| --- | --- | --- |
| `project.read` | Low | The document indexer and `include` navigation read `.xidl` files inside the open project. No network, filesystem-outside-project or process capabilities are requested. |

## Development

Requirements: Rust (stable) with the `wasm32-wasip2` target, and `openidea-plugin` matching the OpenIDEA release you target (this repo is built with `v0.1.63`, plugin API 1.26):

```powershell
cargo install --locked --git https://github.com/l0ng-ai/openidea ide-host --bin openidea-plugin --tag v0.1.63
rustup target add wasm32-wasip2
```

Then:

```powershell
cargo test                 # unit tests against the SDK mock host
openidea-plugin build      # build dist/plugin.wasm and validate
openidea-plugin check      # validate the package as installation would
openidea-plugin link       # link this folder to a local OpenIDEA (development mode)
```

In OpenIDEA, open **Settings › Plugins**, select **XIDL Support** under "Linked for development", click **Review Permissions…** and allow `project.read`, then open any `.xidl` file.

After changing code, run `openidea-plugin build` and reload the plugin (linked plugin folders also reload automatically when files change).

## Project layout

```text
plugin.toml            # manifest: language, file icons, document indexer, providers
languages/xidl.toml    # language definition
src/lib.rs             # extension wiring
src/xidl.rs            # lexer, highlighter, outline, indexing, include resolution, tests
icons/plugin.svg       # plugin icon
icons/xidl.svg         # .xidl file icon
AGENTS.md              # notes for AI coding agents
```

## Packaging and release

```powershell
openidea-plugin build
openidea-plugin pack . --key <publisher-key> --publisher mornan-chen
openidea-plugin check mornan-chen.xidl-0.1.0.oiplugin
```

The signing key is not part of this repository and must never be committed.

## Known limitations

- Syntax-level highlighting plus text-based schema indexing; no full semantic validation, completion or diagnostics.
- When the same `schema` name is defined in several projects, navigation follows the host's module-priority resolution and shows a picker if several targets remain.
- `include` navigation requires the target file to be inside the currently open project.

## License

[MIT](LICENSE)
