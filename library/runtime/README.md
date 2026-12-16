# Hosted runtime source

The runtime is the low-level platform-facing layer used by Rupple's hosted standard library. Its C ABI functions are called from Rupple std through `extern "C"` declarations; they are not directly exposed as Rupple functions.

`c/` contains the current hosted C implementation and ABI headers. For example, `rupple_runtime.c` implements the print ABI using C `stdio`. The bootstrap tool compiles every `.c` file recursively under this directory into the runtime archive, so adding another implementation file does not require changing the tool. Headers and other supporting files are copied as-is. This runtime is separate from the platform-independent Rupple core and from user-authored Rupple modules.

The bootstrap tool installs the archive beside the ABI headers in the toolchain's target-specific locations. The compiler driver links that archive only when resolved dependencies require it; it does not embed runtime source in generated application C.
