# Bloodstone

Bloodstone is a small, compiled programming language. The compiler translates
`.bls` source files into Rust and invokes `rustc` to produce native programs.
The current language supports strings, integers, generic variables, and the
built-in `println` function:

```ruby
println('Hello world!')
```

## Requirements

Install the Rust toolchain, including `cargo` and `rustc`. `rustc` must be on
`PATH` when compiling a Bloodstone program.

## Usage

```sh
cargo build
target/debug/bloodstone examples/hello.bls
./examples/hello
```

By default, the executable is written alongside the source file, without the
`.bls` extension. Use `-o PATH` to specify another output path. Use
`--emit-rust` to write the generated Rust source to standard output instead
of compiling it.

## Language

Programs consist of variable assignments and `println` calls. Parentheses are
required for calls. Separate statements with newlines or semicolons.
Whitespace and `#` comments are allowed between tokens, and strings may span
multiple lines. Source files and string values must be valid UTF-8.

An integer is a signed 64-bit value written in decimal, optionally preceded
by `-`. Single underscores between digits are ignored, as in `1_000`.
Literals outside the range -9,223,372,036,854,775,808 through
9,223,372,036,854,775,807 are errors.

Assign variables with `name = value`; the value can be a string, an integer,
or another variable. Names start with an ASCII letter or underscore and
continue with ASCII letters, digits, or underscores. Variables must be
assigned before use. They are generic and can be reassigned to values of
different types:

```ruby
value = 1_000
println(value)
value = 'hello'
println(value)
```

Strings use Ruby-style single or double quotes:

- In single-quoted strings, `\\` represents a backslash and `\'` a single
  quote. Other backslashes are preserved.
- Double-quoted strings support `\\`, `\"`, `\n`, `\r`, `\t`, `\f`, `\v`,
  `\a`, `\b`, `\e`, and `\s`, as well as `\x` byte escapes (one or two hex
  digits), octal byte escapes (one to three digits), `\uFFFF`, and
  `\u{...}` Unicode escapes. Braced Unicode escapes accept multiple
  whitespace-separated code points. A backslash followed by a newline is
  removed. For other escaped characters, the backslash is removed.
- Byte escapes may be combined to encode UTF-8, but the resulting string
  must be valid UTF-8. Malformed numeric escapes and invalid Unicode code
  points are errors.
- Interpolation and control/meta escapes are not yet supported; attempts to
  use them are errors. Escape `#` in double-quoted strings to write a
  literal interpolation marker, for example `"\#{name}"`.

`println` takes one string, integer, or variable and prints its value followed
by a newline.

## Development

```sh
cargo test
cargo test double_quoted_escapes
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```
