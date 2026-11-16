<#
.SYNOPSIS
    Builds filemar into .\publish. Runs the line-limit check and all tests first; any failure stops the build.
    A public build (-Dist) bumps the patch version first (0.1.0 -> 0.1.1); our own builds (profile release) never
    bump. When the build fails, Cargo.toml and Cargo.lock are put back, so a failed run uses up no version number.
.PARAMETER NoBump
    With -Dist: do not bump the version (the second platform of a release, or a rebuild of the same version).
.PARAMETER Minor
    With -Dist: bump the minor version instead (0.1.3 -> 0.2.0).
.PARAMETER SkipTests
    Run only the line-limit check, not the full test suite.
.PARAMETER Dist
    Build with the profile dist (fat LTO, one core, much slower) for a public release; deploy.ps1 packs only such a
    build. Without it: the profile release (thin LTO) for our own builds, without a version bump.
.NOTES
    Run from PowerShell, not Git Bash: Git Bash's /usr/bin/link shadows the MSVC linker.
#>
param(
    [switch]$NoBump,
    [switch]$Minor,
    [switch]$SkipTests,
    [switch]$Dist
)
$ErrorActionPreference = 'Stop'
if ($Minor -and $NoBump) { throw '-Minor and -NoBump exclude each other.' }
if (($Minor -or $NoBump) -and -not $Dist) { throw '-Minor and -NoBump apply only to -Dist: other builds never bump.' }
$root = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $root 'Cargo.toml'
$lock = Join-Path $root 'Cargo.lock'
$buildProfile = if ($Dist) { 'dist' } else { 'release' }
$bump = $Dist -and -not $NoBump

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $($args -join ' ') failed ($LASTEXITCODE)." }
}

# The version lives in [workspace.package] of the top-level Cargo.toml.
$content = [IO.File]::ReadAllText($manifest)
$pattern = '(?ms)(^\[workspace\.package\]\s*?^version\s*=\s*")(\d+)\.(\d+)\.(\d+)(")'
$match = [regex]::Match($content, $pattern)
if (-not $match.Success) { throw "No version found in [workspace.package] of $manifest." }
$majorNo = [int]$match.Groups[2].Value
$minorNo = [int]$match.Groups[3].Value
$patchNo = [int]$match.Groups[4].Value
$oldVersion = "$majorNo.$minorNo.$patchNo"
if ($bump) {
    if ($Minor) { $minorNo++; $patchNo = 0 } else { $patchNo++ }
}
$version = "$majorNo.$minorNo.$patchNo"

Push-Location $root
# Cargo.toml and Cargo.lock as they were, put back when the build fails after the bump (also on Ctrl+C).
$savedManifest = $null
$savedLock = $null
$done = $false
try {
    Write-Host 'Checking the 600-line limit ...' -ForegroundColor Cyan
    Invoke-Cargo test -q -p filemar-core --test loc_limit
    if (-not $SkipTests) {
        Write-Host 'Running all tests ...' -ForegroundColor Cyan
        Invoke-Cargo test -q --workspace
    }
    # Where cargo puts its output (CARGO_TARGET_DIR or build.target-dir may move it away from .\target).
    $metadata = (& cargo metadata --format-version 1 --no-deps) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)." }
    $targetDir = ($metadata | ConvertFrom-Json).target_directory
    if ($bump) {
        $savedManifest = [IO.File]::ReadAllBytes($manifest)
        if (Test-Path $lock) { $savedLock = [IO.File]::ReadAllBytes($lock) }
        $updated = $content.Substring(0, $match.Index) + $match.Groups[1].Value + $version + $match.Groups[5].Value +
            $content.Substring($match.Index + $match.Length)
        [IO.File]::WriteAllText($manifest, $updated, (New-Object Text.UTF8Encoding $false))
    }
    Write-Host "Building filemar $version ..." -ForegroundColor Cyan
    Invoke-Cargo build --profile $buildProfile -p filemar

    $out = Join-Path $root 'publish'
    if (Test-Path $out) { Remove-Item $out -Recurse -Force }
    New-Item -ItemType Directory $out | Out-Null
    Copy-Item (Join-Path $targetDir "$buildProfile\filemar.exe") $out
    # The profile of this build: deploy.ps1 packs only a dist build. Not packed itself.
    [IO.File]::WriteAllText((Join-Path $out '.profile'), $buildProfile)
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $out }
    $size = (Get-Item (Join-Path $out 'filemar.exe')).Length / 1MB
    $done = $true
    Write-Host ("Done: publish\filemar.exe ({0:N1} MB), version {1}, profile {2}" -f $size, $version, $buildProfile) -ForegroundColor Green
    if ($bump) { Write-Host "Commit the version $version (Cargo.toml, Cargo.lock)." -ForegroundColor Yellow }
}
finally {
    if (-not $done -and $null -ne $savedManifest) {
        [IO.File]::WriteAllBytes($manifest, $savedManifest)
        if ($null -ne $savedLock) { [IO.File]::WriteAllBytes($lock, $savedLock) }
        Write-Host "Build failed: the version is back at $oldVersion." -ForegroundColor Yellow
    }
    Pop-Location
}
