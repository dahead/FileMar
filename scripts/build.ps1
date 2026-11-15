<#
.SYNOPSIS
    Builds filemar (release) into .\publish and bumps the minor version (0.1.0 -> 0.2.0).
    Runs the line-limit check and all tests first; any failure stops the build.
.PARAMETER NoBump
    Do not bump the version.
.PARAMETER Patch
    Small change: bump the patch version only (0.1.0 -> 0.1.1).
.PARAMETER SkipTests
    Run only the line-limit check, not the full test suite.
.PARAMETER Dist
    Build with the profile dist (fat LTO, one core, much slower) for a public release; deploy.ps1 packs only such a
    build. Without it: the profile release (thin LTO) for our own builds.
.NOTES
    Run from PowerShell, not Git Bash: Git Bash's /usr/bin/link shadows the MSVC linker.
#>
param(
    [switch]$NoBump,
    [switch]$Patch,
    [switch]$SkipTests,
    [switch]$Dist
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $root 'Cargo.toml'
$buildProfile = if ($Dist) { 'dist' } else { 'release' }

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $($args -join ' ') failed ($LASTEXITCODE)." }
}

# The version lives in [workspace.package] of the top-level Cargo.toml.
$content = [IO.File]::ReadAllText($manifest)
$pattern = '(?ms)(^\[workspace\.package\]\s*?^version\s*=\s*")(\d+)\.(\d+)\.(\d+)(")'
$match = [regex]::Match($content, $pattern)
if (-not $match.Success) { throw "No version found in [workspace.package] of $manifest." }
$major = [int]$match.Groups[2].Value
$minor = [int]$match.Groups[3].Value
$patchNo = [int]$match.Groups[4].Value
if (-not $NoBump) {
    if ($Patch) { $patchNo++ } else { $minor++; $patchNo = 0 }
}
$version = "$major.$minor.$patchNo"

Push-Location $root
try {
    Write-Host 'Checking the 600-line limit ...' -ForegroundColor Cyan
    Invoke-Cargo test -q -p filemar-core --test loc_limit
    if (-not $SkipTests) {
        Write-Host 'Running all tests ...' -ForegroundColor Cyan
        Invoke-Cargo test -q --workspace
    }
    if (-not $NoBump) {
        $updated = $content.Substring(0, $match.Index) + $match.Groups[1].Value + $version + $match.Groups[5].Value +
            $content.Substring($match.Index + $match.Length)
        [IO.File]::WriteAllText($manifest, $updated, (New-Object Text.UTF8Encoding $false))
    }
    Write-Host "Building filemar $version ..." -ForegroundColor Cyan
    Invoke-Cargo build --profile $buildProfile -p filemar

    $out = Join-Path $root 'publish'
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory $out | Out-Null
    Copy-Item (Join-Path $root "target\$buildProfile\filemar.exe") $out
    # The profile of this build: deploy.ps1 packs only a dist build. Not packed itself.
    [IO.File]::WriteAllText((Join-Path $out '.profile'), $buildProfile)
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $out }
    $size = (Get-Item (Join-Path $out 'filemar.exe')).Length / 1MB
    Write-Host ("Done: publish\filemar.exe ({0:N1} MB), version {1}, profile {2}" -f $size, $version, $buildProfile) -ForegroundColor Green
}
finally {
    Pop-Location
}
