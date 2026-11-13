<#
.SYNOPSIS
    Everything to check filemar on Windows, one topic after the other: the automated checks (scripts\test.ps1: format,
    clippy, every test incl. the Windows-only ones, release build, self-test), the install (scripts\build.ps1, then
    scripts\check-install.ps1, which leaves filemar installed) and the checks by hand (scripts\manual-checks.ps1).
.DESCRIPTION
    Each part is a script of its own that also runs alone; this one runs them in order and sums up. A failed part
    does not stop the later ones, except that the install is not checked without a build. The exit code is 0 only
    when every part that ran passed.
.PARAMETER Pull
    git pull --ff-only first (passed to test.ps1).
.PARAMETER Skip
    Parts to leave out: tests, install, manual (comma separated).
.PARAMETER Topic
    Only these topics of the checks by hand (manual-checks.ps1 -List shows them).
.PARAMETER Resume
    Continue the checks by hand in this results file ("last": the newest).
.EXAMPLE
    .\scripts\windows-checks.ps1 -Pull
.EXAMPLE
    .\scripts\windows-checks.ps1 -Skip tests -Topic copy,drag
.NOTES
    Run from PowerShell, not Git Bash (Git Bash's /usr/bin/link shadows the MSVC linker).
    Blocked script? powershell -ExecutionPolicy Bypass -File .\scripts\windows-checks.ps1
#>
param(
    [switch]$Pull,
    [string[]]$Skip = @(),
    [string[]]$Topic = @(),
    [string]$Resume = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$Skip = @($Skip | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($s in $Skip) { if ($s -notin 'tests', 'install', 'manual') { throw "Unknown part '$s' (tests, install, manual)." } }
$parts = New-Object System.Collections.ArrayList

# Runs one part's script in a PowerShell of its own (each ends with exit) in this console - colors and questions
# work as when it runs alone - and records its exit code.
function Invoke-Part([string]$Name, [string]$Script, [string[]]$Arguments) {
    Write-Host "`n######## $Name ########" -ForegroundColor Magenta
    $t0 = Get-Date
    $line = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot $Script)) + $Arguments |
        ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }
    $code = (Start-Process powershell.exe -ArgumentList ($line -join ' ') -NoNewWindow -Wait -PassThru).ExitCode
    $minutes = [math]::Round(((Get-Date) - $t0).TotalMinutes, 1)
    $result = if ($code -eq 0) { "passed  ($minutes min)" } else { "FAILED  ($minutes min, exit code $code)" }
    [void]$parts.Add([pscustomobject]@{ Part = $Name; Result = $result })
    return $code -eq 0
}

function Skip-Part([string]$Name, [string]$Why) {
    [void]$parts.Add([pscustomobject]@{ Part = $Name; Result = "skipped ($Why)" })
}

if ('tests' -in $Skip) { Skip-Part 'Automated checks' '-Skip tests' }
else {
    $testArgs = @('-Release')
    if ($Pull) { $testArgs += '-Pull' }
    [void](Invoke-Part 'Automated checks' 'test.ps1' $testArgs)
}

if ('install' -in $Skip) { Skip-Part 'Install' '-Skip install' }
elseif (Invoke-Part 'Release build into publish\' 'build.ps1' @()) {
    [void](Invoke-Part 'Install' 'check-install.ps1' @('-Binary', (Join-Path $root 'publish\filemar.exe')))
} else { Skip-Part 'Install' 'no build' }

if ('manual' -in $Skip) { Skip-Part 'Checks by hand' '-Skip manual' }
else {
    $manualArgs = @()
    if ($Topic.Count) { $manualArgs += @('-Topic', ($Topic -join ',')) }
    if ($Resume) { $manualArgs += @('-Resume', $Resume) }
    [void](Invoke-Part 'Checks by hand' 'manual-checks.ps1' $manualArgs)
}

Write-Host ''
$parts | Format-Table -AutoSize | Out-Host
$failed = @($parts | Where-Object { $_.Result -like 'FAILED*' })
Write-Host 'Logs: target\selftest\ (self-test), target\checks\ (install), target\manual-checks\ (by hand)'
if ($failed.Count) { exit 1 }
exit 0
