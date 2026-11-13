<#
.SYNOPSIS
    The checks of filemar on Windows that need a person: prepares test files, starts filemar on them, asks every
    check of scripts\manual-checks.psd1 (what to do, what should happen) and records the answers.
.DESCRIPTION
    The answers go to target\manual-checks\results-<date-time>.md as they are given; -Resume continues such a file
    (only the checks without an answer are asked). The test files are made once in target\manual-checks\fixtures
    (-Fresh makes them again): a 2 GB file, named streams, hidden / system / read-only files, a folder deeper than
    300 characters, a junction and links, names with & and %, search results in two folders, duplicates, a PDF, a
    Git repository (when Git is installed) and a Blu-ray disc image.
    The checks themselves live in manual-checks.psd1 (topic, steps, expected result, what a check needs).
.PARAMETER Topic
    Only these topics, comma separated (-List shows them).
.PARAMETER List
    List the topics and checks and stop.
.PARAMETER Resume
    A results file to continue, or "last" for the newest one.
.PARAMETER Binary
    The filemar.exe to start (default: the installed one, else publish\, else target\release\).
.PARAMETER Isolated
    Start filemar with a configuration of its own (target\manual-checks\config) instead of the user's.
.PARAMETER NoStart
    Do not start filemar (it runs already).
.PARAMETER Fresh
    Remove and make the test files again.
.EXAMPLE
    .\scripts\manual-checks.ps1 -Topic window,copy
.EXAMPLE
    .\scripts\manual-checks.ps1 -Resume last
.NOTES
    Blocked script? powershell -ExecutionPolicy Bypass -File .\scripts\manual-checks.ps1
#>
param(
    [string[]]$Topic = @(),
    [switch]$List,
    [string]$Resume = '',
    [string]$Binary = '',
    [switch]$Isolated,
    [switch]$NoStart,
    [switch]$Fresh
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$data = Import-PowerShellDataFile (Join-Path $PSScriptRoot 'manual-checks.psd1')
$Topic = @($Topic | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
foreach ($id in $Topic) {
    if (-not ($data.Topics | Where-Object { $_.Id -eq $id })) {
        throw "Unknown topic '$id'; topics: $(($data.Topics | ForEach-Object { $_.Id }) -join ', ')"
    }
}
$topics = @($data.Topics | Where-Object { $Topic.Count -eq 0 -or $Topic -contains $_.Id })

if ($List) {
    foreach ($t in $topics) {
        Write-Host "$($t.Id) - $($t.Title)" -ForegroundColor Cyan
        foreach ($c in $t.Checks) {
            $needs = if ($c.Needs) { "  (needs $($c.Needs))" } else { '' }
            Write-Host "    $($c.Id) - $($c.Title)$needs"
        }
    }
    exit 0
}

$out = Join-Path $root 'target\manual-checks'
$fixtures = Join-Path $out 'fixtures'
New-Item -ItemType Directory -Force $out | Out-Null

if (-not $Binary) {
    $candidates = @((Join-Path $env:LOCALAPPDATA 'Programs\filemar\filemar.exe'), (Join-Path $env:ProgramFiles 'filemar\filemar.exe'),
        (Join-Path $root 'publish\filemar.exe'), (Join-Path $root 'target\release\filemar.exe'))
    $Binary = @($candidates | Where-Object { Test-Path $_ } | Select-Object -First 1)[0]
}
if (-not $NoStart -and (-not $Binary -or -not (Test-Path $Binary))) {
    throw 'No filemar.exe found: install it (scripts\install.ps1), build it (scripts\build.ps1) or pass -Binary.'
}

Add-Type -Namespace Filemar -Name LongPath -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool CreateDirectoryW(string path, IntPtr security);
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern bool MoveFileW(string from, string to);
'@

# Runs a cmd.exe command line as it is written (mklink, rd), its output hidden; $true when it succeeded.
function Invoke-Cmd([string]$Line) {
    $p = Start-Process cmd.exe -ArgumentList "/d /c $Line >nul 2>&1" -NoNewWindow -Wait -PassThru
    return $p.ExitCode -eq 0
}

function Remove-Fixtures {
    Get-DiskImage -ImagePath (Join-Path $fixtures 'bluray.iso') -ErrorAction SilentlyContinue |
        Where-Object Attached | Dismount-DiskImage -ErrorAction SilentlyContinue | Out-Null
    [void](Invoke-Cmd "attrib -r -h -s /s /d `"$fixtures\*`"")
    [void](Invoke-Cmd "rd /s /q `"\\?\$fixtures`"")
    if (Test-Path $fixtures) { throw "Could not remove $fixtures (is a file in it open?)." }
}

# A one-page PDF ("filemar preview check").
function New-Pdf([string]$Path) {
    $text = 'BT /F1 24 Tf 72 760 Td (filemar preview check) Tj ET'
    $objects = @(
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
        "<< /Length $($text.Length) >>`nstream`n$text`nendstream",
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
    $pdf = New-Object Text.StringBuilder
    [void]$pdf.Append("%PDF-1.4`n")
    $offsets = @()
    for ($i = 0; $i -lt $objects.Count; $i++) {
        $offsets += $pdf.Length
        [void]$pdf.Append("$($i + 1) 0 obj`n$($objects[$i])`nendobj`n")
    }
    $xref = $pdf.Length
    [void]$pdf.Append("xref`n0 $($objects.Count + 1)`n0000000000 65535 f `n")
    foreach ($o in $offsets) { [void]$pdf.Append(('{0:D10} 00000 n ' -f $o) + "`n") }
    [void]$pdf.Append("trailer`n<< /Size $($objects.Count + 1) /Root 1 0 R >>`nstartxref`n$xref`n%%EOF`n")
    [IO.File]::WriteAllText($Path, $pdf.ToString(), [Text.Encoding]::ASCII)
}

# A UDF disc image of $Source (Windows' own IMAPI2), labeled $Label.
function New-Iso([string]$Source, [string]$Path, [string]$Label) {
    if (-not ('Filemar.IsoWriter' -as [type])) {
        Add-Type -TypeDefinition @'
namespace Filemar {
    using System.Runtime.InteropServices;
    public static class IsoWriter {
        public static void Save(object stream, string path) {
            var input = (System.Runtime.InteropServices.ComTypes.IStream)stream;
            var buffer = new byte[65536];
            var read = Marshal.AllocHGlobal(4);
            try {
                using (var output = System.IO.File.Create(path)) {
                    while (true) {
                        input.Read(buffer, buffer.Length, read);
                        int n = Marshal.ReadInt32(read);
                        if (n <= 0) break;
                        output.Write(buffer, 0, n);
                    }
                }
            } finally { Marshal.FreeHGlobal(read); }
        }
    }
}
'@
    }
    $image = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
    $image.FileSystemsToCreate = 4
    $image.VolumeName = $Label
    $image.Root.AddTree($Source, $false)
    [Filemar.IsoWriter]::Save($image.CreateResultImage().ImageStream, $Path)
}

function New-Fixtures {
    # Raise the number when the test files change: older ones are made again.
    $done = Join-Path $fixtures '.complete-2'
    if ((Test-Path $fixtures) -and ($Fresh -or -not (Test-Path $done))) { Remove-Fixtures }
    if (Test-Path $done) { return }
    Write-Host "Making the test files in $fixtures ..."
    $dirs = 'copy\target', 'links', 'names\R&D 50%', 'search\a', 'search\b', 'dupes', 'preview', 'bluray\BDMV\STREAM'
    foreach ($d in $dirs) { New-Item -ItemType Directory -Force (Join-Path $fixtures $d) | Out-Null }

    $copy = Join-Path $fixtures 'copy'
    $big = [IO.File]::Create((Join-Path $copy 'big.bin'))
    try { $big.SetLength(2GB) } finally { $big.Dispose() }
    Set-Content (Join-Path $copy 'streams.txt') 'main content'
    Set-Content (Join-Path $copy 'streams.txt') -Stream meta 'the named stream came along'
    Set-Content (Join-Path $copy 'hidden-system.txt') 'hidden and system'
    (Get-Item (Join-Path $copy 'hidden-system.txt')).Attributes = 'Hidden, System, Archive'
    Set-Content (Join-Path $copy 'read-only.txt') 'read-only'
    (Get-Item (Join-Path $copy 'read-only.txt')).IsReadOnly = $true
    Set-Content (Join-Path $copy 'dated.txt') 'dated'
    $dated = Get-Item (Join-Path $copy 'dated.txt')
    $dated.CreationTime = Get-Date '2001-09-09 03:46:40'
    $dated.LastWriteTime = Get-Date '2001-09-09 04:46:40'

    # Deeper than 300 characters: only the \\?\ form of the kernel's functions gets there.
    $deep = Join-Path $fixtures 'long'
    [void][Filemar.LongPath]::CreateDirectoryW("\\?\$deep", [IntPtr]::Zero)
    while ($deep.Length -lt 320) {
        $deep = Join-Path $deep 'a folder with a long name for the path'
        if (-not [Filemar.LongPath]::CreateDirectoryW("\\?\$deep", [IntPtr]::Zero)) { throw "Could not create $deep" }
    }
    Set-Content (Join-Path $fixtures 'deep.txt') 'deep'
    if (-not [Filemar.LongPath]::MoveFileW("\\?\$fixtures\deep.txt", "\\?\$deep\deep.txt")) { throw 'Could not move deep.txt' }

    $links = Join-Path $fixtures 'links'
    Set-Content (Join-Path $links 'a.txt') 'A'
    if (-not (Invoke-Cmd "mklink /J `"$links\junction`" `"$fixtures\search`"")) { throw 'mklink /J failed' }
    $symlinks = (Invoke-Cmd "mklink `"$links\to file`" a.txt") -and (Invoke-Cmd "mklink /D `"$links\to folder`" `"$fixtures\search`"")
    if (-not $symlinks) { Write-Host '  (no symbolic links: Developer Mode is off - the junction is there)' -ForegroundColor Yellow }

    # A name beyond ASCII, written with char codes: Windows PowerShell reads this script as ANSI.
    Set-Content (Join-Path $fixtures "names\R&D 50%\Gr$([char]0xFC)$([char]0xDF)e.txt") 'names'
    # Two names: two files of the same name would stop the drop at Explorer's "Replace or Skip".
    Set-Content (Join-Path $fixtures 'search\a\report-a.txt') 'A'
    Set-Content (Join-Path $fixtures 'search\b\report-b.txt') 'B'
    foreach ($name in 'copy 1.txt', 'copy 2.txt') { Set-Content (Join-Path $fixtures "dupes\$name") 'the same content' }
    Set-Content (Join-Path $fixtures 'dupes\other.txt') 'other content'
    New-Pdf (Join-Path $fixtures 'preview\sample.pdf')
    Set-Content (Join-Path $fixtures 'preview\sample.txt') 'A text file for quick look.'

    if (Get-Command git -ErrorAction SilentlyContinue) {
        $repo = Join-Path $fixtures 'git\repo'
        New-Item -ItemType Directory -Force $repo | Out-Null
        & git -C $repo init -q
        Set-Content (Join-Path $repo 'changed.txt') 'first'
        & git -C $repo add changed.txt
        & git -C $repo -c user.name=filemar -c user.email=check@filemar.invalid commit -q -m first
        Set-Content (Join-Path $repo 'changed.txt') 'second'
        New-Item -ItemType Directory -Force (Join-Path $repo 'new folder') | Out-Null
        Set-Content (Join-Path $repo 'new folder\inside.txt') 'untracked'
    } else {
        Write-Host '  (Git is not installed: no test repository)' -ForegroundColor Yellow
    }

    $disc = Join-Path $fixtures 'bluray'
    Set-Content (Join-Path $disc 'BDMV\index.bdmv') 'INDX0200'
    Set-Content (Join-Path $disc 'BDMV\MovieObject.bdmv') 'MOBJ0200'
    Set-Content (Join-Path $disc 'BDMV\STREAM\00000.m2ts') ''
    try { New-Iso $disc (Join-Path $fixtures 'bluray.iso') 'FILEMAR_BD' }
    catch { Write-Host "  (no disc image: $_)" -ForegroundColor Yellow }
    Set-Content $done (Get-Date -Format s)
}

# ---- Results file --------------------------------------------------------------------------------------------
$answered = @{}
if ($Resume) {
    $results = if ($Resume -eq 'last') {
        Get-ChildItem $out -Filter 'results-*.md' | Sort-Object Name | Select-Object -Last 1 -ExpandProperty FullName
    } else { (Resolve-Path $Resume).Path }
    if (-not $results) { throw "No results file to continue in $out." }
    foreach ($line in Get-Content $results) {
        if ($line -match '^\| (\S+) \| (\S+) \| (passed|FAILED|skipped) \|') { $answered["$($Matches[1])/$($Matches[2])"] = $true }
    }
    Write-Host "Continuing $results ($($answered.Count) answered)"
} else {
    $results = Join-Path $out ("results-{0}.md" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))
    $os = Get-CimInstance Win32_OperatingSystem
    $version = if ($Binary) { (Get-Item $Binary).VersionInfo.ProductVersion } else { '?' }
    $commit = if (Get-Command git -ErrorAction SilentlyContinue) { (& git -C $root log -1 --format='%h %s') } else { '' }
    @('# filemar manual checks', '', "- Date: $(Get-Date -Format 'yyyy-MM-dd HH:mm')", "- filemar: $version ($Binary)",
        "- Source: $commit", "- Windows: $($os.Caption) $($os.Version)", '',
        '| Topic | Check | Result | Note |', '|---|---|---|---|') | Set-Content $results -Encoding UTF8
}

New-Fixtures
if (-not $NoStart) {
    if ($Isolated) { $env:FILEMAR_CONFIG_DIR = Join-Path $out 'config' }
    Start-Process $Binary -ArgumentList "`"$fixtures`""
    if ($Isolated) { Remove-Item Env:FILEMAR_CONFIG_DIR }
}

# ---- Ask --------------------------------------------------------------------------------------------------------
$all = @(foreach ($t in $topics) { foreach ($c in $t.Checks) { [pscustomobject]@{ Topic = $t; Check = $c } } })
$todo = @($all | Where-Object { -not $answered["$($_.Topic.Id)/$($_.Check.Id)"] })
Write-Host "`n$($todo.Count) checks to do. Results: $results"
Write-Host 'Answer p (passed), f (failed), s (skipped) or q (stop; -Resume last continues).'
$n = 0
foreach ($item in $todo) {
    $n++
    $t = $item.Topic; $c = $item.Check
    $expand = { param($s) $s.Replace('{fixtures}', $fixtures).Replace('{filemar}', "$Binary") }
    Write-Host ''
    Write-Host ("[{0}/{1}] {2} - {3}" -f $n, $todo.Count, $t.Title, $c.Title) -ForegroundColor Cyan
    if ($c.Needs) { Write-Host "  Needs:  $($c.Needs)" -ForegroundColor Yellow }
    Write-Host "  Do:     $(& $expand $c.Steps)"
    Write-Host "  Expect: $(& $expand $c.Expect)"
    $result = $null; $note = ''
    while (-not $result) {
        switch ((Read-Host '  p / f / s / q').Trim().ToLowerInvariant()) {
            'p' { $result = 'passed' }
            'f' { $result = 'FAILED'; $note = Read-Host '  What happened' }
            's' { $result = 'skipped'; $note = Read-Host '  Why (Enter: no reason)' }
            'q' { $result = 'quit' }
        }
    }
    if ($result -eq 'quit') { break }
    $note = $note.Replace('|', '\|')
    Add-Content $results "| $($t.Id) | $($c.Id) | $result | $note |" -Encoding UTF8
}

# ---- Summary ------------------------------------------------------------------------------------------------------
$rows = @(Get-Content $results | Where-Object { $_ -match '^\| \S+ \| \S+ \| (passed|FAILED|skipped) \|' })
$failed = @($rows | Where-Object { $_ -match '\| FAILED \|' })
$done = @{}
foreach ($row in $rows) { if ($row -match '^\| (\S+) \| (\S+) \|') { $done["$($Matches[1])/$($Matches[2])"] = $true } }
$left = @($all | Where-Object { -not $done["$($_.Topic.Id)/$($_.Check.Id)"] }).Count
Write-Host ''
Write-Host ("{0} passed, {1} failed, {2} skipped, {3} still open - {4}" -f @($rows -match '\| passed \|').Count,
    $failed.Count, @($rows -match '\| skipped \|').Count, $left, $results) -ForegroundColor $(if ($failed.Count) { 'Red' } else { 'Green' })
foreach ($row in $failed) { Write-Host "  $row" -ForegroundColor Red }
if ($failed.Count) { exit 1 }
exit 0
