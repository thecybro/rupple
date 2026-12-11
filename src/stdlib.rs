//! Compiler-bundled source and hosted runtime assets for the current standard library.
//!
//! The frontend sees std modules through the same `SourceProvider` interface as
//! project modules. The compiler package embeds these files so an installed
//! compiler does not need the repository's `std/` directory at runtime. Hosted
//! C files are kept here as build assets, not emitted by the language codegen.

/// Source files keyed by their path beneath the `std/` module directory.
pub(crate) fn source(relative_path: &str) -> Option<&'static str> {
    match relative_path {
        "mod.rpl" => Some(include_str!("../std/mod.rpl")),
        "io.rpl" => Some(include_str!("../std/io.rpl")),
        _ => None,
    }
}

/// The currently bundled hosted runtime implementation and its ABI declarations.
pub(crate) struct HostedRuntime {
    pub source: &'static str,
    pub header: &'static str,
}

/// Runtime selected by this compiler build. Target selection can replace this
/// constant when Rupple supports multiple target-specific runtime bundles.
pub(crate) const HOSTED_RUNTIME: HostedRuntime = HostedRuntime {
    source: include_str!("../std/platform/c/rupple_runtime.c"),
    header: include_str!("../std/platform/c/rupple_runtime.h"),
};
