# Examples

The examples in this directory are small programs that can be run from the repository root with:

```sh
cargo run -- run examples/main.rpl
```

The current example declares two modules:

- `math` is a project module in `examples/math/mod.rpl`, with implementation files under `examples/math/`.
- `std` is the compiler-bundled hosted standard library. It must currently be declared with `mod std;` and provides `std::io::print(int)`.

`main.rpl` calls `math::add(10, 20)` and prints the result, `30`. To compile without running it, use `cargo run -- build examples/main.rpl`; the executable is written to `build/main`.

Module declarations use either a sibling file (`name.rpl`) or a directory module (`name/mod.rpl`). A directory module can itself declare child modules. See [Getting started](../docs/getting-started.md) for the command-line workflow and current limitations.
