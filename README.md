# Bloodstone

Bloodstone is a small, compiled programming language. The compiler translates
`.bls` source files into Rust and invokes `rustc` to produce native programs.
The current language supports strings, integers, generic variables, and the
built-in `println` function, plus string and integer methods:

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

Programs consist of variable assignments, expressions, and `println` calls.
Parentheses are required for function and method calls. Separate statements
with newlines or semicolons. Whitespace and `#` comments are allowed between
tokens, and strings may span multiple lines. Source files and string values
must be valid UTF-8.

Integer literals are decimal, optionally preceded by `-`. Single underscores
between digits are ignored, as in `1_000`. An unsuffixed literal uses the
smallest signed type that fits: `i8`, `i16`, `i32`, or `i64`. The suffix `s`
explicitly selects the same automatic signed sizing. The suffix `u` selects
the smallest fitting unsigned type: `u8`, `u16`, `u32`, or `u64`.

Use an explicit Rust-style suffix to select a specific width, such as `42u8`
or `-1i32`. The supported suffixes are `i8`, `i16`, `i32`, `i64`, `u8`,
`u16`, `u32`, and `u64`. A literal outside its selected type's range, a
negative unsigned literal, or an unsupported suffix is an error.

```ruby
127        # i8
128        # i16
-128s      # i8
255u       # u8
256u       # u16
42i32      # i32
```

Assign variables with `name = value`; the value can be a string, an integer,
another variable, or a method call. Names start with an ASCII letter or
underscore and continue with ASCII letters, digits, or underscores.
Variables must be assigned before use. They are generic and can be
reassigned to values of different types:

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
by a newline. Method-call results can also be passed to `println`.

Strings have a `concat` method that returns a new string without modifying the
receiver. It accepts any number of string or integer arguments; integers are
converted to strings as if by their `to_s` method. Integers also provide
`to_s()` for explicit conversion. Method calls can be nested and chained:

```ruby
message = 'Count: '.concat(1_000, '!')
println(message)                  # Count: 1000!
println(-42.to_s().concat('!'))   # -42!
```

## Development

```sh
cargo test
cargo test double_quoted_escapes
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```
