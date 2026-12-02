<#
.SYNOPSIS
    Packs the built filemar.exe into .\dist\filemar-<Version>-windows-<arch>.zip (filemar.exe, install.ps1,
    README.md and SHA256SUMS.txt at the ZIP root) and writes the update manifest .\dist\filemar-update-windows-<arch>.json last.
    Publishing (Codeberg release or a share) is scripts\publish.py; the format is in docs\releases.md.
.PARAMETER Build
    Run scripts\build.ps1 -Dist first (bumps the patch version unless -Minor or -NoBump). Without -Build, a build
    runs only when .\publish\filemar.exe is missing (without a version bump). Only a -Dist build is packed.
.PARAMETER Minor
    With -Build: bump the minor version instead.
.PARAMETER NoBump
    With -Build: do not bump the version.
.PARAMETER Notes
    Short text about the version, shown in the app's update notification.
.NOTES
    Run from PowerShell, not Git Bash (see scripts\build.ps1).
#>
param(
    [switch]$Build,
    [switch]$Minor,
    [switch]$NoBump,
    [string]$Notes = ''
)
$ErrorActionPreference = 'Stop'
if (($Minor -or $NoBump) -and -not $Build) { throw '-Minor and -NoBump apply only to -Build.' }
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'publish\filemar.exe'

if ($Build) {
    & (Join-Path $PSScriptRoot 'build.ps1') -Dist -Minor:$Minor -NoBump:$NoBump
} elseif (-not (Test-Path $exe)) {
    & (Join-Path $PSScriptRoot 'build.ps1') -Dist -NoBump
}
if (-not (Test-Path $exe)) { throw "No program at $exe." }
# Public packages are the fat-LTO build only (build.ps1 writes the profile it used into publish\.profile).
$builtWith = Join-Path $root 'publish\.profile'
if (-not (Test-Path $builtWith) -or ([IO.File]::ReadAllText($builtWith).Trim() -ne 'dist')) {
    throw 'publish\ is not a public build: run scripts\build.ps1 -Dist (or deploy.ps1 -Build) first.'
}

# The package carries the version of the program it holds (its version resource), not the one in Cargo.toml.
$version = (Get-Item $exe).VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "$exe names no version ($version)." }
$content = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
$match = [regex]::Match($content, '(?ms)^\[workspace\.package\][ \t]*$(?:(?!^\[).)*?^version\s*=\s*"(\d+\.\d+\.\d+)"')
if (-not $match.Success) { throw 'No version found in [workspace.package] of Cargo.toml.' }
# publish.py publishes the version in Cargo.toml: both must agree.
if ($match.Groups[1].Value -ne $version) {
    $declared = $match.Groups[1].Value
    throw "publish\filemar.exe is version $version, Cargo.toml says ${declared}: build again (build.ps1 -Dist -NoBump)."
}

$arch = switch ($env:PROCESSOR_ARCHITECTURE) {
    'ARM64' { 'aarch64' }
    default { 'x86_64' }
}
$target = "windows-$arch"
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$zipName = "filemar-$version-$target.zip"
$zip = Join-Path $dist $zipName
$manifestName = "filemar-update-$target.json"
$manifestPath = Join-Path $dist $manifestName
# A re-run of the same version replaces its artifacts; other versions stay.
foreach ($old in @($zip, $manifestPath)) { if (Test-Path $old) { Remove-Item $old -Force } }

function Get-Sha256([string]$path) { (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant() }

$stage = Join-Path ([IO.Path]::GetTempPath()) "filemar-deploy-$version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory $stage | Out-Null
try {
    Copy-Item $exe $stage
    Copy-Item (Join-Path $PSScriptRoot 'install.ps1') $stage
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $stage }
    $exeHash = Get-Sha256 (Join-Path $stage 'filemar.exe')
    $sums = Get-ChildItem $stage -File | Sort-Object Name | ForEach-Object { '{0}  {1}' -f (Get-Sha256 $_.FullName), $_.Name }
    [IO.File]::WriteAllText((Join-Path $stage 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal
} finally {
    Remove-Item $stage -Recurse -Force
}
$zipSize = (Get-Item $zip).Length
Write-Host ('Package:  {0} ({1:N1} MB)' -f $zip, ($zipSize / 1MB)) -ForegroundColor Green

# Update manifest last: it announces the package above.
$manifest = [ordered]@{
    version  = $version
    target   = $target
    date     = (Get-Date -Format 'yyyy-MM-dd')
    notes    = $Notes
    packages = [ordered]@{
        zip = [ordered]@{
            url        = $zipName
            size       = $zipSize
            sha256     = (Get-Sha256 $zip)
            exe        = 'filemar.exe'
            exe_sha256 = $exeHash
        }
    }
}
$json = $manifest | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText("$manifestPath.tmp", $json + "`n", (New-Object Text.UTF8Encoding $false))
Move-Item "$manifestPath.tmp" $manifestPath -Force
Write-Host "Manifest: $manifestPath" -ForegroundColor Green
Write-Host 'Publish with: python scripts\publish.py --codeberg   (or --share <folder>)'
