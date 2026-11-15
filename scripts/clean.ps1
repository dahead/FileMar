<#
.SYNOPSIS
    Deletes every build output of the repository: all target\ folders (the workspace's and nested ones such as
    tools\vpointer\target), publish\, dist\ and stray *.pdb files. Source files and tracked files are never touched.
    The next build starts from scratch (GPUI is compiled again: minutes, several GB).
.PARAMETER DryRun
    List what would be deleted, delete nothing.
#>
param(
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

# Build output folders, without descending into them; .git is skipped.
function Find-Targets([string]$dir) {
    foreach ($child in Get-ChildItem -LiteralPath $dir -Directory -Force) {
        if ($child.Name -eq '.git') { continue }
        if ($child.Name -eq 'target') { $child.FullName; continue }
        Find-Targets $child.FullName
    }
}

$targets = @()
foreach ($dir in 'publish', 'dist') {
    if (Test-Path -LiteralPath $dir) { $targets += (Resolve-Path -LiteralPath $dir).Path }
}
$targets += @(Find-Targets $root)
$targets += @(Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.pdb' -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -notmatch '[\\/](\.git|target|publish|dist)[\\/]' } |
    ForEach-Object { $_.FullName })

if ($targets.Count -eq 0) {
    Write-Host 'Nothing to clean.'
    exit 0
}
foreach ($path in $targets) {
    $relative = $path.Substring($root.Length).TrimStart('\', '/')
    # Only ignored paths are build output; a tracked file or folder named like one is kept.
    git -C $root ls-files --error-unmatch -- $relative 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host "keeping tracked $relative"
        continue
    }
    if ($DryRun) {
        Write-Host "would delete $relative"
    } else {
        Write-Host "deleting $relative"
        Remove-Item -LiteralPath $path -Recurse -Force
    }
}
