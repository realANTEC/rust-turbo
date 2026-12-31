[CmdletBinding()]
param([string]$Destination)

$ErrorActionPreference = 'Stop'
$project = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $Destination) { $Destination = Join-Path $project 'dist' }
$dest = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)

Push-Location -LiteralPath $project
try {
    cargo fmt --all --check
    if ($LASTEXITCODE) { throw 'Formatting check failed.' }
    cargo clippy --workspace --all-targets --locked -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed.' }
    cargo test --workspace --locked
    if ($LASTEXITCODE) { throw 'Rust tests failed.' }
    python -B -m unittest discover -s scripts
    if ($LASTEXITCODE) { throw 'Packaging tests failed.' }

    $stage = Join-Path $project ("target/release-checks/" + [guid]::NewGuid().ToString('N'))
    & "$PSScriptRoot/package-windows.ps1" -Destination $stage
    $archives = @(Get-ChildItem -LiteralPath $stage -File -Filter '*.zip')
    if ($archives.Count -ne 1) { throw 'Expected one archive.' }
    $archive = $archives[0]
    $report = Join-Path $stage 'smoke.json'
    python -B scripts/verify_release.py $archive.FullName --output $report
    if ($LASTEXITCODE) { throw 'Release smoke test failed.' }

    [System.IO.Directory]::CreateDirectory($dest) | Out-Null
    $output = Join-Path $dest $archive.Name
    if (Test-Path -LiteralPath $output) {
        if ((Get-FileHash -LiteralPath $output).Hash -ne (Get-FileHash -LiteralPath $archive.FullName).Hash) {
            throw "Different archive already exists at $output. Use a fresh -Destination or bump the version."
        }
    } else {
        Copy-Item -LiteralPath $archive.FullName -Destination $output
    }
    Copy-Item -LiteralPath ($archive.FullName + '.sha256') -Destination ($output + '.sha256')
    Write-Output "Verified archive at $output"
    Write-Output "Local smoke report at $report"
} finally {
    Pop-Location
}
