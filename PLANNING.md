# Bloodstone design plans

This document records design direction and ideas that are not necessarily
implemented yet. See [README.md](README.md) for the current language.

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

Variables will optionally have type definitions. Assigning a value to a
typeless variable will automatically wrap it if it is not already wrapped;
assigning a wrapped value to a typed variable will automatically unwrap it.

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

Operators on programmer-defined types will be backed by methods. Their
specification will be inspired by Ruby and/or Python, but remains
undecided.

Methods may be allowed to override member reads and/or writes, similar to
Ruby, though the syntax could differ. This is tentative: it may be omitted
if it cannot be implemented without excessive performance impact.
