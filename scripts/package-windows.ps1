[CmdletBinding()]
param([string]$Destination, [string]$Python = 'python')

$ErrorActionPreference = 'Stop'
$project = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $Destination) { $Destination = Join-Path $project 'dist' }
$dest = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $project
try {
    if (-not ((rustc -vV) -match '^host: x86_64-pc-windows-msvc$')) {
        throw 'This package requires the x86_64-pc-windows-msvc Rust host.'
    }
    $flags = @("--remap-path-prefix=$project=/rust-turbo", "--remap-path-prefix=$env:USERPROFILE=/build")
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=/cargo" }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --locked --release --workspace --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'Build failed.' }
    & $Python -B scripts/bundle.py $dest
    if ($LASTEXITCODE) { throw 'Packaging failed.' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
