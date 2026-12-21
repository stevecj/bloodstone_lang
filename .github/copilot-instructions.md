# Bloodstone Repository Instructions

Bloodstone compiles `.bls` source to Rust, then invokes `rustc` to produce
native executables. `src/lib.rs` parses and validates source and generates a
self-contained Rust program; `src/main.rs` provides the CLI and runs `rustc`.
The generated program does not depend on the compiler at runtime.

The grammar supports generic variables, top-level Ruby-style functions, and
built-in `println` calls with strings, integers, or `f32`/`f64` floats.
Integer suffixes choose explicit types or automatic signed/unsigned sizing;
unsuffixed floats default to `f64`. An immediate period after an unsuffixed
integer starts a float, so use `(1).to_s()` instead of `1.to_s()`. Variables
are validated in source order and emitted as shadowed Rust bindings. Generic
function arguments and return values use the generated `BloodstoneValue`
runtime in `src/runtime.rs`, which is embedded into generated Rust when
needed. Functions have local scope and implicit returns. Expressions include
string `concat` and numeric `to_s`; float printing uses Rust debug format.
String bindings are cloned when read to preserve value semantics. See
README.md for supported syntax, string escapes, and limitations.
Parser tests exercise literals and errors; `tests/cli.rs` compiles and
executes real programs to verify code generation and the CLI.

- Build: `cargo build`.
- Test: `cargo test`; run a single test with, for example,
  `cargo test double_quoted_escapes`.
- Format: `cargo fmt --check`.
- Lint: `cargo clippy --all-targets -- -D warnings`.
- Compile a program with `cargo run -- path/to/program.bls`; use `-o PATH`
  for its executable or `--emit-rust` to print the generated Rust instead.

