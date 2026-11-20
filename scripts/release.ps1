<#
.SYNOPSIS
    Makes release ZIPs from a git commit or tag (exactly what is committed, never uncommitted changes):
      dist\filemar-<v>-windows-<arch>.zip   filemar.exe, install.ps1, README.md, SHA256SUMS.txt at the root (the
                                            deploy.ps1 format)
      dist\filemar-<v>-src.zip              the source code of that commit (git archive)
    The version is the one in [workspace.package] of that commit's Cargo.toml (bump it with scripts\build.ps1).
    Nothing is pushed or published; the update manifest and Codeberg upload stay with deploy.ps1 / publish.py.
    The Linux counterpart is scripts/release.sh.
.PARAMETER Ref
    The commit or tag to release (default HEAD, which needs a clean working tree).
.PARAMETER Tag
    Create the annotated tag v<version> on that commit (local; push it yourself: git push origin v<version>).
.PARAMETER SkipTests
    Do not run the tests before building.
.PARAMETER SrcOnly
    Only the source ZIP, no build.
.NOTES
    Run from PowerShell, not Git Bash: Git Bash's /usr/bin/link shadows the MSVC linker.
#>
param(
    [string]$Ref = 'HEAD',
    [switch]$Tag,
    [switch]$SkipTests,
    [switch]$SrcOnly
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Invoke-Native {
    $exe, $rest = $args
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "$exe $($rest -join ' ') failed ($LASTEXITCODE)." }
}

function Get-Sha256([string]$path) { (Get-FileHash $path -Algorithm SHA256).Hash.ToLowerInvariant() }

Push-Location $root
$stage = $null
$savedTargetDir = $env:CARGO_TARGET_DIR
try {
    $commit = (& git rev-parse --verify --quiet "$Ref^{commit}")
    if ($LASTEXITCODE -ne 0 -or -not $commit) { throw "Unknown commit or tag: $Ref" }
    if ($Ref -eq 'HEAD' -and (& git status --porcelain --untracked-files=no)) {
        throw 'The working tree has uncommitted changes - commit them first (the release is built from the commit).'
    }
    $cargoToml = (& git show "${commit}:Cargo.toml") -join "`n"
    $match = [regex]::Match($cargoToml, '(?ms)^\[workspace\.package\][ \t]*$(?:(?!^\[).)*?^version\s*=\s*"(\d+\.\d+\.\d+)"')
    if (-not $match.Success) { throw "No version in [workspace.package] of $Ref." }
    $version = $match.Groups[1].Value
    $short = (& git rev-parse --short $commit)
    Write-Host "filemar $version from $Ref ($short)" -ForegroundColor Cyan

    if ($Tag) {
        $name = "v$version"
        $existing = (& git rev-parse --verify --quiet "refs/tags/$name^{commit}")
        if ($LASTEXITCODE -eq 0 -and $existing) {
            if ($existing -ne $commit) { throw "Tag $name already exists on another commit." }
            Write-Host "Tag $name exists already"
        } else {
            Invoke-Native git tag -a $name -m "filemar $version" $commit
            Write-Host "Created tag $name (push it with: git push origin $name)"
        }
    }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    $top = "filemar-$version"
    $srcZip = Join-Path $dist "filemar-$version-src.zip"
    Invoke-Native git archive --format=zip "--prefix=$top/" -o $srcZip $commit
    Write-Host ('Source:   {0} ({1:N1} MB)' -f $srcZip, ((Get-Item $srcZip).Length / 1MB)) -ForegroundColor Green
    if ($SrcOnly) { return }

    # ---- Build from a clean export of the commit ----------------------------------------------------------
    $stage = Join-Path ([IO.Path]::GetTempPath()) "filemar-release-$version-$PID"
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    New-Item -ItemType Directory $stage | Out-Null
    $export = Join-Path $stage 'export.zip'
    Invoke-Native git archive --format=zip '--prefix=src/' -o $export $commit
    Expand-Archive -Path $export -DestinationPath $stage
    $src = Join-Path $stage 'src'
    # Own target folder: keeps the build cache between releases without mixing with the working tree's builds.
    $env:CARGO_TARGET_DIR = Join-Path $root 'target\release-export'
    Push-Location $src
    try {
        if (-not $SkipTests) {
            Write-Host 'Running all tests ...' -ForegroundColor Cyan
            Invoke-Native cargo test -q --workspace --locked
        }
        Write-Host 'Building ...' -ForegroundColor Cyan
        # Public ZIPs use the fat-LTO profile `dist`; commits from before it existed have only `release`.
        $buildProfile = if ($cargoToml -match '(?m)^\[profile\.dist\]') { 'dist' } else { 'release' }
        # The export has no .git: the build number of the commit comes in from here (crates\filemar\build.rs).
        $count = (& git -C $root rev-list --count $commit).Trim()
        $short = (& git -C $root rev-parse --short=7 $commit).Trim()
        $savedBuild = $env:FILEMAR_BUILD
        $env:FILEMAR_BUILD = "$count ($short)"
        try {
            Invoke-Native cargo build --profile $buildProfile --locked -p filemar
        } finally {
            $env:FILEMAR_BUILD = $savedBuild
        }
    } finally {
        Pop-Location
    }
    $exe = Join-Path $env:CARGO_TARGET_DIR "$buildProfile\filemar.exe"

    $arch = switch ($env:PROCESSOR_ARCHITECTURE) {
        'ARM64' { 'aarch64' }
        default { 'x86_64' }
    }
    $zip = Join-Path $dist "filemar-$version-windows-$arch.zip"
    $pkg = Join-Path $stage 'pkg'
    New-Item -ItemType Directory $pkg | Out-Null
    Copy-Item $exe $pkg
    $installer = Join-Path $src 'scripts\install.ps1'
    # Commits from before install.ps1 existed get the current one.
    if (-not (Test-Path $installer)) { $installer = Join-Path $PSScriptRoot 'install.ps1' }
    Copy-Item $installer $pkg
    $readme = Join-Path $src 'README.md'
    if (Test-Path $readme) { Copy-Item $readme $pkg }
    $sums = Get-ChildItem $pkg -File | Sort-Object Name |
        ForEach-Object { '{0}  {1}' -f (Get-Sha256 $_.FullName), $_.Name }
    [IO.File]::WriteAllText((Join-Path $pkg 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"),
        (New-Object Text.UTF8Encoding $false))
    if (Test-Path $zip) { Remove-Item $zip -Force }
    Compress-Archive -Path (Join-Path $pkg '*') -DestinationPath $zip -CompressionLevel Optimal
    Write-Host ('Program:  {0} ({1:N1} MB)' -f $zip, ((Get-Item $zip).Length / 1MB)) -ForegroundColor Green
    Write-Host 'Users unpack it and run install.ps1, or start filemar.exe where it is (it updates itself).'
} finally {
    $env:CARGO_TARGET_DIR = $savedTargetDir
    if ($stage -and (Test-Path $stage)) { Remove-Item $stage -Recurse -Force }
    Pop-Location
}
