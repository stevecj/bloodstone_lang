# Bloodstone Repository Instructions

Bloodstone compiles `.bls` source to Rust, then invokes `rustc` to produce
native executables. `src/lib.rs` parses and validates source and generates a
self-contained Rust program; `src/main.rs` provides the CLI and runs `rustc`.
The generated program does not depend on the compiler at runtime.

The current grammar supports string arguments to built-in `println` calls.
Strings have Ruby-style single- and double-quote escape rules but must be
valid UTF-8. See README.md for supported escapes and language limitations.
Parser tests exercise literal semantics and errors; `tests/cli.rs` compiles
and executes real programs to verify the generated Rust and CLI behavior.

- Build: `cargo build`.
- Test: `cargo test`; run a single test with, for example,
  `cargo test double_quoted_escapes`.
- Format: `cargo fmt --check`.
- Lint: `cargo clippy --all-targets -- -D warnings`.
- Compile a program with `cargo run -- path/to/program.bls`; use `-o PATH`
  for its executable or `--emit-rust` to print the generated Rust instead.

