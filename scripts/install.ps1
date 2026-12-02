<#
.SYNOPSIS
    Installs filemar on Windows: the Windows counterpart of install.sh. filemar is a single program file; this copies
    it to a fixed place, puts it on the PATH and adds a Start menu entry and an entry under "Installed apps".
.DESCRIPTION
    .\install.ps1                  install for the current user (%LOCALAPPDATA%\Programs\filemar; updates itself)
    .\install.ps1 -System          install for all users (%ProgramFiles%\filemar, needs an administrator PowerShell;
                                   updated by running the install.ps1 of a newer release)
    .\install.ps1 -Uninstall       remove it again (add -System for a system install); settings stay
    When scripts are blocked: powershell -ExecutionPolicy Bypass -File .\install.ps1
.PARAMETER System
    Install for all users instead of the current user.
.PARAMETER Prefix
    Install into this folder instead (no PATH change, no "Installed apps" entry).
.PARAMETER Binary
    The filemar program to install (default: filemar.exe next to this script, else ..\publish\filemar.exe).
.PARAMETER Uninstall
    Remove filemar from the chosen place, and its autostart and "Open folders with filemar".
.PARAMETER NoPath
    Do not put the program folder on the PATH.
#>
param(
    [switch]$System,
    [string]$Prefix = '',
    [string]$Binary = '',
    [switch]$Uninstall,
    [switch]$NoPath
)
# This file stays ASCII: Windows PowerShell 5.1 reads a script without BOM in the ANSI code page.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
if ($env:OS -ne 'Windows_NT') { throw 'install.ps1 is for Windows (on Linux: install.sh).' }

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if ($System -and -not $isAdmin) { throw '-System needs an administrator PowerShell (or install without -System).' }

if ($Prefix) {
    $dir = [IO.Path]::GetFullPath($Prefix)
} elseif ($System) {
    $dir = Join-Path $env:ProgramFiles 'filemar'
} else {
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\filemar'
}
$exe = Join-Path $dir 'filemar.exe'
$startMenu = [Environment]::GetFolderPath($(if ($System) { 'CommonPrograms' } else { 'Programs' }))
$shortcut = Join-Path $startMenu 'filemar.lnk'
$hive = if ($System) { 'HKLM:' } else { 'HKCU:' }
$uninstallKey = "$hive\Software\Microsoft\Windows\CurrentVersion\Uninstall\filemar"
$envKey = if ($System) { 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment' } else { 'HKCU:\Environment' }
$managed = -not $Prefix

# ---- PATH (read and written raw, so entries like %USERPROFILE%\bin keep their variables) ---------------------
function Get-RawPath {
    $key = Get-Item $envKey
    $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
}

function Set-RawPath([string]$value) {
    Set-ItemProperty $envKey -Name 'Path' -Value $value -Type ExpandString
    # Tells running programs (Explorer, new terminals) that the environment changed: setting any variable through
    # .NET broadcasts WM_SETTINGCHANGE; removing a variable that does not exist changes nothing else.
    $target = if ($System) { 'Machine' } else { 'User' }
    [Environment]::SetEnvironmentVariable('FILEMAR_INSTALL_NOTIFY', $null, $target)
}

function Test-SameDir([string]$a, [string]$b) {
    [Environment]::ExpandEnvironmentVariables($a).TrimEnd('\') -ieq $b.TrimEnd('\')
}

function Add-ToPath {
    $parts = @((Get-RawPath) -split ';' | Where-Object { $_ })
    if ($parts | Where-Object { Test-SameDir $_ $dir }) { return }
    Set-RawPath (($parts + $dir) -join ';')
    Write-Host "PATH:        $dir added (new terminals see it)"
}

function Remove-FromPath {
    $parts = @((Get-RawPath) -split ';' | Where-Object { $_ })
    $kept = @($parts | Where-Object { -not (Test-SameDir $_ $dir) })
    if ($kept.Count -eq $parts.Count) { return }
    Set-RawPath ($kept -join ';')
    Write-Host "PATH:        $dir removed"
}

# ---- What filemar's settings set up for the user running this ------------------------------------------------
# "Start with Windows" (a value under Run) and "Open folders with filemar" (a verb below HKCU\Software\Classes whose
# previous default is kept in filemarPrevious), as crates/filemar-platform/src/windows/{autostart,default_fm}.rs
# write them.
function Remove-UserIntegration {
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    if ((Get-Item $run -ErrorAction SilentlyContinue) -and ($null -ne (Get-Item $run).GetValue('filemar'))) {
        Remove-ItemProperty $run -Name 'filemar'
        Write-Host 'removed:     start with Windows'
    }
    $classes = @('Directory', 'Drive', 'CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}')
    $changed = $false
    foreach ($class in $classes) {
        $key = "HKCU:\Software\Classes\$class\shell"
        $item = Get-Item -LiteralPath $key -ErrorAction SilentlyContinue
        if (-not $item) { continue }
        if ($item.GetValue('') -eq 'filemar') {
            $previous = $item.GetValue('filemarPrevious')
            if ($previous) {
                Set-ItemProperty -LiteralPath $key -Name '(default)' -Value $previous
            } else {
                Remove-ItemProperty -LiteralPath $key -Name '(default)' -ErrorAction SilentlyContinue
            }
            $changed = $true
        }
        Remove-ItemProperty -LiteralPath $key -Name 'filemarPrevious' -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath "$key\filemar") {
            Remove-Item -LiteralPath "$key\filemar" -Recurse -Force
            $changed = $true
        }
    }
    if ($changed) { Write-Host 'removed:     "Open folders with filemar" (folders open with Explorer again)' }
}

function Get-RunningFilemar {
    @(Get-Process -Name 'filemar' -ErrorAction SilentlyContinue | Where-Object {
        $_.Path -and (Test-SameDir (Split-Path $_.Path -Parent) $dir)
    })
}

if ($Uninstall) {
    if (Get-RunningFilemar) { throw "filemar is running from $dir - close it first (File > Exit, also in the tray)." }
    Remove-UserIntegration
    $found = $false
    foreach ($file in @($exe, "$exe.old", "$exe.new", "$exe.download", "$exe.started", $shortcut)) {
        if (Test-Path -LiteralPath $file) {
            Remove-Item -LiteralPath $file -Force
            Write-Host "removed:     $file"
            $found = $true
        }
    }
    if ($managed) {
        if (Test-Path $uninstallKey) { Remove-Item $uninstallKey -Recurse -Force; $found = $true }
        Remove-FromPath
    }
    $installer = Join-Path $dir 'install.ps1'
    if (Test-Path -LiteralPath $installer) { Remove-Item -LiteralPath $installer -Force }
    if ((Test-Path -LiteralPath $dir) -and -not (Get-ChildItem -LiteralPath $dir -Force)) {
        Remove-Item -LiteralPath $dir -Force
    }
    if (-not $found) {
        Write-Host "filemar is not installed in $dir (try with or without -System)."
        exit 0
    }
    Write-Host "filemar is uninstalled. Settings and session stay in $env:APPDATA\filemar."
    exit 0
}

# ---- The program -------------------------------------------------------------------------------------------------
if (-not $Binary) {
    $candidates = @(
        (Join-Path $here 'filemar.exe'),
        (Join-Path $here '..\publish\filemar.exe'),
        (Join-Path $here '..\target\release\filemar.exe')
    )
    $Binary = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (-not $Binary -or -not (Test-Path -LiteralPath $Binary)) {
    throw 'No filemar.exe found (put it next to install.ps1 or pass -Binary).'
}
$Binary = (Resolve-Path -LiteralPath $Binary).Path

# A Windows program for this CPU: the PE header names the machine.
$bytes = [IO.File]::ReadAllBytes($Binary)
if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { throw "$Binary is not a Windows program." }
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
$machine = [BitConverter]::ToUInt16($bytes, $pe + 4)
$binArch = switch ($machine) { 0x8664 { 'AMD64' } 0xAA64 { 'ARM64' } default { 'unknown' } }
$wantArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
if ($binArch -ne 'unknown' -and $binArch -ne $wantArch -and -not ($wantArch -eq 'ARM64' -and $binArch -eq 'AMD64')) {
    throw "$Binary is built for $binArch, this machine is $wantArch."
}
$bytes = $null

# A SHA256SUMS.txt next to the program (as in the release ZIPs) is checked when present.
$sums = Join-Path $here 'SHA256SUMS.txt'
if ((Test-Path -LiteralPath $sums) -and (Test-SameDir (Split-Path $Binary -Parent) $here)) {
    $line = Get-Content -LiteralPath $sums | Where-Object { $_ -match '^\s*([0-9a-fA-F]{64})\s+\*?filemar\.exe\s*$' } |
        Select-Object -First 1
    if ($line) {
        $expected = ([regex]::Match($line, '[0-9a-fA-F]{64}')).Value.ToLowerInvariant()
        $actual = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($expected -ne $actual) { throw 'The checksum of filemar.exe does not match SHA256SUMS.txt - damaged download?' }
    }
}

$version = (Get-Item -LiteralPath $Binary).VersionInfo.ProductVersion
New-Item -ItemType Directory -Force $dir | Out-Null
if (-not (Test-SameDir (Split-Path $Binary -Parent) $dir)) {
    # A running filemar.exe cannot be overwritten but can be renamed: it moves aside to filemar.exe.old (as an update
    # does, the next start removes it) and the new program takes its place.
    if (Test-Path -LiteralPath $exe) {
        if (Test-Path -LiteralPath "$exe.old") { Remove-Item -LiteralPath "$exe.old" -Force -ErrorAction SilentlyContinue }
        if (Get-RunningFilemar) {
            Move-Item -LiteralPath $exe "$exe.old" -Force
            Write-Host 'Note: filemar is running; the new version is used after it is restarted.'
        }
    }
    Copy-Item -LiteralPath $Binary "$exe.tmp" -Force
    Move-Item -LiteralPath "$exe.tmp" $exe -Force
}
Write-Host "program:     $exe"
# The uninstall command of "Installed apps" runs this script from the program folder.
if ($managed -and -not (Test-SameDir $here $dir)) {
    Copy-Item -LiteralPath $PSCommandPath (Join-Path $dir 'install.ps1') -Force
}

# ---- Start menu entry --------------------------------------------------------------------------------------------
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $exe
$link.WorkingDirectory = $dir
$link.IconLocation = "$exe,0"
$link.Description = 'Fast file manager'
$link.Save()
[void][Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
Write-Host "Start menu:  $shortcut"

# ---- "Installed apps" entry and PATH -----------------------------------------------------------------------------
if ($managed) {
    New-Item -Path $uninstallKey -Force | Out-Null
    $script = Join-Path $dir 'install.ps1'
    $scope = if ($System) { ' -System' } else { '' }
    $command = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$script`" -Uninstall$scope"
    $values = [ordered]@{
        DisplayName     = 'filemar'
        DisplayVersion  = "$version"
        Publisher       = 'filemar'
        DisplayIcon     = "$exe,0"
        InstallLocation = $dir
        UninstallString = $command
    }
    foreach ($name in $values.Keys) { Set-ItemProperty $uninstallKey -Name $name -Value $values[$name] }
    Set-ItemProperty $uninstallKey -Name 'NoModify' -Value 1 -Type DWord
    Set-ItemProperty $uninstallKey -Name 'NoRepair' -Value 1 -Type DWord
    $sizeKb = [int]((Get-Item -LiteralPath $exe).Length / 1KB)
    Set-ItemProperty $uninstallKey -Name 'EstimatedSize' -Value $sizeKb -Type DWord
    Write-Host 'Installed:   listed under Settings > Apps > Installed apps'
    if (-not $NoPath) { Add-ToPath }
}

Write-Host ''
if ($System) {
    Write-Host 'filemar is installed for all users. Updates: run the install.ps1 of a newer release.'
} elseif ($managed) {
    Write-Host "filemar $version is installed for $env:USERNAME and updates itself (Help > Check for updates)."
} else {
    Write-Host "filemar $version is installed in $dir."
}
Write-Host 'Start it from the Start menu or with: filemar'
Write-Host 'To make it the default file manager: Settings > General > "Open folders with filemar".'
