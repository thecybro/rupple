# Rupple standard-library boundary

This directory holds the Rupple-authored hosted standard library and the C
runtime functions it calls. It is intentionally split into two layers:

- `mod.rpl` and `io.rpl` are ordinary Rupple modules. They define the API
  visible to a Rupple program and are parsed, type-checked, and emitted by the
  normal frontend and C code generator.
- `platform/c/` contains hosted C implementations and their C header. This code
  may use operating-system-facing facilities such as `stdio`; it is not part of
  the platform-independent language core.

## How `print` reaches the host

1. A program declares/imports the `std` module and calls `std::io::print(value)`.
2. The type checker resolves the call to the public Rupple `print` function.
3. Codegen assigns that public std function a stable C symbol derived from its
   logical module path. That symbol is generated once and shared by the
   application C, std C, and generated `rupple_std.h`; source code and tests
   must not reproduce its mangling algorithm.
4. `std/io.rpl` calls the private `extern "C"` declaration. Its declared name
   is intentionally the exact foreign ABI symbol, not a Rupple-mangled name.
5. Generated std C includes `rupple_runtime.h`; the hosted runtime C file
   defines the same C symbol. The application, std C, and runtime C are compiled
   as separate translation units and linked together.

The C ABI name is explicit because it must match a separately compiled C
function. It is versioned (`rpl_rt_v1_...`) so an ABI change can introduce a new
symbol rather than silently changing the contract. This is distinct from
Rupple's public std symbol, which is compiler-generated from the stable logical
API path.

## Current scope

`std::io::print` currently accepts `int` and writes its decimal representation
followed by a newline. It is a first hosted std operation, not yet a generic
formatting API. Generalizing it to types implementing a Rupple `Display` trait
requires trait and generic-function support in the language/type checker and a
lowering strategy in codegen; it should not be simulated by hand-writing
mangled symbols or adding a special case for each type in this wrapper.
