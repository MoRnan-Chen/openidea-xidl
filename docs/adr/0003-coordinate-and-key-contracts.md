# 0003 — Coordinate and schema-key contracts

## Status

Accepted (0.2.0)

## Context

The OpenIDEA plugin API uses two coordinate systems:

- `syntax-provider` returns **UTF-8 byte ranges** into the document text
  (`Token::range`, `Fold`, `Symbol` ranges);
- navigation (`Location`, `indexing::Anchor`) and `Position` inputs use
  **0-based lines and UTF-16 columns**, built/read through
  `openidea_plugin::text::position` / `text::offset`.

Mixing them causes the host to drop anchors or jump to wrong columns. In
addition, the document indexer publishes schema edges under a key that the
navigation self-target and tests also rely on.

## Decision

1. Tokenization (`lexer`) and all internal scanning use UTF-8 byte offsets.
   Every value returned to the host as a `Range`/`Position` is converted with
   `text::position`; every incoming `Position` is converted with `text::offset`.
2. Schema navigation keys are always `SCHEMA_KEY_PREFIX + name`, where
   `SCHEMA_KEY_PREFIX = "xidl#schema#"` lives in `src/schema.rs` with
   `schema_key(name)`. No other module writes the literal prefix.
3. Quoted schema declarations (`schema "name"`) use the unquoted name for the
   key and the content range (inside the quotes) for anchors/outline names.
4. Line-scoped highlighter state (`after_schema_kw`, `after_cmd_kw`,
   `after_middleware_kw`, `expect_type`, `in_map`) resets when a new line
   starts, preserved from 0.1.x behavior.
5. Malformed input never panics: lexers/scanners return partial results and the
   host filters invalid ranges; all outputs must lie within the document and
   be non-overlapping.

## Consequences

- Changing the key format requires editing `schema.rs` plus the registry of
  tests that compare literal keys (kept intentional in the tests).
- Index anchors for Unicode names are verified by tests using UTF-16 columns.
- Anyone adding a host-callable feature must convert coordinates explicitly at
  the boundary.

## Rejected alternatives

- **Using UTF-16 internally everywhere**: would require re-encoding all
  scanning/token logic, whereas the host syntax API mandates byte offsets.
- **Recomputing position with hand-rolled line scans**: error-prone; the SDK
  helpers are the single source of truth.
