# Bloodstone

Bloodstone is a small, compiled programming language. The compiler
translates `.bls` source files into Rust and builds native programs with
the Rust toolchain. The current and only cross-compiler implementation is
**Basic**, which prioritizes clarity and ease of modification. An
optimizing **Release** implementation is planned for later.

The current language supports strings, numbers, `bool` values, generic
variables, functions, classes, the built-in `print` and `println`
functions, and string and numeric methods:

```ruby
def main()
  println('Hello world!')
end
```

Bloodstone is intended as an application language. Its future optimizing
compiler should produce performant executables, but programs should not be
expected to match the performance of code written directly in Rust. In almost
all respects, executables should be as secure as Rust code; intentional
exceptions will be documented.

See [PLANNING.md](PLANNING.md) for design direction and features that are not
yet implemented, and [TERMINOLOGY.md](TERMINOLOGY.md) for terms used in
documentation and discussions.

## Requirements

Install the Rust toolchain, including `cargo` and `rustc`. `rustc` must be on
`PATH` when compiling a Bloodstone program. Programs using
`std::time::timestamp` also require `cargo` and access to Jiff 1.1.1 through
the Cargo cache or a configured registry. Programs referencing
`each_grapheme` similarly require unicode-segmentation 1.12.0.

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

Generated Rust for programs using timestamps depends on Jiff 1.1.1 with the
`std` feature and default features disabled. Programs referencing
`each_grapheme` depend on unicode-segmentation 1.12.0. Build such programs
with Cargo rather than invoking `rustc` directly. Other generated programs
remain self-contained.

## Language

Module scope permits only function, class, and mixin declarations.
Executable statements, including variable assignments, expressions,
conditionals, loops, and `println` calls, must be inside functions or
methods. Class member defaults are declarations, not executable assignments.

An executable starts in the top-level `main` function of its main module.
`main` takes no arguments and returns `null`; its return annotation may be
omitted or written as `-> null_type`. Normal implicit-return rules apply,
so a non-null final expression or explicit non-null return is an error.
Values of type `any` returned from `main` are checked at runtime.
Command-line argument and exit-status APIs are not yet implemented.

The current CLI treats its single input file as the main module and
requires `main`, including with `--emit-rust`. The generated Rust
entrypoint performs internal runtime setup and calls Bloodstone's `main`
once.
Libraries and multi-module builds are planned, not yet supported.

Unless an example includes `def main`, it illustrates declarations or
function-body fragments rather than a complete executable. Parentheses
are required for function and method calls. Separate statements with
newlines or semicolons. Whitespace and comments are allowed between
tokens, and strings may span multiple lines. Source files and string
values must be valid UTF-8. As in Rust, source files use LF or CRLF line
endings; CRLF is one line break. Source positions count Unicode scalar
values rather than UTF-8 bytes.

`#` starts a comment that continues to the end of the line. `/#` starts
an enclosed comment, which can span multiple lines and ends at `#/` only
when the rest of that line contains whitespace or is empty. Enclosed
comments do not nest; an unterminated comment is an error. Comment markers
inside strings are treated as string content. Write `#\/` to escape the
slash and prevent a closing marker from ending an enclosed comment.

```ruby
println('hello') # a line comment
/# An enclosed comment
   can include #/ followed by more text.
   /# A commented-out enclosed comment
   #\/
#/
println('world')
```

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

Floating-point literals use decimal notation, optionally with an exponent
and an `f32` or `f64` suffix. The default type is `f64`. As in Rust, the
literal must start with a digit; underscores can appear after digits or
before exponent digits, including repeated and trailing underscores.
Values too large for their type are errors; sufficiently small values round
to zero. `f32.NAN` and `f64.NAN` provide NaN values of the corresponding
types.

```ruby
1.          # f64
1.25f32     # f32
1e3         # f64
1_2.3__4_   # f64
```

Numeric expressions support `+`, `-`, `*`, `/`, `//`, `%`, `**`, unary `+`
and `-`, and parentheses. They use Python's arithmetic precedence, including
right-associative exponentiation. Division of two integers returns `f64`;
exponentiation always returns `f64`. Integer division and remainder accept
only integers and round the quotient toward negative infinity.

Otherwise, an operation with a float returns that float's type, or the wider
float type when both operands are floats. Integers of the same signedness
produce the wider type. Signed and unsigned integers can be mixed only when
the signed type is wider; the result then uses that signed type. Integer
overflow and division by zero are runtime errors. Unary operators retain
their operand's type, so negating a nonzero unsigned value overflows.
Exponentiation requiring a complex result or overflowing `f64` is an error.
Known invalid operand types are rejected at compile time; values of type
`any` are checked at runtime.

```ruby
println((2 + 3) * 4)  # 20
println(-7 // 3)      # -3
println(-7 % 3)       # 2
println(2 ** -2)      # 0.25
```

Numeric inequalities `<`, `<=`, `>`, `>=`, and `!=` return `bool`.
They have lower precedence than arithmetic and use the same operand type
rules. When comparing an integer with a float, the integer is converted to
that float type and may round. Comparisons with NaN are false except for
`!=`, which is true. Chained comparisons are not supported.

`bool` literals are `true` and `false`. They can be printed, assigned,
rebound, and used as class member defaults.

```ruby
var enabled = true
println(enabled)
enabled = false
println(enabled)
```

Conditional blocks use Ruby-style `if`, `elif`, `else`, and `end`:

```ruby
if false
  println('never')
elif null
  println('also never')
else
  println('always')
end
```

Only `false` and `null` are falsy. Every other value is truthy.

Append `if condition` to a statement to execute it conditionally. The
condition is evaluated before the statement:

```ruby
println('ready') if enabled
```

Use `loop ... end` for an unconditional loop. `break` exits the nearest
enclosing loop, and `continue` skips to its next iteration. Both statements
must be inside a loop in the same function or closure.

```ruby
var count = 0
loop
  count = count + 1
  continue if count < 3
  println(count)
  break if count >= 5
end
```

An immediately following period belongs to an unsuffixed integer literal,
so `1.$.str()` is invalid: use `(1).$.str()` instead. A second period or a
period after a suffix can start a method call, as in `1.0.$.str()` and
`1i8.$.str()`. Rust-style float suffixes and exponents require digits after
the decimal point: write `1.0f32` or `1e3`, not `1.f32` or `1.e3`.

Assign variables with `name = value` to create an immutable binding.
Prefix declarations with `var` to allow rebinding without making the value
itself mutable. Names start with an ASCII letter or underscore and continue
with ASCII letters, digits, or underscores. A single `?` or `!` may
appear at the end of an identifier. A trailing `?` conventionally
indicates a boolean value or function; `!` often indicates side effects.
Neither convention is enforced. Since `!=` is an operator, use whitespace
to assign to a name ending in `!`, for example `ready! = true`.
Variables must be assigned before use.

```ruby
value = 1_000
println(value)
var message = 'hello'
message = 'goodbye'
println(message)
```

Types are optional: write `name: type = value` for a variable or member,
`argument: type` for a parameter, and `-> type` after a function's
parameters for its return value. Supported types are `any`, `null_type`,
`bool`, `char`, `string`, `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`,
`u64`, `f32`, `f64`, `func`, `callable`, `class`, `type`, `progression`,
`array<type>`, the
map types described below, `std::time::timestamp`, and programmer-defined
class and mixin names. Numeric values convert automatically when the
target can represent every value of the known source type exactly. For
example, `i8` converts to `i16` or `f32`, but not to `u8`. `i32` converts
to `f64` but not to `f32`. Only `any` or `null_type` accepts `null`.

`std::time::timestamp.new(second, nanosecond)` constructs an instant from
signed Unix-epoch seconds and fractional nanoseconds. Both arguments are
integers; `nanosecond` must be between -999,999,999 and 999,999,999.
Their signs may differ. Out-of-range timestamps are runtime errors.
`std::time::timestamp.parse(text)` parses a timestamp with a UTC offset
and converts it to an instant. A leap second of `:60` is accepted and
clamped to `:59`. Invalid text is a runtime error.
`std::time::timestamp.from_second(second)`, `from_millisecond(millisecond)`,
`from_microsecond(microsecond)`, and `from_nanosecond(nanosecond)` construct
an instant from an integer count of the corresponding unit since the Unix
epoch. Counts may be negative; values outside the supported range are
runtime errors. `std::time::timestamp.now()` reads the system clock.
Printing a timestamp or calling `$.str()` formats it in UTC, for example
`1970-01-01T00:00:00.5Z`. Timestamps do not retain a time zone or offset
and do not represent leap seconds.

Type names can also be used as values. Class objects describe their
instance types; mixin names describe their included-instance types. The
`type` annotation accepts these values and built-in type values. Local
variables can shadow built-in type names; use `$b`, as in `$b.i8`, to
select the built-in type explicitly. This also works in annotations and
collection type expressions such as `$b.array<$b.i8>`.
Built-in type names generally use snake_case, including in namespaces.

`progression.new(start, stop, step, endless)` describes an integer
progression. `start` is required; `stop` is exclusive, `step` defaults to
one, and a zero step is an error. Arguments can also be supplied by
keyword. Integer arguments use arithmetic's type-promotion rules; all
three exposed integer properties have the resulting type. Their static
type is `any` because `progression` does not specify an integer width.

Omitting `stop` or setting it to `null` makes the progression endless by
default; otherwise it is finite by default. An explicit `endless = false`
requires an integer `stop`. With `endless = true`, `stop` must be omitted,
`null`, or equal to `start`. The read-only `start`, `stop`, `step`, and
`endless` properties describe the progression; for an endless progression,
`stop` equals `start`, so inspect `endless` to distinguish it from an
empty finite progression. Currently only construction and these properties
are supported; indexing, length, and iteration are not yet available.

Reassignable variables, parameters, and ordinary function return values
default to `any`, which accepts any value. The executable entrypoint
instead returns `null`. An immutable variable without an annotation takes
the type of its initializer, or `any` if that type is not known. Known type
conflicts are compile errors. When a value of type `any` is assigned or
passed to a typed target, or returned from a typed function, its type is
checked at runtime. Integer-to-integer conversions from `any` are allowed
when the value fits the target range. Other numeric conversions are allowed
only when the source and target types guarantee no precision loss for any
source value, even if the actual value could be represented.

Arrays are fixed-size collections whose slots cannot be replaced. Construct
them with `[value, ...]`, read a slot with a zero-based integer index, and
call `.length()` for their size as a `u64`. Out-of-range or negative
indexes are errors. Array immutability is shallow: an object stored in an
array can still have mutable members.

Use `array<type>` to specify the type of every slot. Arrays can be nested,
for example `array<array<string>>`. A literal whose elements all have the
same known type has that element type; an empty or mixed-type literal has
element type `any`. When an array is assigned or passed to a typed array
target, its elements are checked and converted using the usual type rules,
including runtime checks for `any`. Arrays print as a bracketed list of
element representations.

An array can also be constructed with `array<expression>.new(...)`.
The expression is evaluated once to obtain a type value before the
constructor arguments are evaluated. Pass the elements as positional
arguments, or pass an array with `values = array`. Each element is checked
and converted to the specified type. A runtime-selected element type is
not propagated as a static type to callers.

```ruby
def first(values: array<i16>) -> i16
  values[0]
end

def main()
  numbers: array<i16> = [1i8, 2i8]
  println(first(numbers))
  println(numbers.length())
end
```

Maps use `map_fixed<key, value>`, `map_fixed_mut<key, value>`, or
`map_mut<key, value>`, and are written with `{key => value, ...}`. Both
types must be specified in the declaration. Keys must have a primitive
immutable type: `null_type`, `bool`, `char`, `string`, or a numeric type.
Values may use any supported type, including `any`.

`map_fixed` does not allow entries or values to change. `map_fixed_mut`
allows replacing values for existing keys, but not adding or removing keys.
`map_mut` allows adding and removing entries. Read values with a key index;
assigning to an index replaces a value in either mutable map type. On
`map_mut`, assigning to a missing key adds it. `.insert(key, value)` adds
or replaces an entry and returns the previous value, or `null` if it was
new.
`.remove(key)` removes and returns an entry, or returns `null` if the key
was absent. `.length()` returns the entry count as a `u64`. Looking up a
missing key is an error.

Arrays provide `each`, `each_index`, and `each_with_index`. Maps provide
`each`, `each_pair`, `each_key`, `each_value`, and `each_with_index`.
Each requires an `&callable` argument and returns the collection. Array
callbacks receive the element, its `u64` index, or both, respectively. Map
`each` and `each_pair` pass the key and value as separate arguments;
`each_key` and `each_value` pass one argument. Map `each_with_index` passes
a two-element `[key, value]` array and a `u64` index.

Maps are visited in insertion order. During iteration, existing values may
be replaced and entries may be removed; removed entries not yet visited
are skipped, and later callbacks see updated values. Adding a new key is an
error until all active iterations over that map finish. Iterators do not
yet return an Enumerator when called without a callback.

```ruby
numbers = [10, 20]
numbers.each_with_index() <- def $_(value, index){
  println(''.concat(index, ': ', value))
}
```

Map types can likewise be constructed with type expressions, for example
`map_mut<string, value_type>.new(...)`. Supply alternating key and value
arguments, one existing map, or `values = pairs`, where `pairs` is an
array of two-element arrays. No arguments creates an empty map. Keys and
values are checked and converted to the selected types, including on later
writes through any alias. Map key types retain the restrictions above.
Runtime type expressions are not supported in type annotations.

```ruby
def main()
  names: map_fixed<string, i8> = {'Ada' => 1i8, 'Lin' => 2i8}
  settings: map_mut<string, any> = {}
  settings.insert('enabled', true)
  println(names['Ada'])
  println(settings['enabled'])
end
```

Use `expression as type` to explicitly convert a numeric value to another
numeric type. The cast checks its value at runtime and reports an error if
it is out of range, but permits precision loss. Floating-point values
converted to integers are truncated toward zero before the range check;
non-finite values cannot be converted to integers. Float-to-float casts
preserve infinities and NaNs, and reject finite values outside the target
range. Casts bind more tightly than multiplication and addition, but less
tightly than unary operators and exponentiation. Parenthesize a cast before
calling a method on its result or using it as the left operand of `**`.

```ruby
println(3.9 as i8)          # 3
println((16777217i32 as f32).$.str())  # 16777216.0
println((1 + 2) as f64)     # 3.0
```

```ruby
def identity(value: i16) -> i16
  value
end

def main()
  var count: i16 = 1i16
  count = identity(2i16)
  println(count)
end
```

Define functions with `def` and `end`. Parameters are positional and named.
They are immutable by default. Prefix a parameter with `var`
to allow rebinding it within the function body, as in
`def replace(var value)`. This only rebinds the local parameter, not the
caller's variable. The last expression or assignment supplies the return
value, or `return` can be used explicitly.
A bare `return`, an empty body, or a final `print` or `println` returns
`null`, which prints as an empty line.

Function and method bodies may alternatively use braces, including on one
line, as in `def twice(x){ x * 2 }`. Assigning to `$_` evaluates the
right-hand side and discards its value; `$_` cannot be read as a variable.

```ruby
def greeting(name, count)
  'Hello '.concat(name, ' ', count)
end

def main()
  println(greeting('world', 2))
end
```

Function parameters and variables are local to the function. Top-level
definitions cannot be redefined and can be called before or after their
definition. Zero-argument definitions may omit the parentheses; positional
parameters may also be written without them. Arguments may be passed by
position or by name, as in `greeting(count = 2, name = 'world')`.
Positional arguments must precede keyword arguments. Parameters may have
defaults; a required positional parameter cannot follow one with a
default.

A `*name` parameter collects any remaining positional arguments into an
array, including an empty array when none remain. It works in functions,
methods, and constructors. An annotation such as
`*items: i16` applies to each collected argument; inside the function,
`items` has type `array<i16>`. Alternatively, pass an array using the
parameter name, as in `show('colors', items = ['red', 'blue'])`. Its
elements are checked and converted just like positional arguments. Passing
both positional values for the variadic parameter and its keyword argument
is an error, even if the keyword array is empty. A positional array is one
argument, not an unpacked sequence. Use `var *items` to allow rebinding the
parameter. Parameters after `*name`, or after a solitary `*`, are
keyword-only and must have defaults. Built-in functions and constructors
retain their documented argument names and behavior.

Default expressions are evaluated at call time, in parameter order, only
when the corresponding argument is omitted. They can refer to earlier
parameters, the call's `$context`, and enclosing lexical bindings. All
supplied arguments are evaluated before defaults. Collection defaults are
freshly constructed for each call. Argument unpacking at the call site is
not yet supported.

```ruby
def show(label, *items: string, suffix = '!')
  println(label)
  println(items)
  println(suffix)
end

def main()
  show('colors', 'red', 'blue')
  show(label = 'empty', suffix = '.')
end
```

A function may designate one callback parameter with `&`; its default type
is `callable`. An explicit `func` annotation restricts it to functions.
It accepts an ordinary positional or named argument, or an
expression following `<-` after the call's closing parenthesis:

```ruby
def apply(value, &callback)
  callback(value)
end

def main()
  println(apply(3) <- def $_(x){ x * 2 })
end
```

The arrow expression is evaluated after the ordinary arguments. It reserves
the designated parameter, so additional positional arguments go to
`*name` rather than filling that parameter. Supplying the callback by name
and by arrow is an error. A positional callback must be the last positional
parameter, before any `*name` or `*`; a keyword-only callback must have a
default like other keyword-only parameters. Calling with `<-` requires a
designated callback parameter and a compatible callable value.

Functions are values of type `func`. They can be stored, passed, returned,
and called through variables or other expressions. Built-ins such as
`println` and methods such as `concat` can also be saved as function
values. Functions and class values can both be used as `callable` values,
as can constructible built-in type values such as `progression` and
`array<i16>`. A `func` annotation still accepts only functions. A value
of type `type` is checked at runtime when used as a `callable`; not all
type values are constructible. Other instances are not callable.

Calling a class or constructible built-in type invokes its `new`
constructor, so `Person('Ada')` and `array<i16>(1, 2)` can be used
instead of `Person.new('Ada')` and `array<i16>.new(1, 2)`. The existing
`new` forms remain available. Calling a non-callable value is an error.
The callable is evaluated before its arguments; arguments are evaluated
in source order.

The reserved qualifier `$b` explicitly selects a built-in function or
type, such as `$b.println` or `$b.i8`. It works even when a local variable
or member shadows the bare name, and the resulting value can be stored or
passed normally. `$b` is a qualifier, not a value or assignment target.

Functions can define closures with a nested `def`. A named definition
binds its function locally and returns it; `def $_` returns an anonymous
function without creating a binding. Both forms can use braces or `end`.
Closures capture variables from their defining scope. Rebinding a captured
`var` is visible to the enclosing function and other closures sharing it.
Captured values retain their usual reference and mutability behavior.

```ruby
def multiplier(factor)
  def $_(value){ value * factor }
end

def main()
  triple = multiplier(3)
  println(triple(4))
end
```

Closures use their creation-time `$context` by default, and calls can
override it with `$context = ...`. A closure retains the default context's
`self` only if it refers to `$context`, `self`, `super`, or an `@` member,
including through nested closures. Use `self` or `@` for member access
inside a closure; bare member names do not resolve to members. Captured
values can independently retain `self`. Closures can form reference cycles,
including through recursive named closures, and cycles are not reclaimed.

```ruby
def add_one(value)
  value + 1
end

def apply(operation: func, value)
  operation(value)
end

def main()
  increment: func = add_one
  println(apply(increment, 4))
end
```

Every function receives an implicit `$context`. Its immutable `self` and
`super` members are also available as the `self` and `super` keywords.
An unbound function receives `null` for both. Calling a function with
`$context = value` explicitly forwards an existing context for that call,
overriding its default. Apart from `$b` and the forms described above,
identifiers beginning with `$` are reserved. There is currently no public
constructor for contexts.

### Exceptions

`std::base_exception` has no constructor arguments or instance members.
It has two direct branches:

```text
std::base_exception
├── std::exception
│   ├── std::argument_error
│   ├── std::arithmetic_error
│   │   ├── std::zero_division_error
│   │   └── std::overflow_error
│   ├── std::index_error
│   ├── std::io_error
│   ├── std::key_error
│   ├── std::parse_error
│   ├── std::range_error
│   └── std::type_error
├── std::signal
└── std::exit
```

The built-in name `exception` is an alias for `std::exception`.
Exceptions descending from `std::exception` take one `message` argument
of type `any`. `std::base_exception`, `std::signal`, and `std::exit`
take no constructor arguments.

Exception classes can be subclassed in Bloodstone. Standard exceptions
stringify as `<class-name>: <message>`. If a message cannot be converted
to a string, the representation uses
`exception message object could not be converted`.

Use `raise` to throw an exception. Each `catch` clause takes a type or an
array of types descended from `std::base_exception`, so
`catch exception` handles ordinary exceptions while
`catch std::base_exception` explicitly handles any exception. `break` and
`continue` are separate control flow and cannot be caught. Add `as name` to
bind the caught object. A statically known invalid type in `catch` is a
compile error; an invalid type selected dynamically is a runtime error. The
optional `else` body runs when the `try` body completes without throwing,
and `finally` runs on normal completion, exceptions, and returns.

```ruby
class ParseFailure < exception
end

def main()
  try
    raise ParseFailure.new('invalid input')
  catch [ParseFailure, std::io_error] as problem
    println(problem)
  else
    println('success')
  finally
    println('finished')
  end
end
```

Arithmetic failures are raised as `std::arithmetic_error`,
`std::zero_division_error`, or `std::overflow_error`. Timestamp parsing
and range failures are raised as `std::parse_error` or
`std::range_error`. File I/O failures are raised as `std::io_error`.

Classes use `class` and `end`. Assignments in the class body declare
immutable per-instance members and defaults. Prefix declarations with `var`
to allow reassignment. Defaults must be string, numeric, boolean, or `null`
literals, function references, or arrays of these values. These
declarations are processed at compile time. The only other permitted
class-body statements are method definitions, `include` directives, and
`metaclass` blocks.

```ruby
class Person
  var name = 'anonymous'

  def init(name)
    @name = name
  end

  def greeting()
    'Hello '.concat(name)
  end
end

def main()
  person = Person.new('Ada')
  println(person.name)
  person.name = 'Grace'
  println(person.greeting())
end
```

`ClassName.new(...)` creates an instance and calls `init(...)` if it is
defined. Without `init`, `new()` takes no arguments. Instances are
references, so assigning one to another variable shares the same instance.
Reference cycles are not currently reclaimed.

Classes can inherit from one programmer-defined class with
`class Employee < Person`. Subclasses inherit fields, methods, and `init`;
their methods override inherited methods, and method calls dispatch to the
most-derived implementation. A subclass instance can be used where its
parent type is expected. Built-in types cannot be inherited, except for the
exception hierarchy described above. `exception` is an alias for
`std::exception`.

Members are accessed directly as `instance.name` or
`instance.name = value`; they must have been declared in the class body
and must be declared with `var` to allow writes. Inside an instance method,
write mutable members with `@name = value`; reads can use `@name` or bare
member names when no local variable shadows them. Local variables and
parameters take precedence for bare reads. `self` refers to the current
instance; calls like `method()` resolve to an instance method before a
top-level function. `super.method()` starts method lookup at the parent of
the class where the executing method was defined, while keeping the same
receiver.

Methods are function-valued members. Accessing `instance.method` returns
a function bound to that instance, preserving the method's `super` lookup
origin. Accessing an instance method as `ClassName.method` returns it
unbound. Class-side method values are bound to their receiving class.
Explicitly forwarding another `$context` changes both `self` and `super`
for that invocation. Implicit member references are validated where the
method is defined and use the forwarded receiver when called.

```ruby
class Runner
  name = 'runner'
  def run(callback: func)
    callback($context = $context)
  end
end

def describe()
  self.name
end

def main()
  runner = Runner.new()
  bound_run = runner.run
  println(bound_run(describe))
end
```

Instance fields can also contain functions; reading one returns the stored
value without automatically rebinding it. Saving a bound method in an
instance that it references can create a reference cycle.

Class-side methods and members are declared in a `metaclass` block or with
`def class.name(...)` in the class body. In a `metaclass` block, bare
method definitions are class-side methods, and `self.name = value` declares
a class-side member. A hierarchy method is defined with
`def class.class.name(...)` and inherited by subclasses. Class-side methods
are inherited as well, and `self` inside them refers to the class receiving
the call.

Class-side members default to immutable and use the same literal defaults
and `var` mutability rule as instance members. Each class has its own
class-side member storage, initialized from inherited defaults; writes to
one class do not change a subclass's value. Prefix a member declaration
with `class.class.` to make it hierarchy-shared instead. Such a member has
one storage slot shared by that class and its descendants. Class-side
members can be read and written as `ClassName.name`; inside class-side
methods, `self.name` accesses the receiving class's member. Class-side
`super.method()` follows the same definition-site lookup rule as instance
`super`.

Mixins are declared with `mixin` and `end`; their bodies may contain member
declarations, methods, and nested mixins. Including a mixin in a class adds
its methods and fields to the instance side.
Including one inside a `metaclass` block adds its methods and fields to the
class side. Mixins can be included in either or both places.

The class's own methods take precedence over included mixins. Among mixins,
the most recently included mixin takes precedence, followed by earlier
mixins; superclass methods are searched afterward. Inside a mixin method,
`super.method()` continues searching after that mixin. Mixin fields use the
same literal defaults and `var` mutability rules as class fields.
Instance-side mixin fields are initialized for each new object; class-side
mixin fields have separate storage for each class. A mixin field name that
conflicts with a member already defined on the target class is an error.
An instance field cannot share a name with an instance method. Different
kinds of class-object members cannot share a name, including inherited
names. Method overrides and mixin method precedence still apply. The
constructor name `new` is reserved on the class object.

Class definitions and their members are fixed; nested class definitions
are not supported.

The default string type is immutable. Strings use Ruby-style single or double
quotes:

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

`print(*values)` and `println(*lines)` print to standard output and return
`null`. `print` writes its values without separators; with no values it
does nothing. `println` writes each value followed by a newline; with no
values it writes one newline. A value containing newlines can therefore
produce multiple display lines.

As with other variadic parameters, an array can be supplied by keyword,
for example `println(lines = ['first', 'second'])`. An empty keyword array
has the same effect as no arguments. A positional array is printed as one
value, not unpacked. When standard output is a terminal, output is
line-buffered, and `print` explicitly flushes once after each nonempty
call. When output is redirected, `print` does not explicitly flush; the
underlying stream may still flush for other reasons.

`std::file::open(path, io_mode)` opens a file for writing. The modes `w`,
`a`, and `x` create or truncate, create or append, and create exclusively,
respectively. Add `t` for text (the default) or `b` for binary output.
Other modes, including `+` modes, are not supported yet.

Text files provide `print` and `println` methods with the same argument
behavior as the standard-output functions. Text is written as UTF-8
without a byte-order mark. Binary files provide `write(bytes)`, which
accepts an array of `i8` and `u8` values, including mixed or empty arrays.
Signed values are written as their raw 8-bit representations. Other values
are rejected before any bytes are written. `write` returns `null`; an I/O
error may leave a partial write. Text methods on binary files and `write`
on text files raise `std::io_error`.

All file objects provide
`close()`, `open?()`, and `closed?()`. Closing is idempotent; writing to a
closed file raises an `std::io_error`. An optional callback can be supplied
with
`<-`; the file is closed when the callback finishes, and `open` returns the
callback's value. Without a callback, `open` returns the open file object,
which callers should close explicitly.

Strings have a `concat` method that returns a new string without modifying the
receiver. It accepts any number of string or numeric arguments; values are
converted to strings through their `$.str` method. Use `value.$.str()` for
explicit conversion and `value.$.repr()` for a source-like representation.
For built-in values, `repr` preserves the value and numeric type when
practical. Strings are quoted and escaped. When a class does not define a
particular hook, that hook returns `#<ClassName>`, a diagnostic representation
that is not round-trippable source. Round-tripping is a goal, not a guarantee
for every value. Floating-point values use Rust's debug format for printing
and conversion: `1.0` prints as `1.0`, and scientific notation may be used.
Special methods are defined in a class with `def $.str()` or `def $.repr()`.
Method calls can be nested and chained:

```ruby
message = 'Count: '.concat(1_000, '!')
println(message)                  # Count: 1000!
println((-42).$.str().concat('!')) # -42!
println('hello'.$.repr())          # "hello"
```

Strings also provide `each_char` and `each_grapheme`. Each requires a
callback and returns the original string. `each_char` passes one `char`
per Unicode scalar value, excluding surrogate code points. A `char`
converts to a string containing that scalar; its `$.repr()` is a
diagnostic representation. There is not yet a character literal or
constructor.

`each_grapheme` passes strings containing extended grapheme clusters,
using the Unicode 16.0 segmentation rules. A cluster can contain multiple
scalar values, such as a letter followed by a combining mark or an emoji
sequence. Empty strings invoke neither callback. These methods do not
normalize text and do not rule out additional string-processing APIs.

```ruby
'é'.each_char() <- def $_(value: char){ println(value) }
'é'.each_grapheme() <- def $_(value: string){ println(value) }
```

Strings also provide `fmt`, which returns a new string using a runtime
template. `{}` selects successive positional arguments, `{0}` selects a
zero-based positional argument, and `{name}` selects a value from the
optional keyword-only `kwargs` map. All map keys must be strings; map
values and positional arguments may have any type. Values are converted
using `$.str()`.

```ruby
message = 'Hello, {}! You have {count} messages.'.fmt(
  'Ada', kwargs = {'count' => 3}
)
println(message) # Hello, Ada! You have 3 messages.
println('{{{0}}} {0}'.fmt('x')) # {x} x
```

Use `{{` and `}}` for literal braces. Automatic and explicit positional
fields cannot be mixed, but either can be combined with named fields.
Names use Bloodstone identifier syntax. Unused arguments and map entries
are allowed. Missing values, malformed fields, non-string map keys, and
mixing positional numbering modes are errors. Format specifiers,
attribute and index lookups, and implicit local-variable capture are not
supported.

The name `kwargs` is a convention for an explicit string-keyed map, not a
reserved word or a mechanism for collecting arbitrary keyword arguments.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md) for setup, testing, formatting,
linting, and contribution guidance.

## License

Bloodstone is licensed under the [BSD 2-Clause License](LICENSE), except
that `src/runtime.rs` and `src/numeric.rs` are licensed under
[0BSD](LICENSE-0BSD).

Bloodstone-authored code included in compiler output, including runtime
code and generated boilerplate, is also licensed under 0BSD. This does not
change the license of the user's program or of any third-party code.
Distributing generated programs does not require a Bloodstone license notice,
though third-party components may have their own requirements.
