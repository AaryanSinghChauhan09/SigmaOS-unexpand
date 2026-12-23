# unexpand

Convert blanks in each FILE to tabs, writing to standard output
(unexpand(1)-compatible).

- **Category:** system
- **Engine:** unexpand
- **Tier:** 2
- **Language:** Rust
- **Provides:** `unexpand`, `blank-to-tab-conversion`

## Usage

```sh
unexpand [OPTION]... [FILE]...
```

Options:

- `-a, --all` — convert all blanks, instead of just initial blanks
- `--first-only` — convert only leading sequences of blanks (overrides -a)
- `-t, --tabs=N` — have tabs N characters apart instead of 8 (enables -a)
- `-t, --tabs=LIST` — comma separated list of tab positions; the last
  position may be prefixed with `/` (tab size after the last stop) or
  `+` (increment aligned to the last stop)
- `--help`, `--version`

Bare digit/comma arguments (e.g. `-4,8`) also specify tab stops
without enabling `-a`. With no FILE, or when FILE is `-`, read
standard input. Options may appear after operands. Output and
diagnostics are byte-identical to the reference implementation where
applicable.

Part of the [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS)
multi-repository component ecosystem.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Contract

This component declares its interface in `COMPONENT.toml`:

- `provides` — capabilities other components may depend on
- `depends_on` — component names this component requires

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).

## What's next

- Declared next milestone: Stream inputs incrementally to bound memory on huge files
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers
