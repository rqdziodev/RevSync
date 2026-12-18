$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
    $version = ($metadata.packages | Where-Object { $_.name -eq 'RevSync' }).version
    if (-not $version) { throw 'Missing RevSync version' }

    $output = "dist\$version"
    & "$PSScriptRoot\build.ps1" -OutputDirectory $output
    $archive = "dist\RevSync-v$version-windows-x64.zip"
    Compress-Archive -LiteralPath "$output\RevSync.exe", 'README.md' -DestinationPath $archive -Force
    Get-FileHash -LiteralPath $archive -Algorithm SHA256
} finally {
    Pop-Location
}
