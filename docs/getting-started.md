# Getting started

This guide describes the current compiler behavior. Rupple is experimental, so syntax and command-line details may change.

## Requirements

- Rust and Cargo, when building the compiler from this repository.
- A host C compiler and archiver. The driver uses `CC` and `AR` if set; otherwise it tries `cc` and `ar`.

The compiler currently targets the machine on which it runs. Cross-compilation is not implemented.

## Run a program

From the repository root:

```sh
cargo run -- run examples/main.rpl
```

The driver loads the root source and its declared modules, type-checks the crate, generates C, links a native executable, and runs it. The example prints `30`.

With an installed compiler, the equivalent command is:

```sh
rupple run examples/main.rpl
```

To build without executing:

```sh
rupple build examples/main.rpl
```

The compiler writes generated application/std C and the executable under `build/` relative to the current working directory. Running a program rebuilds it first. As a temporary shorthand, `rupple path/to/main.rpl` behaves like `rupple run path/to/main.rpl`.

## Write a program

```rpl
mod std;

fn main() {
    let mut total: int = 20;
    total += 10;
    std::io::print(total);
}
```

The current entry point is a root-module `fn main()` with no parameters and unit return. `std` is not implicitly imported yet: declare it with `mod std;` before using its current hosted API, `std::io::print(int)`. That function writes a decimal integer and a newline.

Other functions can have typed parameters and return `int`:

```rpl
fn add(left: int, right: int) -> int {
    return left + right;
}
```

Bindings are immutable by default. Declare one with `let mut` to assign to it later. The checker enforces types, mutability, name visibility, function argument types/counts, and return types before code generation.

## Organize modules

A `mod name;` declaration resolves a module relative to the source file containing the declaration. For `mod math;`, the compiler accepts either:

```text
math.rpl
```

or:

```text
math/mod.rpl
```

Having both candidates is an error. A directory module's children live beneath its directory. For example, if `math/mod.rpl` contains `pub mod add;`, the child can be `math/add.rpl` or `math/add/mod.rpl`.

Functions are private by default. Mark a function or child module `pub` when another module needs to access it. A call such as `math::add(1, 2)` uses a qualified module path; names are resolved by the frontend before the backend sees the typed program.

## Runtime and cache

When a program uses the hosted C runtime, the driver links a target-compatible `librupple_runtime.a`. It searches:

1. `RUPPLE_SYSROOT/lib/rupple/<host-target>/librupple_runtime.a`, if `RUPPLE_SYSROOT` is set;
2. the compiler's install-relative sysroot;
3. otherwise, a development cache where the bundled runtime is compiled once.

Set `RUPPLE_CACHE_DIR` to choose the cache directory. If `RUPPLE_SYSROOT` is explicitly set but the expected archive is missing, the driver reports an error rather than falling back to a different runtime.

## Current limitations

The current implementation supports a deliberately small subset: integer and boolean expressions, unit/integer functions, local bindings and assignment, calls, arithmetic/comparison/boolean and unary operators, `if`/`while`, and modules. The hosted std API is currently only `std::io::print(int)`.

Not currently supported: strings/floats in the checked native path, `else`, traits/generics, implicit std imports, user-configurable output paths, cross-target compilation, or a stable language/ABI contract. The language specification is still a draft; consult the code and tests when behavior is unclear.
