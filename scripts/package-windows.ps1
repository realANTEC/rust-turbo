[CmdletBinding()]
param([string]$Destination, [string]$Python = 'python')

$ErrorActionPreference = 'Stop'
$project = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $Destination) { $Destination = Join-Path $project 'dist' }
$dest = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
& $Python -B (Join-Path $PSScriptRoot 'bundle.py') $dest
if ($LASTEXITCODE) { throw 'Windows build or packaging failed.' }
