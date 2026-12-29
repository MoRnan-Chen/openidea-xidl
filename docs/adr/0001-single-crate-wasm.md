# 0001 — Keep one crate and one WebAssembly component

## Status

Accepted (0.2.0)

## Context

The plugin started as a single crate (`openidea-plugin-xidl`) built as one
`cdylib` + `rlib` targeting `wasm32-wasip2`. Its language logic grew to a single
1237-line `src/xidl.rs`. Splitting the code into multiple crates (for example
`xidl-core` + `xidl-plugin`) was considered for 0.2.0.

## Decision

Keep **one crate** and **one WebAssembly component**, and modularize with Rust
`mod` files instead. `openidea-plugin build` / `pack` / `check` keep working
against the repository root unchanged.

## Consequences

- Simple build and release pipeline; one artifact (`dist/plugin.wasm`) and one
  package (`mornan-chen.xidl-<version>.oiplugin`).
- Module boundaries are enforced by convention/review and the dependency rules
  in `docs/architecture.md`, not by Cargo workspaces.
- If a second consumer of the language logic appears (CLI, LSP, generator), the
  modules can later be moved into a shared crate without changing behavior.

## Rejected alternatives

- **Multi-crate workspace**: extra build/version/release overhead with no
  current second consumer.
- **Leaving everything in `src/xidl.rs`**: poor reviewability and test
  isolation; the single file mixed five responsibilities.
