# Rupple command-line reference

This page documents the commands implemented by the current `rupple` executable and the separate repository-only `./x` bootstrap tool. It describes current behavior, not a promise of a stable CLI; Rupple is experimental and the interface may change.

## `rupple` commands

### Run a program

```text
rupple run <root.rpl> [OPTIONS]
rupple <root.rpl> [OPTIONS]
```

`run` compiles the root source and its declared modules, then runs the resulting executable. The executable remains at the selected output path. Supplying the source path without a command is currently shorthand for `run`.

The default output path is the root source path with its `.rpl` extension removed. For example, `src/main.rpl` produces `src/main` on the current host toolchain.

Example:

```sh
rupple run src/main.rpl
# Same behavior today:
rupple src/main.rpl
```

### Build an executable without running it

```text
rupple build <root.rpl> [OPTIONS]
```

This performs the same source loading, dependency resolution, type checking, and code generation as `run`, then links an executable but does not execute it. The default output path is the root source path with `.rpl` removed.

```sh
rupple build src/main.rpl --output build/app
build/app
```

### Emit generated C

```text
rupple build <root.rpl> --emit-c [OPTIONS]
rupple run <root.rpl> --emit-c [OPTIONS]
```

`--emit-c` emits the application's C translation unit and stops before native linking or execution. It does **not** currently mean “compile an existing C file”; there is no `rupple build --c file.c` mode. Generated C may refer to separately compiled Rupple libraries and requires the Rupple ABI include path and libraries when compiled/linked independently.

Without `--output`, the C file uses the root source path with the extension changed to `.c`.

```sh
rupple build src/main.rpl --emit-c
# Writes src/main.c
rupple build src/main.rpl --emit-c -o build/main.c
```

The dependency information is still needed to type-check and emit calls, so source dependencies may be resolved and compiled to temporary artifacts during C emission. The compiler does not link the resulting application in this mode.

### Build a separately compiled Rupple library

```text
rupple build-library <root.rpl> \
  --name <crate-name> \
  --id <stable-crate-id> \
  --output <archive-path> \
  [OPTIONS]
```

`build-library` checks and compiles a library crate without requiring an application `main`. It is available on the compiler CLI so a build tool or package manager can ask the compiler to compile a crate; it does not resolve package registries or download dependencies.

Both `--name` and `--id` are required. `--name` is the source-level crate name used in qualified paths. `--id` distinguishes this particular crate instance and must remain stable for artifacts that are meant to refer to the same crate identity. The output archive is required; `-o` is accepted as an alias for `--output`.

For an archive such as `build/libnumbers.a`, the compiler writes these sibling artifacts:

- `build/libnumbers.rmeta` — language-level exported paths and signatures;
- `build/libnumbers.clink` — C backend symbol mappings;
- `build/libnumbers.rdeps` — required crate identities;
- `build/libnumbers.h` — C header for the exported C ABI.

The output directory must already exist. Pass each dependency archive explicitly with `--dependency` when building a library that uses another prebuilt crate.

```sh
rupple build-library library/numbers/mod.rpl \
  --name numbers --id numbers-1 \
  --dependency build/libsupport.a \
  --output build/libnumbers.a
```

### Version

```text
rupple --version
rupple --version --verbose
```

The first form prints the Rupple version. The verbose form also prints the compiler host target. Running `rupple` with no arguments currently prints the version too; it is not a help screen.

## Options for `build`, `run`, and `build-library`

| Option | Commands | Meaning |
| --- | --- | --- |
| `-o <path>` / `--output <path>` | `build`, `run`, `build-library` | Select the output executable/C file, or library archive. For `build-library`, this option is required. The parent directory must exist. |
| `--sysroot <path>` | `build`, `run`, `build-library` | Use the specified installed Rupple toolchain root. This takes precedence over `RUPPLE_SYSROOT`. |
| `--dependency <archive>` | `build`, `run`, `build-library` | Supply a separately compiled Rupple library archive. Repeat the option for multiple archives. Each compiler-produced archive is accompanied by `.rmeta`, `.clink`, and `.rdeps` sidecars. |
| `--emit-c` | `build`, `run` | Emit application C and stop instead of linking/running. It is not accepted by `build-library`. |

For `build`/`run`, the root source is the first positional argument after the command. For `build-library`, the root source is likewise first; its required identity/output options and optional dependencies follow. Unknown flags, duplicate output/sysroot flags, and missing option values are errors. `--dependency` is repeatable.

An explicit output path must not be the same path as the root source. The compiler does not create output parent directories or project `build/` directories.

## Dependency resolution and package-manager use

The compiler handles compilation and artifact-level resolution, not package management:

- It resolves only crate names referenced by the source being checked.
- A package manager selects/downloads external packages, passes their archive paths using repeated `--dependency`, chooses output paths, and prepares output directories.
- The compiler reads each archive's interface/linkage sidecars and follows `.rdeps` identities to determine required dependencies. Toolchain-installed source crates are found through the selected sysroot and compiled when referenced.
- Explicit archives are considered before matching toolchain artifacts. Conflicting crate identities are reported instead of silently choosing one.
- The caller/package manager is responsible for supplying external native dependencies and the correct archive set/order. The compiler does not contact a registry.

Example application build:

```sh
rupple build app/main.rpl \
  --dependency target/libnumbers.a \
  --dependency target/libsupport.a \
  --output target/app
```

Use an explicit sysroot when invoking a development compiler from the repository or a non-default installation:

```sh
rupple build app/main.rpl --sysroot path/to/toolchain-root
```

Otherwise the compiler uses `RUPPLE_SYSROOT` if set, then infers the prefix from the installed executable's `bin/` location. The sysroot supplies `ruppletype.h`, the host-target runtime archive, and installed source crates. The runtime is linked when resolved dependencies require it.

The native toolchain executable names can be selected through the environment variables `CC` and `AR`; the defaults are `cc` and `ar`. Cross-compilation and a C compiler interface such as MSVC are not currently supported.

## Repository-only `./x` commands

`./x` is a developer tool in the repository. It is not installed with `rupple`, is not the user-facing compiler command, and is not a package manager. It drives the compiler through its CLI when it needs Rupple compilation.

### Check core, std, and runtime

```text
./x check-libraries [std-source-directory]
```

Checks the selected std source against this checkout's core source, then compiles all C runtime sources. The optional std directory defaults to this repository's `library/std`; core and runtime sources come from `library/core` and `library/runtime/c`. All check artifacts are temporary and discarded. `check-std` is currently retained as an alias.

```sh
./x check-libraries
./x check-libraries path/to/library/std
```

### Build repository-local core/std/runtime support

```text
./x build-std [std-source-directory]
```

Checks the Rupple library sources, copies core/std source crates and runtime support files, builds the host runtime archive, and writes compatibility metadata under `target/.rupple/toolchains/local` (or the corresponding `CARGO_TARGET_DIR/.rupple/toolchains/local`). It does not install a compiler. The optional std directory defaults to this repository's `library/std`; core and runtime sources come from this checkout.

```sh
./x build-std
./x build-std path/to/library/std
```

If using the Cargo-built compiler (`cargo run -p rupplec`), select this sysroot explicitly with `RUPPLE_SYSROOT=target/.rupple/toolchains/local` or `--sysroot target/.rupple/toolchains/local`. If you later run the compiler installed by `install-local`, it infers the same sysroot from its location.

### Install a repository-local compiler and support files

```text
./x install-local
```

Installs the current compiler and matching core/std/runtime support together under `target/.rupple/toolchains/local` (or under the configured `CARGO_TARGET_DIR`). It does not modify the user-global toolchain and takes no arguments. Run the installed executable directly, for example `target/.rupple/toolchains/local/bin/rupple build examples/main.rpl`. Since its executable and sysroot share a prefix, no `RUPPLE_SYSROOT` setting is needed.

### Install the complete toolchain globally

```text
./x install-global
```

Installs the compiler and matching core/std/runtime support together into a versioned **user-global** toolchain. The default toolchain root is `~/.rupple/toolchains` and the command link is placed in `~/.local/bin` on Unix-like systems; Windows uses the user's profile directory. It does not require administrator/root permission. Override the toolchain root and command directory with `RUPPLE_INSTALL_ROOT` and `RUPPLE_BIN_DIR`. This is global across projects for the current user, not a system-wide installation for every user.

### Update library/runtime support for an existing global toolchain

```text
./x install-std [std-source-directory] [--sysroot <toolchain-root>]
```

Installs core/std/runtime support without reinstalling the compiler. By default it targets the user-global toolchain matching the compiler version and host target built from this checkout. `--sysroot` selects a specific toolchain root. Before changing it, the command verifies that the root has a matching compatibility stamp and compiler executable; it refuses mismatched or incomplete installations. The std source directory defaults to this checkout's `library/std`.

`install-global` is the recommended operation when the compiler itself changed. Use `install-std` for a library/runtime-only update to a matching installed compiler.

## Not implemented in the current CLI

The current parser does not provide `--help`, `check`, a package-manager command, dependency downloading, a `--c` input mode, user-selected target triples, or general cross-compilation. Use `rupple --version` to inspect the installed compiler version/host target, and consult this page for the commands currently supported.
