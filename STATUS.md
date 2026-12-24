# SigmaOS-unexpand — Current Working & Connection Status

## Component

- **Name:** SigmaOS-unexpand
- **Description:** Convert blanks to tabs with configurable tab stops (GNU unexpand-compatible)
- **Manifest:** `COMPONENT.toml`
- **Agent rules:** `AGENTS.md`

## Working status

- Implementation: Rust crate (`src/lib.rs` + `src/main.rs`), real working code — no stubs.
- Verification gates: `cargo build`, `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`.
- Tests: AAA-pattern integration tests under `tests/`; where the component mirrors a standard Unix tool, output is verified byte-identical against the reference implementation.

## Contract

- Provides:  `unexpand`, `blank-to-tab-conversion`
- Depends on:  
- Interconnect hook: `tools-sigmaos.sh`

## Connection status

- Part of the SigmaOS multi-repository component ecosystem; single `main` branch per repository.
- Cross-component wiring is declared in `COMPONENT.toml` ([contract] provides/depends_on) and exercised through `tools-sigmaos.sh`.
- Gaps and next milestones are tracked in `COMPONENT.toml` ([maturity]) and the project wiki.

## AI agent rules for future development

See `AGENTS.md` — it is the authoritative rule set (build/test gates, no-unsafe, AAA tests,
GPL-3.0-or-later, SigmaOS identity, no upstream references, fail-fast, secure defaults).

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Implemented`
- **Next milestone:** Stream inputs incrementally to bound memory on huge files
- **Test evidence:** Faithful port of GNU unexpand.c pending-blank algorithm + expand-common.c tab stops (/extend, +increment, -a/--first-only, digit+comma accumulation). getopt permutation, multi-error tab-spec diagnostics, quotef filename quoting, per-file error continuation, write-error handling. 16 integration tests; 500-case differential fuzz vs GNU unexpand 9.4: 0 diffs; option/error surface byte-identical
- Declared next milestone: Stream inputs incrementally to bound memory on huge files
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
