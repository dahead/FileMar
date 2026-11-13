<#
.SYNOPSIS
    Builds filemar, its plugin host and filemar's own plugins (release) into .\publish (the plugins in
    publish\plugins\<id>\: they come with filemar, off until turned on). Nothing else: no tests (scripts\test.ps1),
    no version change (the version is edited by hand in [workspace.package] of Cargo.toml), no install
    (scripts\install.ps1).
.NOTES
    Run from PowerShell, not Git Bash: Git Bash's /usr/bin/link shadows the MSVC linker.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if ($args.Count -gt 0) { throw 'build.ps1 takes no arguments.' }

Push-Location $root
try {
    & cargo build --release -p filemar -p filemar-plugin-host
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)." }

    $out = Join-Path $root 'publish'
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory $out | Out-Null
    Copy-Item (Join-Path $root 'target\release\filemar.exe') $out
    # The plugin host ships next to filemar.exe.
    Copy-Item (Join-Path $root 'target\release\filemar-plugin-host.exe') $out
    # filemar's own plugins come with it (scripts\plugins.py builds them).
    $python = Get-Command python, py -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $python) { throw 'Python is needed for scripts\plugins.py (the plugins that come with filemar).' }
    & $python.Source (Join-Path $root 'scripts\plugins.py') stage (Join-Path $out 'plugins')
    if ($LASTEXITCODE -ne 0) { throw "Building the plugins failed ($LASTEXITCODE)." }
    Copy-Item (Join-Path $root 'scripts\install.ps1') $out
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $out }
    $size = (Get-Item (Join-Path $out 'filemar.exe')).Length / 1MB
    Write-Host ("Done: publish\filemar.exe ({0:N1} MB)" -f $size) -ForegroundColor Green
}
finally {
    Pop-Location
}
