param([string]$OutputDirectory = "dist")
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    if (-not ((rustc -vV) -match 'host: x86_64-pc-windows-msvc')) { throw 'Wymagany Rust x86_64-pc-windows-msvc' }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Kompilacja nie powiodła się' }
    $metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
    $binary = Join-Path $metadata.target_directory 'release\RevSync.exe'
    New-Item -ItemType Directory -Force $OutputDirectory | Out-Null
    $destination = Join-Path $OutputDirectory "RevSync.exe"
    Copy-Item -LiteralPath $binary -Destination $destination -Force
    Get-FileHash $destination
} finally {
    Pop-Location
}

