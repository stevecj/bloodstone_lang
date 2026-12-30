# Bloodstone design plans

This document records design direction and ideas that are not necessarily
implemented yet. See [README.md](README.md) for the current language.
For terms used in documentation and discussions, see
[TERMINOLOGY.md](TERMINOLOGY.md).

## Compiler implementations

Bloodstone currently has only the **Basic** cross-compiler implementation.
It prioritizes clarity of intent and ease of modification and enhancement.
A separate **Release** implementation will be introduced later to optimize
generated code for performance.

The current Basic implementation emits Rust directly and uses a dynamic
value runtime where needed. It uses shared, single-threaded references for
class instances; it does not yet support concurrency. Some primitive values
are emitted as native Rust values. These choices do not imply that the
Release implementation will use the same representations.

Both target an application language, not a systems language. Release should
produce executables with good performance, but Bloodstone programs should
not be expected to perform as well as programs written directly in Rust.

In almost all respects, Bloodstone executables should be as secure as code
written directly in Rust. Any intentional exceptions will be clearly
documented.

## Values and variables

Prefer immutable native and standard-library types. A mutable type's name
should make its mutability obvious. The default string type is immutable.

Use `_mut` as the suffix for native types with mutable counterparts. The
unsuffixed type does not allow its member values to be replaced; the `_mut`
type allows the replacements that make sense for that type, though some
members may remain non-replaceable. This is shallow immutability: it does
not determine whether referenced values can be mutated, and it is
independent of whether a variable can be rebound. For programmer-defined
classes, recommend the corresponding `Mut` suffix, such as `Point` and
`PointMut`.

Use `array` and `array_mut` for fixed-size collections, and `vect` and
`vect_mut` for variable-size collections. In either pair, the unsuffixed
type does not allow replacing elements; the `_mut` type allows element
replacement. The fixed-size array's number of slots cannot change, while
the vector's size may change through type-appropriate operations on its
mutable form. Mutating a value stored in an element is separate from
replacing that element.

Primitive collections should use compact, specialized storage when a
slot's type permits it. In particular, numeric elements should be stored
as their native numeric type rather than as individually wrapped dynamic
values. This applies when the slot type is known at runtime as well as
when it is known at compile time. Specialized storage must preserve the
same type checks, conversions, and collection behavior as other storage.
The Basic runtime stores homogeneous numeric arrays and numeric-typed map
keys and values in specialized vectors; other slots use dynamic values.

Variables will optionally have type definitions. Assigning a value to a
typeless variable will automatically wrap it if it is not already wrapped;
assigning a wrapped value to a typed variable will automatically unwrap it.

Consider a way to construct function contexts explicitly, particularly for
unit tests. The syntax, validation, and interaction with `super` remain to
be designed. Context members are currently immutable.

## Ranges and progressions

Separate a range of ordered values from a progression that visits values
in a particular order. A range describes bounds and membership; its
values need not be iterable. A progression describes a starting value,
a step, and an optional stopping condition. An iterable range may produce
a progression, but whether ranges themselves should be directly iterable
remains open. An integer progression with a step larger than one can skip
values that lie within its bounds. For a bounded range, the lower bound
must not exceed the upper bound; descending order belongs to progressions,
not to range bounds.

The current built-in `progression` supports integer construction and
read-only `start`, `stop`, `step`, and `endless` properties, but does not
yet support iteration, indexing, or length. Its finite stop is exclusive.
An endless progression exposes its start as its stop; `endless` must be
checked to distinguish it from an empty finite progression. The integer
properties are statically `any` because their widths vary. See the README
for the current constructor and numeric conversion rules. The name and
representation may evolve as non-integer values are supported.

For finite progressions, validate direction when the endpoint ordering
and step direction can be determined: a positive step must not point
away from a smaller stop, nor a negative step from a larger stop. Equal
endpoints can describe an empty finite progression. This check is not yet
implemented for integers. When direction cannot be checked, correct use
is the programmer's responsibility.

An optional step direction capability should preferably return enum values
such as `increasing`, `decreasing`, `zero`, and `unknown`. Treat `unknown`
the same as a type that does not expose a direction. A known-zero step is
allowed for an endless progression, producing a repeated value, but not
for a finite one. This includes integer zero, which the current
constructor rejects even for endless progressions. The enum and its
protocol need design. Direction must be meaningful
relative to the endpoint ordering; it cannot by itself guarantee progress
or termination.

Support for non-numeric progressions needs a way to advance values
without requiring addition. A successor operation could support forward
iteration, while reverse iteration requires a predecessor or equivalent.
The relationship between a step, repeated successor operations, custom
increment operations, endpoint comparison, and exception handling remains
open. Define contracts for monotonicity, stalling, overflow, and failures;
even strictly advancing values can approach a bound without reaching it.

A progression could expose a bounds range, which is not generally an
equivalent set of visited values. For example, a descending progression
starting at `5`, with exclusive stop `1` and step `-2`, visits `5` and
`3`, while its bounds `(1, 5]` also contain other values. Swapping bounds
for a descending progression must also swap endpoint inclusivity. Empty
and endless progressions need explicit conversion rules, including how
unbounded ranges are represented.

For operations requiring total ordering, reject NaN rather than pretending
it has an order, including in range bounds and membership queries.
Ordinary numeric comparisons retain their existing IEEE behavior. Define
which operations require total ordering, how orderability is expressed for
user types, and how signed zero and infinities behave. Bloodstone currently
reports runtime errors; see the README for the current scope of exception
handling.

Consider Ruby-like range literals: `a..b` includes both endpoints and
`a...b` excludes the upper endpoint. The literal's resulting type,
precedence, open-ended and exclusive-lower-bound forms, and whether both
forms are wanted remain open. The lexer must distinguish `1..5` from a
float without breaking existing literals such as `1.`.

Also decide how empty ranges are represented, whether bounds ranges must
be tight, and how inclusivity interacts with progressions. Iteration
protocols, finite and endless indexing and length, membership semantics,
type parameters and static property types, mutable endpoints, equality,
and the behavior of user-defined stepping operations remain open.

## Loop control

The Basic compiler implements `loop ... end`, with `break` and `continue`
targeting the nearest enclosing loop in the same function or closure.
Named transfers to an outer loop remain tentative. Bloodstone is expected
to use iterator methods that invoke closures, so such transfers would cross
callback boundaries. Define how they propagate through iterator methods,
remain distinct from exceptions, and interact with cleanup before committing
to the feature.

## Exceptions

Exception handling is implemented; see the README for the current behavior.
Once warnings are implemented, warn when a dynamically evaluated value
supplied to `catch` is not a `std::base_exception` type, whether supplied
directly or as an array element. Also warn when converting a standard
exception's message fails and the fallback text is used.

Consider a `signal` subclass of `std::base_exception` for operating-system
signals.

## String interpolation and deferred rendering

Consider two forms of interpolated strings, both provisional. A lowercase
`f` prefix would evaluate embedded expressions and produce a string
immediately, with Ruby-like interpolation. Format specifiers would be
deferred until they are designed for `string.fmt`. The interpolation
syntax and its relationship to existing string escapes remain open.

An uppercase `F` prefix would evaluate embedded expressions and capture
their current values immediately, but defer the final string construction
until `$.str()` is called. The resulting string would be cached for later
reuse. One intended use is logging: a disabled log entry could avoid
rendering an expensive value, such as a SQL object tree.

To preserve captured values, known deeply immutable values could be shared;
potentially mutable values could use a fast snapshot or be converted to
strings immediately as a fallback. A future class hook could advertise and
provide a fast snapshot, but its contract and safety remain to be designed.
Shallow immutability or cloning a shared reference is not sufficient if
reachable state can change. Also, a `$.str` method can depend on external
state, so snapshotting an object alone does not necessarily preserve what
its string representation would have been at capture time.

This design has costs even if the message is never rendered: expressions
and snapshot operations run at construction, and fallback conversion may
perform the expensive work immediately. Building SQL inside an embedded
expression would likewise run immediately; deferral would require
capturing a value whose conversion constructs the SQL. Compare this design
with explicit log-level guards or lazy callbacks before committing to it.

The deferred value's type and interaction with APIs expecting `string`,
the timing of side effects and errors, snapshot guarantees, concurrency,
and cache behavior on failure remain open. Decide whether and how to
support format specifiers, and define the interpolation grammar, before
finalizing either form.

## Functions and closures

When additional read-compatible sequence types are supported as keyword
arguments for variadic parameters, snapshot inputs whose length can change.
Fixed-size inputs with replaceable slots should remain live views when their
element-type guarantees satisfy the parameter without conversion or
per-read validation. Otherwise, eagerly validate and convert to a snapshot.
If positional-only parameters are introduced, allow variadic parameters to
opt out of keyword binding using the same positional-only mechanism.
Consider a compiler warning when an unintended snapshot can be detected
statically. Defer that warning until compiler warning conventions, including
ways to suppress individual warnings, have been designed.

Allow a `def` inside a function or method to create a closure. A function
definition returns the function it defines. A named definition also binds
that function to its name; `def $_` creates an anonymous function without
binding it. Assignment to `$_` evaluates the right-hand side and discards
the result without creating a binding.

Function bodies can use either `end` or braces. An opening brace may
immediately follow the closing parenthesis of the parameter list:

```ruby
double = def $_(x){ x * 2 }
```

Both body forms use the same function and closure semantics. The brace form
also applies to named functions and methods.

Closures capture lexical bindings. Captured `var` bindings are shared with
the enclosing function and other closures, while immutable bindings retain
their values. A closure uses the `$context` in which it is created as its
default `$context` argument. A closure retains a reference to `self` if
`$context`, `self`, or `super` is referred to within the closure; otherwise
its default context does not retain `self`. Explicitly passing `$context`
overrides the default for that call. Within a closure, member access must
use `self` or an `@` prefix; an `@` access counts as a reference to
`self`. Captured values can independently retain `self`, even when the
closure does not retain it through its default context.

## Date and time

Date and time functionality will be exposed under `std::time`, keeping
these names out of the global namespace. Core date and time values will be
language primitives despite their qualified names: the compiler may use
specialized representations and operations rather than ordinary class
wrappers. Their implementation representation is not part of the source
contract.

The type model should distinguish a calendar date, a wall-clock time, a
local date-time, an instant (`Timestamp`), a date-time with a fixed UTC
offset (`OffsetDateTime`), and a date-time associated with a named time
zone (`ZonedDateTime`). These names illustrate the concepts; the exact type
set and names remain open. A timestamp identifies an instant and does not
retain the input offset or time zone. An offset date-time retains both an
instant and its fixed offset; the offset does not identify a named zone or
its daylight-saving rules. A zoned date-time retains its named-zone context.
Local date-times do not imply a time zone or a unique instant. Time-zone
conversion must account for ambiguous and nonexistent local times rather
than silently choosing an interpretation.

A UTC offset (`UtcOffset`) should be distinct from a general span of time,
not a subtype of it. Explicit conversions should allow an offset to be
expressed as a span and validate a span when converting it to an offset.
An offset is a fixed displacement from UTC; supported range and precision,
and which spans can be converted without context, remain to be specified.

Calendar arithmetic should remain distinct from elapsed-time arithmetic.
The exact operations and types for representing durations and periods
remain open.

Parsing should be explicit and type-directed, for example
`Timestamp.parse(text)` or `ZonedDateTime.parse(text)`, rather than
depending on Rust-style trait inference from `text.parse()`. Parsing and
formatting behavior, including errors, must be defined by Bloodstone.
Parsing an offset-bearing input as a timestamp may produce its instant;
callers that need the supplied offset should be able to parse it once as
an offset date-time and access both the timestamp and offset. Formatting an
offset date-time should produce a local date-time with its offset, without
promising exact textual round-tripping. Callers that need to preserve a
named zone should parse the input as a zoned date-time.

Basic uses Jiff for `std::time::timestamp`; parsing, epoch constructors,
the system clock, and string representation are implemented. Jiff's API
patterns may inform further date and time design. Expose timestamp limits
derived from Jiff's `MIN`
and `MAX`. Timestamp parsing should accept a second of `60` and clamp it
to `59`, matching Jiff rather than representing leap seconds. Jiff types
and version-specific behavior must
not define the language contract or leak through Bloodstone APIs,
generated interfaces, or Rust facades. A compiler release should use a
controlled Jiff version; backend upgrades must preserve Bloodstone's
specified behavior. Time-zone database sourcing and update policy need
separate decisions.

The supported precision and range, complete parsing and formatting
surface, arithmetic rules, error model, time-zone database policy, and
locale support remain to be specified.

## Memory management

From the programmer's perspective, memory will be managed using reference
counting. Once concurrency is supported, Basic will generally represent
immutable values in Rust wrapped in `Arc` instances for versatility, and
use an appropriate thread-safe sharing strategy for mutable objects.
These representation changes are postponed until concurrency is supported.
Release should decide whether such wrapping is needed; for example, a
program with no possible concurrency may not need any `Arc` wrapping.

Bloodstone will provide an event capability similar to Visual Basic 6's as
a way to help programmers avoid circular references. Its form and syntax
remain undecided.

We will also seek features that make accidental circular references
difficult. The approach is undecided; one possibility is a compile-time
warning where the possibility of a cycle cannot be excluded.

## Operators and member access

Classes will have a virtual member named `$` for accessing their special
namespace. It will be accessible as `Class.$` or as `$` within the class
definition. Special methods will otherwise behave like ordinary methods:
`self` and `super` retain their usual meaning, and unqualified member
references resolve to ordinary members. Special members must always be
accessed through `$`.

Inheritance will treat `$` as part of a method's name. Special methods
override only special methods, and ordinary methods override only ordinary
methods. A parent special method must therefore be referenced explicitly
through `$`, for example `super.$.str()`.

The special methods `$.str` and `$.repr` provide string conversion and
representation. `$.repr` should produce valid, round-trippable Bloodstone
source where practical, but this is not an absolute requirement. If a class
does not define one of these hooks, that hook defaults to `#<ClassName>`, a
diagnostic string that is not round-trippable source. A method may be
registered in the special namespace by an alias such as `$.str = to_s`. Such
namespace bindings are intended to be compile-time declarations, not
runtime assignments.

Operators on programmer-defined types will be backed by methods in the
special namespace. The method names used for operator behavior and the
details of their specification remain undecided.

Methods may be allowed to override member reads and/or writes, similar to
Ruby, though the syntax could differ. This is tentative: it may be omitted
if it cannot be implemented without excessive performance impact.

## Crates, modules, and Rust interoperability

The declaration-only scope and executable entrypoint rules below are
decided and implemented for the current single-file compiler. The rest of
this section is a provisional proposal for refinement, not a finalized
specification. Module syntax, artifact formats, and build conventions
remain undecided.

The goal is to follow Rust's crate and module patterns fairly directly.
A Bloodstone module should be able to cross-compile to a Rust module in a
project that also contains handwritten Rust modules. The design must
support transparent Bloodstone-to-Bloodstone use within a crate and across
library dependencies, as well as practical calls in both directions
between Bloodstone and Rust.

### Crates and module structure

Use Cargo crates and Rust's module tree as the organizational model rather
than introducing a separate Bloodstone package system. Cargo should own
dependency resolution, features, targets, and linking.

Bloodstone paths should follow Rust's `crate`, `self`, `super`, and
dependency-name concepts, with comparable visibility rules. A crate may
contain handwritten Rust modules, generated Bloodstone modules, or both.

Imports should use Rust-like `::` paths with `import` as the keyword.
Standard-library paths should have a reserved `std::` root, while project
paths should start at an explicit `crate::` root, with `self` and `super`
available for relative paths. This keeps standard-library and project
names unambiguous without relying on precedence or a leading-colon escape.

A Bloodstone module should generate Rust module contents instead of
necessarily generating a complete executable. A Rust crate root can
include those contents alongside handwritten modules. An all-Bloodstone
project could have its Rust root generated automatically.

Initially, a build helper invoked from `build.rs` could generate Rust into
`OUT_DIR`. A Bloodstone command could later provide a convenient front end
to the same build process.

### Declaration-only modules and entrypoints

Module scope contains declarations only. Executable statements must be
inside functions or methods, including in executable entry modules.
Imports must not implicitly run arbitrary application code. Class member
defaults remain declarative literal defaults even when allocating their
storage requires generated runtime work.

A pure-Bloodstone executable starts in a zero-argument function named
`main` in its main module. The entrypoint returns `null`, with either no
return annotation or an explicit `-> null_type`. Ordinary implicit-return
rules apply; known non-null results are compile errors, and results of type
`any` are checked at runtime. Command-line access, exit-status conventions,
and fallible entrypoints remain future design work.

The current CLI treats its single input file as the main module and
requires this entrypoint for compilation and `--emit-rust`. Generated Rust
performs internal runtime setup before calling Bloodstone's `main`.
Existing script-style programs must move their executable statements into
that function.

In the planned module system, only the executable crate root's `main` is
an entrypoint. A function named `main` in another module is ordinary code,
and library roots do not require a `main`. A future `src/main.bls`
convention could mirror Rust's `src/main.rs`; the current CLI accepts any
`.bls` filename.

For mixed projects, the build will select which language supplies the
executable entrypoint. A handwritten Rust entrypoint will explicitly call
exported Bloodstone functions rather than implicitly starting another
entrypoint. Application initialization should use ordinary explicit
function calls.

Library/module build support and cross-module runtime initialization are
not yet implemented. Runtime setup must eventually be idempotent and
independent of a generated `main`; its ordering and interaction with
explicit application initialization still need a design.

### Bloodstone interfaces

Keep the public Bloodstone interface separate from its generated Rust
representation. This should allow Basic and Release to use different
internal representations without changing the source-level contract.
Interoperation between their generated representations still requires
compatible boundary types or adapters.

Generate a versioned, machine-readable Bloodstone interface artifact
alongside the Rust output. It should describe exported names, visibility,
Bloodstone types, mutability, class relationships, mixins, and method
signatures.

For imports within a crate, the compiler can use interfaces produced
during the current build. For imports from a dependency, it should consume
interfaces distributed with that dependency. Both should present the same
source-level API to Bloodstone callers. Handwritten Rust callers would
instead use ordinary public Rust items.

A normal compiled Rust library alone does not provide this information
through a supported general-purpose API. Bloodstone-aware crates must
distribute their interfaces, and build integration must locate them.
Binary-only distribution would require an explicit interface-distribution
convention as well.

Interfaces should record format and runtime requirements and the active
configuration. The build must reject incompatible or stale interfaces
rather than silently miscompile consumers. Imported mixins may require
implementation templates or another composition mechanism in addition to
signatures.

Artifact packaging, discovery, configuration tracking, and the information
needed for cross-crate mixin composition remain open questions.

### Shared runtime and separate compilation

The current compiler assumes a complete program: it embeds its own dynamic
value type, emits dispatch and inheritance checks from locally known
classes, identifies classes by unqualified names, and initializes
class-side storage from generated `main`. Those assumptions need to change
before independently generated modules and crates can cooperate.

The proposed direction is one compatible runtime dependency across
cooperating crates. It would provide shared dynamic values, object
handles, runtime errors, and class descriptors. Standalone compilation
could still assemble the runtime automatically.

Use per-class descriptors and dispatch rather than an application-wide
match over every class. Objects should carry class identity and dispatch
information. Code in an upstream dependency must be able to call an
overriding method on a downstream-defined object without rebuilding that
dependency.

Class identity must distinguish modules and resolved dependency instances,
not just class names. Dispatch must preserve definition-site `super` and
mixin lookup semantics across module and crate boundaries.

Class-side initialization needs a defined, idempotent mechanism that does
not depend on a particular generated executable entry point.

Runtime compatibility policy, descriptor representation, and initialization
ordering remain to be designed. These are Rust build-time compatibility
contracts, not a promise of a stable binary ABI.

### Calling Rust from Bloodstone

Start with explicit Rust bindings describing a supported subset instead
of promising transparent access to arbitrary Rust APIs. Bloodstone does
not yet express Rust's lifetimes, borrowing, traits, generics, or macros.

The initial binding surface could support primitive values, defined string
conversions, owned opaque Rust objects, functions and methods with
specified ownership behavior, and explicit mappings for `Option` and
`Result`.

Bloodstone would call bindings normally. Generated Rust adapters would
perform conversions, and `rustc` would verify that the declared Rust calls
are valid. A small handwritten Rust wrapper would be the escape hatch for
unsupported APIs. Binding generation could be added later.

Initially, copy borrowed Rust strings into owned Bloodstone strings rather
than retaining borrowed references. General borrowed-reference support is
a larger language commitment and should be deferred.

Binding syntax, ownership and conversion rules, and error mappings need
further decisions.

### Calling Bloodstone from Rust

Explicitly typed Bloodstone functions should expose ordinary typed Rust
functions where practical. Rust callers should not need argument vectors
or dynamic values for an API expressed entirely in supported static types.

For illustration, a Bloodstone function taking and returning `i32` could
expose a Rust API shaped like:

```rust
pub fn double(value: i32) -> Result<i32, bloodstone_runtime::Error>;
```

The `Result` accounts for failures such as integer overflow. Its use here
is a proposal, not a settled error model. Runtime library code must not
unconditionally terminate the host process as the current runtime does;
the executable wrapper should decide whether a failure ends the process.

Classes could expose typed Rust handle structs with ordinary methods,
hiding storage and dispatch details. Cloning a handle should preserve
Bloodstone's shared-instance semantics. Basic's current handles would
remain non-`Send` and non-`Sync`; adapters must not imply thread safety.

An API involving `any` may reasonably expose a runtime `Value`. Such APIs
would have a stronger runtime-version dependency than primitive-only APIs.
Generated facades should hide implementation details without promising
compatibility beyond the chosen runtime and build contracts.

Public API syntax, generated naming, supported type mappings, and failure
propagation remain open.

### Suggested validation milestones

First, build one mixed Cargo crate containing a handwritten Rust module
and two Bloodstone modules, with calls in both directions. Check ordinary
typed calls, shared dynamic values and objects, and explicit initialization
without requiring a generated `main`.

Then build a second crate consuming the first crate's Bloodstone interface
and Rust facade. Include a downstream subclass override called from
upstream code, plus cross-crate `super` and mixin behavior. This should
verify genuine separate compilation rather than merely splitting generated
files.

Also check that identically named classes in different modules remain
distinct, incompatible interfaces are rejected, library failures do not
terminate the host process, and Cargo feature or target changes select
matching interfaces.
