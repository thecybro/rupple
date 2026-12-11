# Rupple

Rupple is an experimental, statically typed language with Rust-like syntax. The current compiler checks Rupple source, emits C, and links a native executable. The language and compiler are still evolving; see [Current status](#current-status) before relying on it for real projects.

## Try it from this repository

You need Rust/Cargo and a host C toolchain (`cc` and `ar` by default). From the repository root:

```sh
cargo run -- run examples/main.rpl
```

This compiles and runs the example. It should print:

```text
30
```

To build without running:

```sh
cargo run -- build examples/main.rpl
./build/main
```

The executable and generated C files are written to `build/` in the current working directory. `run` rebuilds before executing. For convenience, passing a source path without a command is currently equivalent to `run`:

```sh
cargo run -- examples/main.rpl
```

When using an installed `rupple` executable, omit `cargo run --` from these commands.

## A small program

```rpl
mod std;

fn main() {
    let sum = add(20, 10);
    std::io::print(sum);
}

fn add(left: int, right: int) -> int {
    return left + right;
}
```

`std` is explicitly declared and currently provides `std::io::print(int)`, which writes the integer followed by a newline. The example project also demonstrates loading a user module with `mod math;` and calling it as `math::add(...)`.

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

## Documentation

- [Getting started and CLI](docs/getting-started.md)
- [Examples directory](examples/README.md)
- [Hosted std boundary](std/README.md)
- [Language specification draft](SPECIFICATION.md)

## Current status

The supported native compilation path is the host target. A C compiler and archiver are needed to build/link programs; the bundled hosted runtime is compiled into a user cache on first use. `RUPPLE_SYSROOT` can point to an installed runtime tree containing `lib/rupple/<host-target>/librupple_runtime.a`; `RUPPLE_CACHE_DIR` selects the development runtime cache.

The implementation is intentionally small. At present, the checked/code-generated core includes integer and boolean values, unit-returning and integer-returning functions, local bindings and assignment, function calls, arithmetic/comparison/boolean operators, unary operators, `if`/`while`, and modules. Hosted std currently has only integer `std::io::print`. Strings/floats, `else`, traits/generics, a complete CLI/help interface, cross-compilation, and a stable language or runtime ABI are not supported yet. Exact support can change as the compiler develops.
