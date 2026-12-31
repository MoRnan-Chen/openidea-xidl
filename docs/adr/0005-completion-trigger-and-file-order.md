# 0005 — Completion trigger declaration and file-name ordering

## Status

Accepted (0.4.0)

## Context

0.3.0 completion is invoked by OpenIDEA when the user types `@`, a word character,
or asks for completion manually. XIDL has no language server, and a plain `"`
was not a trigger for XIDL documents, so `include { "" }` stayed empty until the
user pressed `Ctrl+Space` or typed path letters.

OpenIDEA API 1.28 adds a generic `triggerCharacters` field to completion
providers. The host merges those declarations into the extra triggers it
already reads from language servers and passes the typed character through to
the normal provider request. The provider still decides whether the caret is in
an `include` string.

`include` candidates were returned in a host-dependent order. They now need a
stable file-name order and an explicit ordering value for the host's default
relevance sort.

## Decision

1. The XIDL `completion` provider declares `triggerCharacters = ['"']` and
   requires OpenIDEA plugin API `^1.28` in its manifest. The '`@`' trigger remains
   built in. No new capability or host call is added.
2. `include` candidates are sorted by file name (including `.xidl`), ignoring
   ASCII case. Same-named files prefer the document directory, then their full
   relative path. Sorting happens after filtering/deduplication and before
   `MAX_ITEMS` truncation. Items carry a three-digit numeric `sort_text` so the
   default relevance order keeps that sequence.
3. The runtime SDK dependency stays at `v0.1.63` for this manifest-only change
   until an OpenIDEA release containing API 1.28 is available; the release step
   should move that pin to the matching tag. Older hosts reject the new field, so
   0.4.0 is not installable on OpenIDEA 0.1.63/0.1.64; 0.3.0 remains the release
   for them.

## Consequences

- On a host with API 1.28 or newer, typing `"` after `include {` opens the path
  list immediately; unrelated strings still return no candidates from the
  provider.
- With the editor's sort-alphabetically option on, the host orders items by
  their full displayed relative path and ignores `sort_text`; this is a
  documented host limitation, not a plugin-order change.
- The WASM grows from 305,462 to 305,732 bytes (budget 306,090); no new
  capability, provider kind, export, or project query is introduced.
