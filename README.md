# XIDL Support for OpenIDEA

An [OpenIDEA](https://openidea.sh) language plugin for `.xidl` files — a go-zero `.api`-style interface description language. It adds syntax highlighting, completion, structure outline, folding, schema navigation and file icons so `.xidl` files are comfortable to read and write in OpenIDEA.

## Features

- **Syntax highlighting** (`syntax-provider`)
  - Keywords: `version`, `include`, `schema`, `endpoints`, `cmd`, `def`, `middleware`, HTTP verbs (`get`/`post`/`put`/`delete`/`patch`/`options`/`head` …)
  - Annotations: `@desc`, `@summary`, `@name`, `@tags`, `@server`, `@dir`, `@type`, `@gotags`, `@column`, `@table`, `@title`, `@middleware_replace_map` and any other `@…` annotation
  - Strings, backtick literals, `//` line comments, numbers and HTTP paths
  - Built-in types (`string`, `int64`, `bool`, `float64`, `datetime`, …) and user schema types
  - Field and parameter names (`name:`, `name?:`)
- **Structure outline**: `schema`, `cmd`, and every `@name` endpoint inside `endpoints { … }`
- **Code folding**: `{ … }` blocks
- **Completion** (`providers#completion`, since 0.3.0)
  - **Annotations**: type `@` (or a prefix such as `@de`) to get XIDL annotations —
    `@desc`, `@summary`, `@name`, `@tags`, `@column`, `@title`, `@noescape`, `@dir`,
    `@middleware_replace_map`, `@type`, `@server`, `@middlewares`, `@table`, `@gotags`,
    `@omitempty`, `@pflagenv`, `@format`, `@deprecated`, `@escape`. Accepting inserts the
    annotation with a parameter template (snippet placeholders) and does not double the `@`.
  - **Keywords and code snippets**: `version`, `include`, `schema`, `endpoints`, `cmd`, `def`,
    `middleware` and HTTP verbs (`get`/`post`/…), filtered by context (top level vs.
    `endpoints`, type positions) — accepting inserts a declaration/route skeleton with
    `$1`/`${1:name}`/`$0` placeholders. Built-in types are offered in type positions.
  - **Middleware names**: inside `@middlewares { "…" }` and after the colon in
    `@middleware_replace_map { "slot:…" }`, offers names declared as `middleware <name>` in
    the current document and in the open project (via project text search; degrades to the
    current document if search is unavailable).
  - **`include` paths**: inside `include { "…" }`, offers `.xidl` files of the open project as
    paths relative to the current document directory (excluding the document itself, filtered
    by the typed prefix), replacing the string content while keeping the quotes.
  - Note: `@` is an auto-trigger character, but a plain `"` is not one for XIDL documents in
    OpenIDEA 0.1.63. Inside `include { "" }` press `Ctrl+Space`, or type the first path
    letters (`co`, `shar`, `shared/im`) for the list to open automatically.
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
| `project.read` | Low | The document indexer and `include` navigation read `.xidl` files inside the open project; completion uses it for project `.xidl` paths and middleware declarations (`find_files` / `search_text`). No network, filesystem-outside-project or process capabilities are requested. |

## Development

Requirements: Rust (stable) with the `wasm32-wasip2` target, and `openidea-plugin` matching the OpenIDEA release you target (this repo is built with `v0.1.63`, plugin API 1.26):

```powershell
cargo install --locked --git https://github.com/l0ng-ai/openidea ide-host --bin openidea-plugin --tag v0.1.63
rustup target add wasm32-wasip2
```

Then, from the repository root:

```powershell
cargo test                 # unit + integration tests (SDK mock host)
openidea-plugin build      # build dist/plugin.wasm and validate the package
openidea-plugin check      # validate the package as installation would
openidea-plugin link       # link this folder to a local OpenIDEA (development mode)
```

Or run the whole gate at once:

```powershell
pwsh -File scripts/verify.ps1     # fmt, clippy -D warnings, test, build, check, wasm budget
```

On a machine where rustup/cargo are not on PATH (for example the author's
workspace), set `RUSTUP_HOME`, `CARGO_HOME` and prepend `%CARGO_HOME%\bin` to
`Path` before running the commands (the scripts do this automatically for
`C:\enviroment\Rust`).

### Tests and the optional real corpus

- Unit tests live inside each module (`src/*.rs`) and use fixtures under
  `tests/fixtures/`; host integration tests are in `tests/navigation_test.rs`.
- `tests/corpus_audit.rs` audits a real directory of `.xidl` files but only
  runs when `XIDL_CORPUS_ROOT` is set (otherwise it prints a notice and skips):

```powershell
$env:XIDL_CORPUS_ROOT = "C:\code\go\workspace\src"
cargo test --test corpus_audit -- --nocapture
# prints: corpus: N files, D defs, R refs, I includes
```

In OpenIDEA, open **Settings › Plugins**, select **XIDL Support** under "Linked for development", click **Review Permissions…** and allow `project.read`, then open any `.xidl` file.

After changing code, run `openidea-plugin build` and reload the plugin (linked plugin folders also reload automatically when files change).

## Project layout

```text
plugin.toml                # manifest: language, file icons, document indexer, providers
Cargo.toml / Cargo.lock    # crate definition / pinned dependencies
languages/xidl.toml        # language definition
icons/plugin.svg           # plugin icon
icons/xidl.svg             # .xidl file icon
src/
  lib.rs                   # plugin entry: XidlPlugin + trait forwarding + register_plugin!
  lexer.rs                 # tokens, keyword tables, lex()
  text.rs                  # token text helpers (slice, unquote, content range, neighbors)
  schema.rs                # schema name collection + shared key prefix
  highlight.rs             # context-aware classify() and highlights()
  outline.rs               # structure outline (schema / endpoints / cmd)
  folding.rs               # brace folding
  index.rs                 # document indexer edges (definitions / references)
  include.rs               # include { ... } parsing + include-path resolution
  project_files.rs         # ProjectFiles port — the only module calling the host
  navigation.rs            # definition targets (include / schema name / same-file fallback)
  links.rs                 # document-links for include targets
  completion/
    mod.rs                 # caret-driven completion orchestration (Providers::completion)
    context.rs             # caret context classification + replacement ranges
    annotations.rs         # @ annotation catalogue and templates
    keywords.rs            # keywords / HTTP verbs / built-in types
    include_paths.rs       # project .xidl paths relative to the current document
    middleware.rs          # middleware declarations + @middlewares / @middleware_replace_map values
tests/
  fixtures/                # committed, sanitised .xidl samples used by tests
  navigation_test.rs       # MockHost integration tests (definition, links, index, syntax)
  completion_test.rs       # MockHost integration tests for completion
  corpus_audit.rs          # optional real-corpus audit (XIDL_CORPUS_ROOT)
docs/
  architecture.md          # layers, dependency rules, contracts
  adr/                     # 0001 single crate, 0002 project-files port, 0003 coordinates/keys,
                           # 0004 completion as pure module + extended port
scripts/
  verify.ps1 / verify.sh   # local gate mirroring CI
  release.ps1              # signed pack + SHA-256 + next steps
.github/workflows/ci.yml   # fmt, clippy, test, build, check, wasm size budget
CHANGELOG.md               # Keep a Changelog history
AGENTS.md                  # notes for AI coding agents
```

Architecture and dependency rules are documented in
[docs/architecture.md](docs/architecture.md).

## Packaging and release

```powershell
# one-shot: test, build, check, signed pack, check package, SHA-256
pwsh -File scripts/release.ps1 -KeyPath C:\code\rust\keys\mornan-chen.key
```

Or manually:

```powershell
openidea-plugin build
openidea-plugin pack . --key <publisher-key> --publisher mornan-chen
openidea-plugin check mornan-chen.xidl-<version>.oiplugin
Get-FileHash mornan-chen.xidl-<version>.oiplugin -Algorithm SHA256
```

The signing key is not part of this repository and must never be committed.
Release checklist (tag, GitHub Release asset, registry PR) is described in
[AGENTS.md](AGENTS.md#release--marketplace-publication).

## Known limitations

- Syntax-level highlighting plus text-based schema indexing; no full semantic validation or diagnostics.
- Completion is caret-context based and intentionally conservative: it covers annotations, declarations/keywords, built-in types, middleware names in the two middleware annotations, and `include` paths; schema/field/query-parameter name completion is not included yet.
- A plain `"` is not an auto-trigger character for XIDL in OpenIDEA 0.1.63, so `include { "" }` opens its list on `Ctrl+Space` or after typing a path prefix.
- When the same `schema` name is defined in several projects, navigation follows the host's module-priority resolution and shows a picker if several targets remain.
- `include` navigation and completion require the target file to be inside the currently open project.

## License

[MIT](LICENSE)
