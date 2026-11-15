<#
.SYNOPSIS
    Packs the filemar.exe built by scripts\build.ps1 -Dist (.\publish; it does not build) into .\dist\filemar-<Version>-windows-<arch>.zip (filemar.exe,
    filemar-plugin-host.exe, install.ps1, README.md and SHA256SUMS.txt at the ZIP root, filemar's own plugins in plugins\<id>\) and writes the update
    manifest .\dist\filemar-update-windows-<arch>.json last.
    Publishing (Codeberg release or a share) is scripts\publish.py; the format is in docs\releases.md.
.PARAMETER Notes
    Short text about the version, shown in the app's update notification.
.NOTES
    Run from PowerShell, not Git Bash (see scripts\build.ps1).
#>
param(
    [string]$Notes = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'publish\filemar.exe'
# The plugin host ships next to filemar.exe (and is replaced with it by the self-update).
$hostExe = Join-Path $root 'publish\filemar-plugin-host.exe'

if (-not (Test-Path $exe)) { throw "No program at $exe (run scripts\build.ps1 first)." }
if (-not (Test-Path $hostExe)) { throw "No plugin host at $hostExe (run scripts\build.ps1 first)." }
# filemar's own plugins come with it (off until turned on); the self-update replaces them with the program.
$plugins = Join-Path $root 'publish\plugins'
if (-not (Test-Path $plugins)) { throw "No plugins at $plugins (run scripts\build.ps1 first)." }
# Public packages are the fat-LTO build only (build.ps1 writes the profile it used into publish\.profile).
$builtWith = Get-Content (Join-Path $root 'publish\.profile') -ErrorAction SilentlyContinue
if ($builtWith -ne 'dist') { throw 'publish\ is not a public build: run scripts\build.ps1 -Dist first.' }

$content = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
$match = [regex]::Match($content, '(?ms)^\[workspace\.package\][ \t]*$(?:(?!^\[).)*?^version\s*=\s*"(\d+\.\d+\.\d+)"')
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
    Copy-Item $plugins (Join-Path $stage 'plugins') -Recurse
    $exeHash = Get-Sha256 (Join-Path $stage 'filemar.exe')
    $hostHash = Get-Sha256 (Join-Path $stage 'filemar-plugin-host.exe')
    # Every file with its path in the ZIP ('/' between folders); the paths below are all spelled like $base.
    $base = (Get-Item $stage).FullName.TrimEnd('\')
    $files = Get-ChildItem $base -File -Recurse | ForEach-Object {
        [pscustomobject]@{ Name = $_.FullName.Substring($base.Length + 1).Replace('\', '/'); Path = $_.FullName }
    } | Sort-Object { $_.Name.Contains('/') }, Name
    $sums = $files | ForEach-Object { '{0}  {1}' -f (Get-Sha256 $_.Path), $_.Name }
    [IO.File]::WriteAllText((Join-Path $stage 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
    $pluginFiles = @($files | Where-Object { $_.Name.StartsWith('plugins/') } | ForEach-Object {
        [ordered]@{ path = $_.Name; sha256 = (Get-Sha256 $_.Path) }
    })
    # Compress-Archive of Windows PowerShell 5.1 writes '\' into the entry names; the self-update looks for '/'.
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
    try {
        foreach ($file in @($files) + @([pscustomobject]@{ Name = 'SHA256SUMS.txt'; Path = (Join-Path $stage 'SHA256SUMS.txt') })) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.Path, $file.Name, 'Optimal')
        }
    } finally {
        $archive.Dispose()
    }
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
            plugin_files = $pluginFiles
        }
    }
}
$json = $manifest | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText("$manifestPath.tmp", $json + "`n", (New-Object Text.UTF8Encoding $false))
Move-Item "$manifestPath.tmp" $manifestPath -Force
Write-Host "Manifest: $manifestPath" -ForegroundColor Green
Write-Host 'Publish with: python scripts\publish.py --codeberg   (or --share <folder>)'
