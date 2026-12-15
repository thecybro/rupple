# Examples

The examples in this directory are small programs that can be run from the repository root with:

```sh
./x build-std
RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- run examples/main.rpl
```

The current example declares two modules:

- `math` is a project module in `examples/math/mod.rpl`, with implementation files under `examples/math/`.
- `std` is supplied by the toolchain as a separately compiled crate dependency and provides `std::io::print(int)`; it is not a project module declaration.

`main.rpl` calls `math::add(10, 20)`, subtracts, and prints those results plus `std::math::max(10, 20)`, producing `30`, `0`, and `20`. Build local library/runtime support with `./x build-std`; this developer-only command is separate from the normal compiler CLI. To compile without running it, use `RUPPLE_SYSROOT=target/.rupple/toolchains/local cargo run -- build examples/main.rpl`; the executable is written beside the root source as `examples/main`. Pass `--output path` (or `-o path`) to choose another destination; the destination's parent directory must already exist. Use `--emit-c` to explicitly write generated C instead of linking a binary. See the [CLI reference](../docs/cli.md) for compiler and bootstrap commands.

Module declarations use either a sibling file (`name.rpl`) or a directory module (`name/mod.rpl`). A directory module can itself declare child modules. See [Getting started](../docs/getting-started.md) for the command-line workflow and current limitations.
