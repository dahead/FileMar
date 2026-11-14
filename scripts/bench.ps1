<#
.SYNOPSIS
    Runs the filemar benchmarks and compares them with this machine's baseline
    (benchmarks\baseline-<host>.json). Fails if a benchmark is more than 10 % slower.
.PARAMETER SaveBaseline
    Store the results as the new baseline instead of comparing.
.PARAMETER AddNew
    Compare as usual, then add benchmarks that are not in the baseline yet (existing values stay).
.NOTES
    Run from PowerShell, not Git Bash (the MSVC linker is shadowed there).
#>
param([switch]$SaveBaseline, [switch]$AddNew)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    & cargo bench -p filemar-core -p filemar-platform -p filemar-plugin-host --benches
    if ($LASTEXITCODE -ne 0) { throw "cargo bench failed ($LASTEXITCODE)." }
    $compareArgs = @((Join-Path $PSScriptRoot 'bench_compare.py'))
    if ($SaveBaseline) { $compareArgs += '--save' }
    if ($AddNew) { $compareArgs += '--add-new' }
    & python @compareArgs
    if ($LASTEXITCODE -ne 0) { throw 'Benchmark comparison failed (see above).' }
}
finally {
    Pop-Location
}
