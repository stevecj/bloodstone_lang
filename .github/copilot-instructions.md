# Bloodstone Repository Instructions

Bloodstone compiles `.bls` source to Rust, then invokes `rustc` to produce
native executables. `src/lib.rs` parses and validates source and generates a
self-contained Rust program; `src/main.rs` provides the CLI and runs `rustc`.
The generated program does not depend on the compiler at runtime.

The current grammar supports generic variable assignments and built-in
`println` calls with strings, fixed-width integers, or `f32`/`f64` floats.
Integer suffixes choose explicit types or automatic signed/unsigned sizing;
unsuffixed floats default to `f64`. An immediate period after an unsuffixed
integer starts a float, so use `(1).to_s()` instead of `1.to_s()`. Variables
are validated in source order and emitted as shadowed Rust bindings so their
types can change. Expressions include string `concat` and numeric `to_s`;
float conversion and printing use Rust debug formatting. String bindings are
cloned when read to preserve value semantics. Strings have Ruby-style single-
and double-quote escape rules but must be valid UTF-8. See README.md for
supported syntax and limitations.
Parser tests exercise literals and errors; `tests/cli.rs` compiles and
executes real programs to verify code generation and the CLI.

- Build: `cargo build`.
- Test: `cargo test`; run a single test with, for example,
  `cargo test double_quoted_escapes`.
- Format: `cargo fmt --check`.
- Lint: `cargo clippy --all-targets -- -D warnings`.
- Compile a program with `cargo run -- path/to/program.bls`; use `-o PATH`
  for its executable or `--emit-rust` to print the generated Rust instead.

