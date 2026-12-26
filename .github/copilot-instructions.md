# Bloodstone Repository Instructions

Bloodstone compiles `.bls` source to Rust, then invokes `rustc` to produce
native executables. The current cross-compiler is Basic, prioritizing clarity
and ease of modification; a performance-focused Release implementation is
planned. `src/lib.rs` parses and validates source and generates a self-contained
Rust program; `src/main.rs` provides the CLI and runs `rustc`. The generated
program does not depend on the compiler at runtime.

The grammar supports generic variables, Ruby-style functions and classes,
and built-in `println` calls with strings, numbers, or objects.
Integer suffixes choose explicit types or automatic signed/unsigned sizing;
unsuffixed floats default to `f64`. An immediate period after an unsuffixed
integer starts a float, so use `(1).to_s()` instead of `1.to_s()`. Variables
are validated in source order and emitted as shadowed Rust bindings. Bindings
are immutable by default; `var` marks rebindable variables, parameters, and
members. Generic function arguments, return values, and class instances use
the generated runtime in `src/runtime.rs`, embedded when needed.
Instances use shared references; their fixed fields are declared by
literal-valued class-body assignments, with `var` marking mutable fields.
Inside methods `@field` writes a mutable member; reads may omit `@` when no
local shadows it. Functions and methods have local scope and implicit
returns. Float printing uses Rust debug format.
See README.md for supported syntax and limitations, and PLANNING.md for
future design direction.
Parser tests exercise literals and errors; `tests/cli.rs` compiles and
executes real programs to verify code generation and the CLI.

- Build: `cargo build`.
- Test: `cargo test`; run a single test with, for example,
  `cargo test double_quoted_escapes`.
- Format: `cargo fmt --check` and `rustfmt --check src/runtime.rs`.
- Lint: `cargo clippy --all-targets -- -D warnings`.
- Compile a program with `cargo run -- path/to/program.bls`; use `-o PATH`
  for its executable or `--emit-rust` to print the generated Rust instead.

See [../CONTRIBUTING.md](../CONTRIBUTING.md) for the contributor guide.

