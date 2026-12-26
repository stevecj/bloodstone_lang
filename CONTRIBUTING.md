# Contributing to Bloodstone

Thank you for helping improve Bloodstone. This guide covers the
repository setup and development workflow.

## Code of Conduct
Basically, be decent and respectful to all.

## Getting started

Install the Rust toolchain, including `cargo` and `rustc`. Add `rustc`
to `PATH` if it is not already available.

From the repository root, build the compiler with:

```sh
cargo build
```

## Project layout

- `src/lib.rs` parses and validates source and generates a self-contained
  Rust program.
- `src/main.rs` implements the CLI and invokes `rustc`.
- `src/runtime.rs` contains the generated runtime used by generic values
  and class instances.
- `src/basic.rs`, `src/typecheck.rs`, and `src/arguments.rs` implement
  compiler behavior.
- `tests/cli.rs` compiles and runs complete programs to verify code
  generation and the CLI.
- `examples/` contains sample Bloodstone programs.

See [README.md](README.md) for the supported language syntax and
[PLANNING.md](PLANNING.md) for future design direction.

## Making changes

Small, focused changes are preferred. Before larger changes, open or
review an issue in https://github.com/stevecj/bloodstone\_lang/issues
or start a discussion in
https://github.com/stevecj/bloodstone\_lang/discussions and consider
whether the design affects the language specification or future plans.

Keep code changes consistent with the existing implementation. Update
tests and directly relevant documentation alongside behavior changes.
Do not update [PLANNING.md](PLANNING.md) for behavior that is already
implemented.

## Building and running

Build the compiler:

```sh
cargo build
```

Compile and run a Bloodstone program:

```sh
cargo run -- path/to/program.bls
```

Use `-o PATH` to choose the executable output path, or `--emit-rust` to
print generated Rust instead of compiling it.

## Testing

Run the full test suite:

```sh
cargo test
```

Run one test by name:

```sh
cargo test double_quoted_escapes
```

For parser changes, add or update focused parser tests. For code
generation or CLI behavior, add or update cases in `tests/cli.rs`.

## Formatting and linting

Check Rust formatting:

```sh
cargo fmt --check
```

Check the standalone runtime source with Rustfmt:

```sh
rustfmt --check src/runtime.rs
```

Run Clippy across all targets:

```sh
cargo clippy --all-targets -- -D warnings
```

## Documentation

Wrap Markdown lines at approximately 75 characters when editing
documentation that will be committed. Literal command examples, URLs,
code blocks, and tables are reasonable exceptions.

Update [README.md](README.md) for supported syntax, usage, or
user-facing behavior. Keep speculative or not-yet-implemented language
design in [PLANNING.md](PLANNING.md).

## AI Policy

Unlimited use of AI is allowed, so long as the quality of submissions is
good.

## Pull requests

Before submitting a pull request:

- Run the relevant tests and formatting checks.
- Explain the user-visible behavior or implementation change.
- Include test coverage for fixes and new behavior.
- Note any unfinished work or known limitations.

### Commit messages
- In the commit message for any commit that was AI-assisted, indicate
  that, e.g., by asking your AI agent to perform the commit.

## Reporting issues

https://github.com/stevecj/bloodstone\_lang/issues

https://github.com/stevecj/bloodstone\_lang/discussions

## Contact

Steve Jorgensen

stevej@stevej.name

https://github.com/stevecj
