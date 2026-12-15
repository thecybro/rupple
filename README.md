# Rupple

Rupple is an experimental, statically typed language with Rust-like syntax. The current compiler checks Rupple source, emits C, and links a native executable. The language and compiler are still evolving; see [Current status](#current-status) before relying on it for real projects.

## Install a development toolchain

You need Rust/Cargo and a host C toolchain (`cc` and `ar` by default). From the repository root, install the current checkout locally:

```sh
./x install-local
```

This installs the compiler and matching core/std/runtime components together under `target/.rupple/toolchains/local` (or the corresponding `CARGO_TARGET_DIR/.rupple/toolchains/local`). Run `target/.rupple/toolchains/local/bin/rupple` directly; it finds the matching support files beside itself. For a user-global installation shared across projects, run `./x install-global`; it uses `~/.rupple/toolchains` and places the command link in `~/.local/bin` by default. Override those locations using `RUPPLE_INSTALL_ROOT` and `RUPPLE_BIN_DIR`. This does not install system-wide for every user.

The toolchain root contains:

```text
<toolchain-root>/
├── bin/rupple
├── include/ruppletype.h
├── lib/rupple/<host-target>/
│   ├── librupple_runtime.a
│   └── rupple-toolchain.meta
└── share/rupple/
    ├── crates/core/         # Platform-independent Rupple sources
    ├── crates/std/          # Hosted Rupple sources
    └── runtime/c/           # Installed runtime sources
```

After a global installation, use it like a regular compiler from any directory:

```sh
rupple build path/to/main.rpl
```

The resulting executable is placed beside `main.rpl` unless `-o`/`--output` is supplied. The repository-only `./x` tool is for developing/checking/installing Rupple's own toolchain; it does not add project dependency resolution to the compiler.

## Try it from this repository

The repository bootstrap tool checks the libraries and assembles local support files. Application builds still go through the compiler driver; std is resolved and compiled only by programs that reference a `std::...` function:

```sh
./x check-libraries
./x build-std
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- run examples/main.rpl
```

This compiles and runs the example. It should print:

```text
30
```

To build without running:

```sh
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- build examples/main.rpl
./examples/main
```

The executable is written beside the root source by default. `run` rebuilds before executing and leaves the executable at that same path. A package manager can choose its own artifact location with `--output` (or `-o`); Rupple does not create the requested output's parent directory.

Passing a source path without a command currently behaves like `run`:

```sh
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- examples/main.rpl
```

To explicitly stop after emitting C:

```sh
cargo run -- build examples/main.rpl --emit-c --output target/main.c
```

This writes only the application translation unit and stops before native linking. Generated C includes `<ruppletype.h>` for primitive ABI types and declares dependency functions from their checked interfaces; it does not include C system headers or Rupple library implementation code. Use `--emit-c` to inspect what the compiler generated. The C file alone is not a complete linkable program when it references a Rupple library; ordinary `rupple build` performs source-library compilation and native linking. The output's parent directory must already exist. When using an installed `rupple` executable, omit `cargo run --` from these commands.

## A small program

```rpl
fn main() {
    let sum = add(20, 10);
    std::io::print(sum);
}

fn add(left: int, right: int) -> int {
    return left + right;
}
```

`std` is not an implicit prelude: a qualified call such as `std::io::print(value)` makes the installed `std` crate available to that program. Programs that never reference `std` do not load or link it. The example project also demonstrates loading a user module with `mod math;` and calling it as `math::add(...)`.

## Modules

A declaration such as `mod math;` loads one of these layouts relative to the declaring file:

```text
math.rpl
```

or:

```text
math/mod.rpl
```

If both exist, the compiler reports an ambiguity instead of silently choosing one. A directory module can declare children in its `mod.rpl`; for example, `pub mod add;` loads `math/add.rpl` or `math/add/mod.rpl`. Use `pub` for items that should be accessible from another module.

## Build a separately compiled library

The generic compiler library command takes a root source file, a source-level crate name, a stable crate-instance ID, and an output archive path. Each `--dependency` is an archive previously produced by the same command, with `.rmeta`, `.clink`, and `.rdeps` sidecars next to it:

```sh
rupple build-library path/to/math.rpl \\
  --name math --id math-1 \\
  --output target/libmath.a
```

This produces `target/libmath.a`, `target/libmath.rmeta`, `target/libmath.clink`, `target/libmath.rdeps`, and `target/libmath.h`. The `.rdeps` file records stable identities of the library's dependency closure so a downstream compiler invocation can resolve required source crates as well as prebuilt archives. To build a dependent library, pass its dependency archives with repeated `--dependency path/to/libcore.a` options. The command resolves only dependency crate names referenced by qualified calls, checks against their interfaces, emits C, and archives the implementation; it does not discover packages or create the output directory.

Applications use the same resolver. A package manager or caller supplies external archives explicitly; toolchain-installed source crates are found by crate name under the sysroot's shared source-crate directory and compiled into temporary artifacts when referenced. The native runtime remains a target-specific archive:

```sh
rupple build path/to/main.rpl \\
  --dependency target/libmath.a \\
  --dependency target/libsupport.a
```

The caller supplies the complete native dependency closure in linker order. The compiler does not download crates or inspect a package registry.

## Develop and install core/std/runtime

The bootstrap tool is repository-only, not a `rupple` user command or package manager. Check all three components and build their repository-local support files with:

```sh
./x check-libraries
./x build-std
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- run examples/main.rpl
```

`build-std` writes under `target/.rupple/toolchains/local` (or the corresponding `CARGO_TARGET_DIR/.rupple/toolchains/local`) and does not install a compiler. `./x install-local` puts the compiler and matching components together there, so its `bin/rupple` can infer the sysroot without an environment variable. `./x install-global` installs the complete user-global compiler/support system under `~/.rupple/toolchains` and places a command link in `~/.local/bin` by default. It is not a system-wide installation for all users. `./x install-std` updates only the libraries/runtime of a matching user-global compiler and refuses an incompatible toolchain. See the [CLI command reference](docs/cli.md) for exact arguments and install locations.

Core and std remain source crates copied under `share/rupple/crates/`; the compiler compiles them into temporary archives only when referenced. The native runtime is compiled from the C sources under `library/runtime/c`.

## Documentation

- [Getting started](docs/getting-started.md)
- [CLI command and argument reference](docs/cli.md)
- [Examples directory](examples/README.md)
- [Hosted std boundary](library/std/README.md)
- [Language specification draft](SPECIFICATION.md)

## Current status

The supported native compilation path is currently the host target. A C compiler and archiver are needed to build referenced source crates, link programs, and build the runtime component. Application builds consume installed source crates, the prebuilt runtime, and caller-supplied dependency archives; they do not create project `build/` or `target/` directories, discover/download packages, choose the external dependency closure, or compile/cache the runtime on demand. `RUPPLE_SYSROOT` selects the sysroot, and a package manager/build orchestrator can select and prepare a project artifact directory with `--output`.

The implementation is intentionally small. At present, the checked/code-generated language includes integer and boolean values, unit-returning and integer-returning functions, local bindings and assignment, function calls, arithmetic/comparison/boolean operators, unary operators, `if`/`while`, and modules. Rupple core currently includes `core::cmp::max(int, int) -> int`; hosted std includes integer `std::io::print`, `std::io::print_max`, and `std::math::max`. Strings/floats, `else`, traits/generics, a complete CLI/help interface, cross-compilation, and a stable language or runtime ABI are not supported yet. Exact support can change as the compiler develops.
