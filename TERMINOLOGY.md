# Bloodstone terminology

This guide records useful terminology for documentation and discussions,
including development sessions. It is a shared aid to clarity, not a
requirement to use every term precisely in every sentence. Context can
justify other wording; clarify when a distinction matters.

The [README](README.md) describes the current language, and
[PLANNING.md](PLANNING.md) describes design direction, including features
that are not implemented. This guide does not establish feature support
or settle open design questions.

## Types and values

- **Type**: A category of values. A type name can also be used as a value
  describing a type; the name, the type value, and values of the described
  type are distinct concepts.
- **A `<type-name>` type**: The named type or a type or class that inherits
  from it, unless the context says otherwise. For example, a
  `std::base_exception` type includes `std::base_exception` itself and
  its subclasses. Say **exactly `<type-name>`** when descendants should
  be excluded.
- **Static type**: The type known to the compiler for an expression or
  binding. **Runtime type** refers to the type of the actual value at
  runtime; a value with static type `any` can have a more specific runtime
  type.
- **Built-in type**: A type provided by Bloodstone rather than defined by
  the programmer. **Primitive** refers to a core language type, potentially
  with specialized compiler representation or operations; a qualified name
  does not prevent a type from being primitive.
- **Class and instance**: A class describes an instance type and can be
  used as a class value. An instance is an object created from a class.
  A **subclass** inherits from a **parent class** or **superclass**; the
  subclass's instances can be used where the parent type is expected.
- **Mixin**: A named collection of members and methods included in a
  class. Inclusion is distinct from class inheritance.
- **Conversion and cast**: A conversion changes a value to a target type;
  conversions can be automatic where the language permits them. A cast
  uses the explicit `as` syntax and has its own conversion rules.

## Bindings and mutability

- **Variable and binding**: A variable name is bound to a value. A
  reassignable binding can be **rebound** to another value; an immutable
  binding cannot. Rebinding does not itself mutate the value.
- **Mutable value**: A value whose state can be changed through an
  appropriate operation. Whether the binding holding it can be rebound is
  a separate question.
- **Shallow immutability**: A value's own slots or members cannot be
  replaced, but values referenced from them may still be mutable. Deep
  immutability additionally rules out changes to reachable state.
- **Reference and alias**: A reference identifies a shared instance;
  aliases can refer to the same instance. Changes to that instance can be
  observed through its other aliases.

## Functions and members

- **Parameter and argument**: A parameter is declared by a function or
  method; an argument is supplied by a caller. Arguments may be positional
  or passed by name as keyword arguments.
- **Function and method**: A function is a callable function value. A
  method is a function-valued member associated with a class or mixin.
  A bound method carries a receiver; an unbound method does not.
- **Closure**: A function defined in another function or method that can
  capture lexical bindings from its defining scope.
- **Member and field**: A member belongs to an instance or class side;
  members include methods. A field is a storage member, distinct from a
  method, even when its stored value is a function.
- **Instance side and class side**: Instance-side members belong to
  instances; class-side members belong to class objects. A
  **hierarchy-shared** class-side member uses one storage slot shared
  across a class and its descendants.
- **Receiver**: The instance or class on which a method operates,
  available as `self`. **Method lookup** determines which implementation
  is invoked; `super` continues lookup according to its defining context.

## Collections and iteration

- **Element, slot, and entry**: An array slot holds an element; a map entry
  associates a key with a value. Changing a referenced element is distinct
  from replacing the element in its slot.
- **Fixed-size and immutable**: Fixed-size means the number of slots
  cannot change; it does not by itself mean their contents cannot be
  replaced. Immutability and size are separate properties.
- **Range and progression**: A range describes bounds and membership,
  without necessarily defining iteration. A progression describes a
  starting value, a step, and an optional stopping condition. A
  progression can skip values within its bounds. Ranges and progression
  iteration remain design topics; see the planning document.
- **Finite and endless progression**: A finite progression has a stopping
  condition; an endless progression does not. A finite progression can
  also be empty.

## Compilation and execution

- **Declaration and executable statement**: A declaration describes a
  named program entity; an executable statement performs work when run.
  Class member defaults are declarations, even if initializing storage
  requires runtime work.
- **Compile time and runtime**: Compile time is when the compiler
  translates and validates a program; runtime is when the compiled
  program executes. A known type conflict can be a compile error, while
  a dynamically checked value can cause a runtime error.
- **Cross-compiler and generated program**: The Bloodstone cross-compiler
  translates Bloodstone source into Rust. The generated Rust is then
  built into a native program. Basic is the current cross-compiler;
  Release is a planned optimizing implementation.
- **Runtime**: Support code used by a generated program while it runs,
  distinct from the compiler itself. Its representation is an
  implementation detail rather than the Bloodstone source-level contract.
- **Module and entrypoint**: A module is a scope for declarations. An
  executable's entrypoint is the `main` function in its main module;
  module and library support beyond the current single-file CLI is planned.
