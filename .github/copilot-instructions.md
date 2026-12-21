# Bloodstone Repository Instructions

Bloodstone compiles `.bls` source to Rust, then invokes `rustc` to produce
native executables. `src/lib.rs` parses and validates source and generates a
self-contained Rust program; `src/main.rs` provides the CLI and runs `rustc`.
The generated program does not depend on the compiler at runtime.

The current grammar supports generic variable assignments and built-in
`println` calls with strings or signed and unsigned 8- to 64-bit integers.
Integer suffixes choose explicit types or automatic signed/unsigned sizing;
code generation emits the selected Rust type. Variables are validated in
source order and emitted as shadowed Rust bindings so their types can change.
Expressions include string `concat` and integer `to_s`
method calls; string bindings are cloned when read to preserve value
semantics. Strings have Ruby-style single- and double-quote escape rules but
must be valid UTF-8. See README.md for supported syntax and limitations.
Parser tests exercise literals and errors; `tests/cli.rs` compiles and
executes real programs to verify code generation and the CLI.

- Build: `cargo build`.
- Test: `cargo test`; run a single test with, for example,
  `cargo test double_quoted_escapes`.
- Format: `cargo fmt --check`.
- Lint: `cargo clippy --all-targets -- -D warnings`.
- Compile a program with `cargo run -- path/to/program.bls`; use `-o PATH`
  for its executable or `--emit-rust` to print the generated Rust instead.

