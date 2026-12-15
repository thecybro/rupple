# Getting started

This guide describes the current compiler behavior. Rupple is experimental, so syntax and command-line details may change. See the [CLI reference](cli.md) for all supported commands, options, and intended use by users and build tools.

## Build and install this checkout

From the repository root, install a self-contained toolchain locally for this checkout:

```sh
./x install-local
```

The `./x` entry point invokes a repository-only bootstrap tool; it is not installed as part of Rupple and is not a package manager. `install-local` puts the compiler and matching library/runtime components together under `target/.rupple/toolchains/local` (or the corresponding `CARGO_TARGET_DIR/.rupple/toolchains/local`). Run `target/.rupple/toolchains/local/bin/rupple` directly; it infers the matching sysroot from its location.

To install a user-global toolchain shared across projects, run `./x install-global`. Its Unix defaults are `~/.rupple/toolchains` and `~/.local/bin`; it does not require root and is not system-wide for every user. Set `RUPPLE_INSTALL_ROOT` and `RUPPLE_BIN_DIR` to override these locations. See the [CLI reference](cli.md) for `build-std`, `install-std`, and the other developer commands.

A local or global toolchain root contains:

```text
<toolchain-root>/
├── bin/rupple
├── include/ruppletype.h
├── lib/rupple/<host-target>/
│   ├── librupple_runtime.a
│   └── rupple-toolchain.meta
└── share/rupple/
    ├── crates/core/         # Platform-independent Rupple source crate
    ├── crates/std/          # Hosted Rupple source crate
    └── runtime/c/
```

Requirements for building/installing the compiler from source:

- Rust and Cargo.
- A host C compiler and archiver. The driver uses `CC` and `AR` if set; otherwise it tries `cc` and `ar`.

The compiler currently targets the machine on which it runs. Cross-compilation is not implemented.

## Run a program

For development from the repository, check and build the standard-library component, then invoke the compiler:

```sh
./x check-libraries
./x build-std
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- run examples/main.rpl
```

The driver loads the root source and its declared modules, discovers qualified dependency roots from the parsed crate, type-checks the crate, generates C internally, links a native executable beside the root source, and runs it. It compiles the installed std source crate only because this example calls `std::io::print` and `std::math::max`; std may in turn compile core when one of its functions uses it. A program without a `std::...` or `core::...` call does not load those source crates. The example prints `30`, `0`, and `20`.

With the installed compiler, use it directly from any working directory:

```sh
rupple run path/to/main.rpl
```

The installed toolchain already has its matching std/runtime component. To build without executing:

```sh
rupple build examples/main.rpl
```

The executable is written beside the root source by default. `--output path` (or `-o path`) selects a different final artifact path; the compiler does not create the destination's parent directory. As a shorthand, `rupple path/to/main.rpl` behaves like `rupple run path/to/main.rpl`.

The compiler only writes C when explicitly asked:

```sh
rupple build examples/main.rpl --emit-c --output target/main.c
```

This emits only the application translation unit and stops before native linking. Generated C includes `<ruppletype.h>` for primitive ABI aliases and emits dependency prototypes from checked interfaces; it does not include Rupple library implementation code. This output is intended for inspection, not as a standalone C program: when it references a library, that library and the runtime still need to be compiled/linked. Use `rupple build` for the supported complete build path.

## Write a program

```rpl
fn main() {
    let mut total: int = 20;
    total += 10;
    std::io::print(total);
}
```

The current entry point is a root-module `fn main()` with no parameters and unit return. `std` and `core` are not implicit preludes: qualified calls such as `std::io::print(total)` and `core::cmp::max(left, right)` resolve their source crates for that build. Core is platform-independent; hosted std can build on core and call the C runtime for OS-facing work. The current print API accepts an `int`, writes it in decimal, and ends with a newline.

Other functions can have typed parameters and return `int`:

```rpl
fn add(left: int, right: int) -> int {
    return left + right;
}
```

Bindings are immutable by default. Declare one with `let mut` to assign to it later. The checker enforces types, mutability, name visibility, function argument types/counts, and return types before code generation.

## Organize modules

A `mod name;` declaration resolves a module relative to the source file containing the declaration. For `mod math;`, the compiler accepts either `math.rpl` or `math/mod.rpl`. Having both candidates is an error. A directory module's children live beneath its directory. For example, if `math/mod.rpl` contains `pub mod add;`, the child can be `math/add.rpl` or `math/add/mod.rpl`.

Functions are private by default. Mark a function or child module `pub` when another module needs to access it. A call such as `math::add(1, 2)` uses a qualified module path; names are resolved by the frontend before the backend sees the typed program.

## Supply external crate dependencies

Applications and separately compiled libraries use the same dependency resolver. Give the compiler each archive the package manager selected; the matching `.rmeta`, `.clink`, and `.rdeps` files are written beside archives produced by `rupple build-library`. `.rdeps` records the stable identities of crates that archive itself requires. The source-level dependency name is the crate identity's name, used as the first segment of a qualified call.

```sh
rupple build path/to/main.rpl \\
  --dependency target/librupple_math.a

rupple build-library path/to/wrapper.rpl \\
  --name wrapper --id package-instance-1 \\
  --dependency target/librupple_math.a \\
  --output target/librupple_wrapper.a
```

The package manager supplies external dependency archives; the compiler follows `.rdeps` identities to resolve transitive requirements, including installed source crates. It does not download crates or query a registry. Toolchain-installed Rupple source crates are searched in the sysroot's shared source-crate directory and compiled only when referenced; the fixed-ABI native runtime remains a target-specific archive.

## Develop the standard library

Core, std, and runtime are checked and assembled using the repository-only bootstrap tool:

```sh
./x check-libraries
./x build-std
```

`build-std` writes the host support files to `target/.rupple/toolchains/local` by default (or under `CARGO_TARGET_DIR`). It accepts an optional std source directory; core and runtime roots come from this checkout. It does not accept a custom output sysroot, keeping the command repository-local. A Cargo-built compiler can use these files through `RUPPLE_SYSROOT=target/.rupple/toolchains/local` or `--sysroot target/.rupple/toolchains/local`.

Use `./x install-local` to install both the current compiler and its matching components in that local prefix. Use `./x install-global` for a complete global installation, or `./x install-std [source-dir] [--sysroot path]` to update support components of an already-installed, matching compiler. The [CLI reference](cli.md) describes the commands and their safety checks in detail.

Ordinary `rupple build` compiles any referenced installed source crates for that invocation, links the prebuilt runtime as needed, and consumes external archives supplied with repeated `--dependency path/to/archive.a` options. It does not update global components, download packages, or create project build directories; package discovery and external dependency-closure selection belong to the package manager/build orchestrator.

## Current limitations

The current implementation supports integer and boolean expressions, unit/integer functions, local bindings and assignment, calls, arithmetic/comparison/boolean and unary operators, `if`/`while`, and modules. Hosted std currently includes `std::io::print(int)`, `std::io::print_max(int, int)`, and `std::math::max(int, int) -> int`.

Not currently supported: strings/floats in the checked native path, `else`, traits/generics, implicit std imports, cross-target compilation, or a stable language/ABI contract. Package dependency resolution and project build-directory management belong to a package manager/build orchestrator, not the compiler driver. The language specification is still a draft; consult the code and tests when behavior is unclear.
