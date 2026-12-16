# Repository entry point for PowerShell users, matching the `./x` workflow.
$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
cargo run --quiet --manifest-path (Join-Path $repoRoot "Cargo.toml") -p rupple_bootstrap -- @args
exit $LASTEXITCODE
