$ErrorActionPreference = "Stop"

$SourceRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ReleaseRustFlags = "--remap-path-prefix=$SourceRoot=/build/src"

if ($HOME) {
    $ReleaseRustFlags += " --remap-path-prefix=$HOME=/build/home"
}
if ($env:RUSTFLAGS) {
    $ReleaseRustFlags += " " + $env:RUSTFLAGS
}
$env:RUSTFLAGS = $ReleaseRustFlags
Push-Location $SourceRoot
try {
    cargo build --release --locked
} finally {
    Pop-Location
}
