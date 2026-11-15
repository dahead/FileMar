<#
.SYNOPSIS
    Builds filemar, its plugin host and filemar's own plugins (release) into .\publish (the plugins in
    publish\plugins\<id>\: they come with filemar, off until turned on). Nothing else: no tests (scripts\test.ps1),
    no version change (the version is edited by hand in [workspace.package] of Cargo.toml), no install
    (scripts\install.ps1).
.PARAMETER Dist
    Build with the profile `dist` (fat LTO, one core, much slower) for a public release; deploy.ps1 packs only such
    a build. Without it: the profile `release` (thin LTO) for our own builds and tests.
.NOTES
    Run from PowerShell, not Git Bash: Git Bash's /usr/bin/link shadows the MSVC linker.
#>
param([switch]$Dist)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$profileName = if ($Dist) { 'dist' } else { 'release' }

Push-Location $root
try {
    & cargo build --profile $profileName -p filemar -p filemar-plugin-host
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)." }

    $out = Join-Path $root 'publish'
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory $out | Out-Null
    Copy-Item (Join-Path $root "target\$profileName\filemar.exe") $out
    # The plugin host ships next to filemar.exe.
    Copy-Item (Join-Path $root "target\$profileName\filemar-plugin-host.exe") $out
    # filemar's own plugins come with it (scripts\plugins.py builds them).
    $python = Get-Command python, py -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $python) { throw 'Python is needed for scripts\plugins.py (the plugins that come with filemar).' }
    & $python.Source (Join-Path $root 'scripts\plugins.py') stage --profile $profileName (Join-Path $out 'plugins')
    if ($LASTEXITCODE -ne 0) { throw "Building the plugins failed ($LASTEXITCODE)." }
    Copy-Item (Join-Path $root 'scripts\install.ps1') $out
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $out }
    # The profile of this build: deploy.ps1 packs only a `dist` build. Not packed itself.
    Set-Content (Join-Path $out '.profile') $profileName -NoNewline
    $size = (Get-Item (Join-Path $out 'filemar.exe')).Length / 1MB
    Write-Host ("Done: publish\filemar.exe ({0:N1} MB, profile {1})" -f $size, $profileName) -ForegroundColor Green
}
finally {
    Pop-Location
}
