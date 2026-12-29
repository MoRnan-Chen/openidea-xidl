# 0002 — Confine host calls behind a `ProjectFiles` port

## Status

Accepted (0.2.0)

## Context

`definition_locations` and `document_links` need to answer "does this include
target exist inside the open project?". In 0.1.x they directly called
`openidea_plugin::host::project_of(...)` / `project.exists(...)` next to the pure
parsing/classification logic. Testing those decisions required the global
`MockHost`, and the host boundary was invisible.

## Decision

Define a tiny trait in `src/project_files.rs`:

```rust
pub trait ProjectFiles { fn exists(&self, path: &str) -> bool; }
```

`HostProjectFiles::for_document(doc_path)` is the only implementation that
calls `openidea_plugin::host`. `navigation` and `links` expose
`*_with(doc, ..., &dyn ProjectFiles)` for editable tests and keep a thin
convenience entry (`definition_locations`, `document_links`) wired to the host
port for the OpenIDEA traits.

## Consequences

- Pure navigation/link logic can be unit-tested with in-memory substitutes
  (`NoFiles`, `FixedFiles`) without touching the global mock host.
- All host interaction sits in one ~50-line module; a future host API change
  only touches that file.
- Host errors degrade to `false` ("target not present"), preserving prior
  behavior.

## Rejected alternatives

- **Direct `host::project_of` calls scattered in modules**: leaks the host into
  logic tests and makes the dependency rule unenforceable.
- **Passing a plain `Vec<String>` of known files**: doesn't model that
  existence is queried in the host's open project and complicates the default
  entry point.
