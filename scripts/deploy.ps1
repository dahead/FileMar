<#
.SYNOPSIS
    Packs the built filemar.exe into .\dist\filemar-<Version>-windows-<arch>.zip (filemar.exe,
    filemar-plugin-host.exe, install.ps1, README.md and SHA256SUMS.txt at the ZIP root) and writes the update manifest .\dist\filemar-update-windows-<arch>.json last.
    Publishing (Codeberg release or a share) is scripts\publish.py; the format is in docs\releases.md.
.PARAMETER Build
    Run scripts\build.ps1 first (bumps the minor version unless -Patch or -NoBump). Without -Build, a build
    runs only when .\publish\filemar.exe is missing (without a version bump).
.PARAMETER Patch
    With -Build: bump the patch version only.
.PARAMETER NoBump
    With -Build: do not bump the version.
.PARAMETER Notes
    Short text about the version, shown in the app's update notification.
.NOTES
    Run from PowerShell, not Git Bash (see scripts\build.ps1).
#>
param(
    [switch]$Build,
    [switch]$Patch,
    [switch]$NoBump,
    [string]$Notes = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'publish\filemar.exe'
# The plugin host ships next to filemar.exe (and is replaced with it by the self-update).
$hostExe = Join-Path $root 'publish\filemar-plugin-host.exe'

if ($Build) {
    & (Join-Path $PSScriptRoot 'build.ps1') -Patch:$Patch -NoBump:$NoBump
} elseif (-not (Test-Path $exe) -or -not (Test-Path $hostExe)) {
    & (Join-Path $PSScriptRoot 'build.ps1') -NoBump
}
if (-not (Test-Path $exe)) { throw "No program at $exe." }
if (-not (Test-Path $hostExe)) { throw "No plugin host at $hostExe." }

$content = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
$match = [regex]::Match($content, '(?ms)^\[workspace\.package\]\s*?^version\s*=\s*"(\d+\.\d+\.\d+)"')
if (-not $match.Success) { throw 'No version found in [workspace.package] of Cargo.toml.' }
$version = $match.Groups[1].Value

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
    Copy-Item $hostExe $stage
    Copy-Item (Join-Path $PSScriptRoot 'install.ps1') $stage
    $readme = Join-Path $root 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $stage }
    $exeHash = Get-Sha256 (Join-Path $stage 'filemar.exe')
    $hostHash = Get-Sha256 (Join-Path $stage 'filemar-plugin-host.exe')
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
    date     = (Get-Date -Format 'yyyy-MM-dd')
    notes    = $Notes
    packages = [ordered]@{
        zip = [ordered]@{
            url        = $zipName
            size       = $zipSize
            sha256     = (Get-Sha256 $zip)
            exe        = 'filemar.exe'
            exe_sha256 = $exeHash
            companions = @([ordered]@{ path = 'filemar-plugin-host.exe'; sha256 = $hostHash })
        }
    }
}
$json = $manifest | ConvertTo-Json -Depth 5
[IO.File]::WriteAllText("$manifestPath.tmp", $json + "`n", (New-Object Text.UTF8Encoding $false))
Move-Item "$manifestPath.tmp" $manifestPath -Force
Write-Host "Manifest: $manifestPath" -ForegroundColor Green
Write-Host 'Publish with: python scripts\publish.py --codeberg   (or --share <folder>)'
