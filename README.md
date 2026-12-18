# Common Infrastructure Library

A shared Rust library providing core infrastructure and reusable components for my compiler and linker ecosystem.

It centralizes common abstractions, intermediate representations, binary format utilities, and experimental code generation ideas that power my evolving systems-level tooling.

## EGraph

A small e-graph helper module for equality-based rewriting and optimization experiments.

## Structured compiler reporting

`diagnostics` provides a versioned, local-only reporting contract shared by the
C compiler, CLR, assembler, and build driver. `CompilationSession` owns one
compilation and `Reporter` is its clonable handle. Enter the handle explicitly
on each worker thread; context clones share the session, not a global logger.
Existing `debug` helpers are routed to that session only while its scope is
entered. Outside a reporting scope their existing behavior is unchanged.

`ReportingOptions.directory` selects a report root. Each session creates a
unique child directory containing UTF-8 `events.jsonl` and `summary.json`.
Library callers can leave the directory unset for console-only reporting.
Requested output errors are returned by session creation or `finish`; an
abandoned session records `aborted` or `crashed`, never success. Complete event
lines are flushed so a failed worker can leave useful partial evidence.

Schema version 1 uses an `EventRecord` envelope containing `compilation_id`,
monotonic `sequence`, `elapsed_ms`, `context`, and an `event` tagged by `kind`:

- `compilation_started` / `compilation_finished`: metadata and final outcome.
- `stage_started` / `stage_finished`: pass identity, duration, and outcome.
- `diagnostic`: stable code, severity, category, message, causes, notes, original
  source point (when known), and a separate compiler implementation site.
- `message`: a legacy informational/debug/warning message or error detail.
  Returned typed diagnostics are published once; legacy error details are not
  rendered a second time alongside them.
- `optimization`: algorithm, decision, reason, and named measurements.
  A `null` metric means unavailable, not zero.
- `artifact`: role and path of an input, output, or explicitly requested snapshot.

Consumers should tolerate additive fields and new event names. Durations,
session IDs, and timestamps are not deterministic comparison keys. Source
points are 1-based Unicode-scalar coordinates, not UTF-16 offsets or visual tab
widths; missing locations are `null`, not fabricated Rust/C line
numbers. Trace/snapshot output is opt-in. Reports never upload source or contact
an AI service. Diagnostic text can still contain identifiers and error details;
review reports before sharing them.
