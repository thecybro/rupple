# Rupple core source

`core` is the platform-independent source crate available to Rupple code that explicitly references it. Its source-crate manifest gives it the stable identity `rupple-core-v1`; toolchain installation copies this directory into the shared source-crate area.

The initial `cmp::max(int, int) -> int` function is ordinary Rupple code. It performs no operating-system or C-runtime calls. Hosted `std` may depend on core and combine its operations with platform facilities from `library/runtime/c`.

Core is compiled from source when a dependency requires it; no Rupple core archive is installed. New source functions using existing types are reflected automatically in the generated crate interface. New type forms will also require interface-metadata and backend ABI support before they can cross crate boundaries.
