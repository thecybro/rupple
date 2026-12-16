# Rupple standard library source

This directory contains the Rupple-authored hosted standard library. `mod.rpl` declares its modules; `io.rpl` exposes `std::io::print(int)` and the core/runtime composition example `std::io::print_max(int, int)`, while `math.rpl` exposes `std::math::max(int, int) -> int`. The adjacent `rupple-crate.meta` gives the crate its stable language-level identity and source root; the toolchain installs the directory as an ordinary source crate.

The public Rupple function is ordinary language code. It calls a private `extern "C"` declaration whose symbol is an explicit runtime ABI name. When a program references std, the compiler loads this source through the generic source-crate resolver, checks it with the normal frontend, emits it through the ordinary library codegen path, and builds a temporary archive for that compiler invocation. There is no installed precompiled Rupple std archive.

The platform-independent comparison operation lives in [`../core`](../core) as `core::cmp::max`. `std::math::max` delegates to it, and `std::io::print_max` combines it with the runtime's print operation. The C implementation is maintained separately under [`../runtime/c`](../runtime/c); it may depend on hosted facilities such as C `stdio`, and the bootstrap tool builds and installs that fixed-ABI runtime separately.

## Current build status

Application C output contains the application's implementation and declarations for imported functions, not std's implementation. `rupple build` compiles referenced source crates and links them with the runtime as needed. `rupple build --emit-c` stops after emitting the application translation unit; that C is for inspection and is not a standalone linkable program when it references a Rupple library.

For now, `print` accepts only `int`, writes its decimal form followed by a newline, and is not a generic formatting API. `print_max` is a small demonstration of composition, not a general formatting facility. Traits/generics and a stable external ABI are future work.
