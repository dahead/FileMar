<#
.SYNOPSIS
    Runs the filemar benchmarks and compares them with this machine's baseline
    (benchmarks\baseline-<host>.json). Fails if a benchmark is more than 10 % slower.
.PARAMETER SaveBaseline
    Store the results as the new baseline instead of comparing.
.NOTES
    Run from PowerShell, not Git Bash (the MSVC linker is shadowed there).
#>
param([switch]$SaveBaseline)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    & cargo bench -p filemar-core --bench listing
    if ($LASTEXITCODE -ne 0) { throw "cargo bench failed ($LASTEXITCODE)." }
    $compareArgs = @((Join-Path $PSScriptRoot 'bench_compare.py'))
    if ($SaveBaseline) { $compareArgs += '--save' }
    & python @compareArgs
    if ($LASTEXITCODE -ne 0) { throw 'Benchmark comparison failed (see above).' }
}
finally {
    Pop-Location
}
