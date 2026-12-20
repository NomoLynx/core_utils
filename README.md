# Common Infrastructure Library

A shared Rust library providing core infrastructure and reusable components for my compiler and linker ecosystem.

It centralizes common abstractions, intermediate representations, binary format utilities, and experimental code generation ideas that power my evolving systems-level tooling.

## EGraph

A small e-graph helper module for equality-based rewriting and optimization experiments.

## Build diagnostics

`diagnostics` provides a versioned event envelope, build-local source identities,
UTF-8 source spans, a `BuildContext`, and fallible JSONL/summary exporters.
Domain-specific errors and payloads stay in their producer crate.

`BuildContext::scope` temporarily routes the synchronous `debug` helpers into
that build, without installing a logger. Nested scopes restore their parent;
other threads need their own explicit scope. Outside a scope the existing
logger and console behavior are unchanged. Error-helper messages are retained
as context for a single producer diagnostic; otherwise `finish` preserves them
as messages. `in_phase` records pass outcome and elapsed time.

Export defaults omit source contents, source paths, raw error-helper context,
and debug text. Explicit options can include paths/source text for local use.
Messages and domain payloads can still contain symbol names and literals:
exports are not a general secret scrubber and must be reviewed before sharing.
No exporter uploads data or treats a successful write as target acceptance.

The shipped `CompilationSession` / `Reporter` compiler API remains available
under `diagnostics::compiler_reporting`, with its distinct existing
`events.jsonl` and `summary.json` schemas. Its non-conflicting entry points
are also re-exported from `diagnostics`. A `BuildContext` scope receives debug
helpers when active; otherwise the entered compiler `Reporter` receives them.
This preserves both report formats without writing a debug message to both.

To read version-1 output, use `Event::from_json` or `EventRecord::from_json`
for individual JSONL records and `BuildReport::from_json` or
`CompilationSummary::from_json` for summaries. Construct structured event
payloads with `details_object` and the shared JSON `Value`.

The codec is built from the sibling `parser_lib/json_core` package. Check out
`parser_lib` alongside `core_utils` and `rust_macro` for a standalone build.
Diagnostics no longer use Serde directly; `log4rs` may still depend on it.
