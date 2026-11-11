<#
.SYNOPSIS
    Checks a checkout of filemar on Windows in one go, e.g. after a git pull: formatting, clippy, all tests, a build
    and the functional self-tests (docs\bench-mode.md). Linux: scripts/test.sh with the same steps.
.DESCRIPTION
    Every step runs (a step that needs a failed one is skipped); the summary at the end lists them, and the exit
    code is 0 only when all passed. The self-test opens a filemar window, drives it and closes it again (it runs
    with a configuration of its own in the result folder, so the user's settings and session are not touched).
    The results (log, screenshots) go to target\selftest\<date-time>\.
.PARAMETER Pull
    git pull --ff-only first (stops when that is not possible; nothing is discarded).
.PARAMETER Release
    Build and self-test the release build (default: debug, which keeps a console window with filemar's output).
.PARAMETER Quick
    Only formatting, clippy and the tests.
.PARAMETER NoSelfTest
    Everything except the self-test.
.PARAMETER Groups
    Self-test groups, comma separated (default: every functional group, see docs\bench-mode.md).
.PARAMETER Cross
    Also run clippy on the platform crate for Linux (rustup target add x86_64-unknown-linux-gnu).
.PARAMETER TimeoutMinutes
    The self-test is stopped after this many minutes (default 30).
.EXAMPLE
    .\scripts\test.ps1 -Pull
.EXAMPLE
    .\scripts\test.ps1 -Release -Groups plugins,memory
.NOTES
    Run from PowerShell, not Git Bash (Git Bash's /usr/bin/link shadows the MSVC linker).
    Blocked script? powershell -ExecutionPolicy Bypass -File .\scripts\test.ps1
#>
param(
    [switch]$Pull,
    [switch]$Release,
    [switch]$Quick,
    [switch]$NoSelfTest,
    [string]$Groups = '',
    [switch]$Cross,
    [int]$TimeoutMinutes = 30
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$allGroups = 'fileops,groups,sessions,rename,zip,typeahead,network,shell,show,memory,plugins,windows,exit'
$label = if ($Groups) { $Groups } else { 'all groups' }
if (-not $Groups) { $Groups = $allGroups }
$profileName = if ($Release) { 'release' } else { 'debug' }
$steps = New-Object System.Collections.ArrayList
$started = Get-Date

# Runs $Action (a script block that returns $true / $false or throws) and records the result.
function Invoke-Step([string]$Name, [scriptblock]$Action) {
    Write-Host ''
    Write-Host "==> $Name" -ForegroundColor Cyan
    $t0 = Get-Date
    $ok = $false
    # The block's last output is its result (stray output before it must not count as success).
    try { $r = @(& $Action); $ok = ($r.Count -gt 0) -and ($r[-1] -eq $true) } catch { Write-Host $_ -ForegroundColor Red }
    $secs = [int]((Get-Date) - $t0).TotalSeconds
    $state = if ($ok) { "passed  ($secs s)" } else { "FAILED  ($secs s)" }
    [void]$steps.Add([pscustomobject]@{ Name = $Name; Result = $state })
    return $ok
}

function Skip-Step([string]$Name, [string]$Why) {
    [void]$steps.Add([pscustomobject]@{ Name = $Name; Result = "skipped ($Why)" })
}

# cargo with its output on the console; $true when it succeeded. Pass "--" quoted: PowerShell eats a bare -- in a
# function call.
function Test-Cargo {
    & cargo @args | Out-Host
    return ($LASTEXITCODE -eq 0)
}

Push-Location $root
try {
    # ---- Git ----------------------------------------------------------------------------------------------------
    $dirty = git status --porcelain --untracked-files=no
    if ($Pull) {
        if ($dirty) {
            Write-Host 'Uncommitted changes - not pulling (commit or stash them first):' -ForegroundColor Red
            git status --short --untracked-files=no
            exit 1
        }
        git pull --ff-only
        if ($LASTEXITCODE -ne 0) {
            Write-Host 'git pull --ff-only failed - resolve it by hand, nothing was changed.' -ForegroundColor Red
            exit 1
        }
    }
    Write-Host ("filemar {0} at {1}" -f (git rev-parse --abbrev-ref HEAD), (git log -1 --format='%h %s'))
    if (git status --porcelain --untracked-files=no) { Write-Host 'Note: the working tree has uncommitted changes.' }

    # ---- Static checks and tests --------------------------------------------------------------------------------
    [void](Invoke-Step 'Formatting' { Test-Cargo fmt --all --check })
    [void](Invoke-Step 'Clippy' { Test-Cargo clippy -q --workspace --all-targets '--' -D warnings })
    if ($Cross) {
        [void](Invoke-Step 'Clippy (platform crate for Linux)' {
            Test-Cargo clippy -q --lib --target x86_64-unknown-linux-gnu -p filemar-platform '--' -D warnings
        })
    }
    [void](Invoke-Step 'Tests (incl. the 600-line limit)' { Test-Cargo test -q --workspace })

    # ---- Build --------------------------------------------------------------------------------------------------
    $built = $false
    if ($Quick) {
        Skip-Step 'Build' '-Quick'
    } else {
        $built = Invoke-Step "Build ($profileName)" {
            $flags = @('build', '-p', 'filemar', '-p', 'filemar-plugin-host')
            if ($Release) { $flags += '--release' }
            if (-not (Test-Cargo @flags)) { return $false }
            # The fault plugin drives the self-test group "plugins"; filemar looks for its debug build.
            Test-Cargo build -q --manifest-path crates\filemar-plugin-host\tests\fault-plugin\Cargo.toml `
                --target-dir target\fault-plugin
        }
    }

    # ---- Self-test ----------------------------------------------------------------------------------------------
    $out = Join-Path $root ('target\selftest\' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    $log = Join-Path $out 'selftest.log'
    if ($Quick -or $NoSelfTest) {
        Skip-Step 'Self-test' 'not requested'
    } elseif (-not $built) {
        Skip-Step 'Self-test' 'the build failed'
    } else {
        [void](Invoke-Step "Self-test ($label)" {
            New-Item -ItemType Directory -Force (Join-Path $out 'config') | Out-Null
            $exe = Join-Path $root "target\$profileName\filemar.exe"
            $vars = @{
                FILEMAR_BENCH      = $log
                FILEMAR_BENCH_ONLY = $Groups
                FILEMAR_CONFIG_DIR = (Join-Path $out 'config')
            }
            $saved = @{}
            foreach ($k in $vars.Keys) {
                $saved[$k] = [Environment]::GetEnvironmentVariable($k, 'Process')
                [Environment]::SetEnvironmentVariable($k, $vars[$k], 'Process')
            }
            try {
                Write-Host "Self-test running: $Groups (log: $log)"
                $proc = Start-Process -FilePath $exe -NoNewWindow -PassThru
                if (-not $proc.WaitForExit($TimeoutMinutes * 60 * 1000)) {
                    Stop-Process -Id $proc.Id -Force
                    Get-Process filemar-plugin-host -ErrorAction SilentlyContinue |
                        Where-Object { $_.Path -like "$root*" } | Stop-Process -Force
                    Add-Content $log "FAILED: the self-test was still running after $TimeoutMinutes min"
                    Write-Host "FAILED: the self-test was still running after $TimeoutMinutes min" -ForegroundColor Red
                    return $false
                }
            } finally {
                foreach ($k in $vars.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k], 'Process') }
            }
            if (-not (Test-Path $log) -or (Get-Item $log).Length -eq 0) {
                Write-Host 'No self-test log - filemar did not start?' -ForegroundColor Red
                return $false
            }
            $lines = Get-Content $log
            Write-Host ''
            $lines | Where-Object { $_ -match '^.+: \d+ passed, \d+ failed' } | ForEach-Object { Write-Host $_ }
            $failed = @($lines | Where-Object { $_ -cmatch '\bFAILED\b' })
            if ($failed.Count -gt 0) {
                Write-Host ''
                $failed | ForEach-Object { Write-Host $_ -ForegroundColor Red }
                Write-Host "$($failed.Count) failed check(s), details in $log"
                return $false
            }
            if (-not ($lines | Where-Object { $_ -match ': \d+ passed' })) {
                Write-Host "No group finished - see $log" -ForegroundColor Red
                return $false
            }
            return $true
        })
    }

    # ---- Summary ------------------------------------------------------------------------------------------------
    $total = (Get-Date) - $started
    Write-Host ''
    Write-Host ("Summary ({0} min {1} s):" -f [int][math]::Floor($total.TotalMinutes), $total.Seconds)
    $status = 0
    foreach ($s in $steps) {
        $color = if ($s.Result -like 'FAILED*') { 'Red' } elseif ($s.Result -like 'passed*') { 'Green' } else { 'Gray' }
        Write-Host ('  {0,-48} {1}' -f $s.Name, $s.Result) -ForegroundColor $color
        if ($s.Result -like 'FAILED*') { $status = 1 }
    }
    if (Test-Path $out) { Write-Host "Self-test results: $out" }
    exit $status
} finally {
    Pop-Location
}
