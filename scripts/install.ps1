<#
.SYNOPSIS
    Installs filemar on Windows: filemar.exe and its plugin host (filemar-plugin-host.exe, next to it), filemar's own
    plugins (plugins\ next to it: they come with filemar and are off until turned on in Settings -> Plugins, or with
    -EnablePlugins), a Start menu entry, optionally a desktop shortcut, the folder on the PATH and an entry in
    "Installed apps". Linux: install.sh with the same options.
.DESCRIPTION
    .\install.ps1                  install for the current user (%LOCALAPPDATA%\Programs\filemar; updates itself)
    .\install.ps1 -System          install for all users (%ProgramFiles%\filemar; needs an administrator PowerShell)
    .\install.ps1 -Uninstall       remove it again (add -System for a system install); settings stay
    The program is taken from next to this script (release ZIP), else from ..\publish\ or ..\target\release\.
    A running filemar is replaced: it keeps running until it is restarted, the new version starts next time.
.PARAMETER System
    Install for all users instead of the current user.
.PARAMETER Prefix
    Install into this folder instead (no PATH, no uninstall entry unless -Register).
.PARAMETER Binary
    The filemar.exe to install; the plugin host and the plugins (plugins\) are taken from the same folder.
.PARAMETER EnablePlugins
    Turn the plugins that come with filemar on (for every user of this install; a user's own choice in Settings ->
    Plugins wins). Without it an earlier choice stays; a new install has them off.
.PARAMETER Desktop
    Also put a shortcut on the desktop.
.PARAMETER NoPath
    Do not add the install folder to the PATH.
.PARAMETER Register
    With -Prefix: add the "Installed apps" entry anyway.
.PARAMETER Uninstall
    Remove filemar from the chosen place.
.NOTES
    Blocked script? powershell -ExecutionPolicy Bypass -File .\install.ps1
#>
param(
    [switch]$System,
    [string]$Prefix = '',
    [string]$Binary = '',
    [switch]$Desktop,
    [switch]$NoPath,
    [switch]$Register,
    [switch]$EnablePlugins,
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if ($System -and -not $isAdmin) {
    # "Installed apps" runs the uninstall entry of a system install without elevation: ask for it, the way an
    # installer does. Paths are made absolute first, the elevated PowerShell starts in another folder.
    if ($Prefix) { $PSBoundParameters['Prefix'] = [IO.Path]::GetFullPath($Prefix) }
    if ($Binary) { $PSBoundParameters['Binary'] = [IO.Path]::GetFullPath($Binary) }
    $list = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    foreach ($p in $PSBoundParameters.GetEnumerator()) {
        if ($p.Value -is [switch]) { if ($p.Value) { $list += "-$($p.Key)" } }
        else { $list += "-$($p.Key)"; $list += "`"$($p.Value)`"" }
    }
    Write-Host 'A system install needs administrator rights - asking for them (a new window does the work).'
    try { $child = Start-Process powershell.exe -Verb RunAs -ArgumentList $list -Wait -PassThru }
    catch { throw '-System needs administrator rights, which were not given.' }
    if ($child.ExitCode -ne 0) { throw "The elevated install.ps1 failed ($($child.ExitCode)); run it from an administrator PowerShell to see why." }
    Write-Host 'Done (as administrator).'
    exit 0
}

if ($Prefix) {
    $dir = [IO.Path]::GetFullPath($Prefix)
} elseif ($System) {
    $dir = Join-Path $env:ProgramFiles 'filemar'
} else {
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\filemar'
}
if ($System) {
    $scope = 'Machine'
    $startMenu = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'
    $desktopDir = [Environment]::GetFolderPath('CommonDesktopDirectory')
    $uninstallKey = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\filemar'
} else {
    $scope = 'User'
    $startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $desktopDir = [Environment]::GetFolderPath('Desktop')
    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\filemar'
}
$exe = Join-Path $dir 'filemar.exe'
$hostExe = Join-Path $dir 'filemar-plugin-host.exe'
# filemar reads the plugins that come with it from plugins\ next to the program.
$pluginsDir = Join-Path $dir 'plugins'
$shortcuts = @((Join-Path $startMenu 'filemar.lnk'), (Join-Path $desktopDir 'filemar.lnk'))
$usePath = -not $NoPath -and -not $Prefix
$useRegistry = $Register -or -not $Prefix

# Tells running programs (Explorer) about a changed environment or file association.
Add-Type -Namespace Filemar -Name Native -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint msg, UIntPtr wParam, string lParam, uint flags,
    uint timeout, out UIntPtr result);
[DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, IntPtr item1, IntPtr item2);
public static void EnvironmentChanged() {
    UIntPtr result;
    SendMessageTimeout((IntPtr)0xffff, 0x1A, UIntPtr.Zero, "Environment", 2, 5000, out result);
}
public static void AssociationsChanged() { SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero); }
'@

# The PATH is read and written in the registry itself: the environment API would store %VAR% entries expanded.
function Open-EnvironmentKey {
    if ($System) {
        return [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment', $true)
    }
    return [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
}

function Get-PathEntries {
    $key = Open-EnvironmentKey
    try { $value = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $key.Dispose() }
    if (-not $value) { return @() }
    return @($value.Split(';') | Where-Object { $_ })
}

# True when the PATH value is missing or already a REG_EXPAND_SZ (a REG_SZ would not expand its %VAR% entries).
function Test-PathExpandable {
    $key = Open-EnvironmentKey
    try {
        if ($null -eq $key.GetValue('Path')) { return $true }
        return $key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::ExpandString
    } finally { $key.Dispose() }
}

function Set-PathEntries([string[]]$entries) {
    $key = Open-EnvironmentKey
    try { $key.SetValue('Path', ($entries -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString) }
    finally { $key.Dispose() }
    [Filemar.Native]::EnvironmentChanged()
}

function Test-SameDir([string]$a, [string]$b) {
    $a = [Environment]::ExpandEnvironmentVariables($a)
    return $a.TrimEnd('\').Equals($b.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)
}

# filemar's own per-user settings that name its program: "Open folders with filemar" (a verb below
# HKCU\Software\Classes with the previous default verb kept in "filemarPrevious") and "Start with Windows" (HKCU Run).
# Undone only where they lead to $exe; a system install can reach the current user's settings only.
function Remove-UserIntegration {
    $classes = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\Classes')
    $changed = $false
    try {
        foreach ($class in @('Directory', 'Drive', 'CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}')) {
            $shell = $classes.OpenSubKey("$class\shell", $true)
            if (-not $shell) { continue }
            try {
                $command = $shell.OpenSubKey('filemar\command')
                $line = if ($command) { "$($command.GetValue(''))"; $command.Dispose() } else { '' }
                if ($line.IndexOf($exe, [StringComparison]::OrdinalIgnoreCase) -lt 0) { continue }
                if ($shell.GetValue('') -eq 'filemar') {
                    $previous = $shell.GetValue('filemarPrevious')
                    if ($previous) { $shell.SetValue('', $previous) } else { $shell.DeleteValue('', $false) }
                }
                $shell.DeleteValue('filemarPrevious', $false)
                $shell.DeleteSubKeyTree('filemar', $false)
                $changed = $true
            } finally { $shell.Dispose() }
        }
    } finally { $classes.Dispose() }
    if ($changed) {
        [Filemar.Native]::AssociationsChanged()
        Write-Host 'removed "Open folders with filemar" (folders open in Explorer again)'
    }
    $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run', $true)
    if ($run) {
        try {
            if ("$($run.GetValue('filemar'))".IndexOf($exe, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $run.DeleteValue('filemar', $false)
                Write-Host 'removed "Start with Windows"'
            }
        } finally { $run.Dispose() }
    }
}

# ---- Uninstall --------------------------------------------------------------------------------------------------
if ($Uninstall) {
    $running = Get-Process filemar -ErrorAction SilentlyContinue | Where-Object { $_.Path -and (Test-SameDir (Split-Path $_.Path) $dir) }
    if ($running) { throw 'filemar is running from that folder - close it first (Tray icon -> Exit).' }
    $found = $false
    foreach ($f in @($shortcuts + $exe + $hostExe + (Get-ChildItem $dir -Filter '*.old' -ErrorAction SilentlyContinue |
            ForEach-Object FullName) + (Join-Path $dir 'install.ps1') + (Join-Path $dir 'README.md'))) {
        if ($f -and (Test-Path $f)) { Remove-Item $f -Force; Write-Host "removed $f"; $found = $true }
    }
    if (Test-Path $pluginsDir) { Remove-Item $pluginsDir -Recurse -Force; Write-Host "removed $pluginsDir"; $found = $true }
    if ((Test-Path $dir) -and -not (Get-ChildItem $dir -Force)) { Remove-Item $dir -Force }
    Remove-UserIntegration
    if ($usePath) {
        $entries = Get-PathEntries
        $kept = @($entries | Where-Object { -not (Test-SameDir $_ $dir) })
        if ($kept.Count -ne $entries.Count) { Set-PathEntries $kept; Write-Host "removed $dir from the $scope PATH" }
    }
    if ($useRegistry -and (Test-Path $uninstallKey)) { Remove-Item $uninstallKey -Force; $found = $true }
    if (-not $found) { Write-Host "filemar is not installed in $dir (try with or without -System)"; exit 0 }
    Write-Host "filemar is uninstalled. Settings and session stay in $env:APPDATA\filemar."
    exit 0
}

# ---- The program --------------------------------------------------------------------------------------------------
if (-not $Binary) {
    foreach ($candidate in @((Join-Path $here 'filemar.exe'), (Join-Path $here '..\publish\filemar.exe'),
            (Join-Path $here '..\target\release\filemar.exe'))) {
        if (Test-Path $candidate) { $Binary = $candidate; break }
    }
}
if (-not $Binary -or -not (Test-Path $Binary)) {
    throw 'No filemar.exe found (put it next to install.ps1, build it with scripts\build.ps1, or pass -Binary).'
}
$Binary = (Resolve-Path $Binary).Path
$srcDir = Split-Path $Binary
if (Test-SameDir $srcDir $dir) { throw "$Binary is already the installed program." }
$stream = [IO.File]::OpenRead($Binary)
try { $magic = $stream.ReadByte() * 256 + $stream.ReadByte() } finally { $stream.Dispose() }
if ($magic -ne 0x4D5A) { throw "$Binary is not a Windows program (no MZ header)." }
$hostSrc = Join-Path $srcDir 'filemar-plugin-host.exe'
if (-not (Test-Path $hostSrc)) { $hostSrc = $null }
$pluginsSrc = Join-Path $srcDir 'plugins'
# Every file of the plugins with its path below plugins\ ('/' between folders, as in SHA256SUMS.txt).
$pluginFiles = @()
if (Test-Path $pluginsSrc) {
    $base = (Get-Item $pluginsSrc).FullName.TrimEnd('\')
    $pluginFiles = @(Get-ChildItem $base -File -Recurse | Where-Object { $_.Name -ne 'setup.toml' } | ForEach-Object {
        [pscustomobject]@{ Name = $_.FullName.Substring($base.Length + 1).Replace('\', '/'); Path = $_.FullName }
    })
}

# A SHA256SUMS.txt next to the program (as in the release ZIP) is checked when present.
$sums = Join-Path $srcDir 'SHA256SUMS.txt'
if (Test-Path $sums) {
    $expected = @{}
    foreach ($line in Get-Content $sums) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') { $expected[$Matches[2].Trim()] = $Matches[1].ToLowerInvariant() }
    }
    $checked = @(@($Binary, $hostSrc) | Where-Object { $_ } | ForEach-Object {
        [pscustomobject]@{ Name = (Split-Path $_ -Leaf); Path = $_ }
    }) + @($pluginFiles | ForEach-Object { [pscustomobject]@{ Name = "plugins/$($_.Name)"; Path = $_.Path } })
    foreach ($file in $checked) {
        if ($expected.ContainsKey($file.Name) -and
            (Get-FileHash $file.Path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected[$file.Name]) {
            throw "The checksum of $($file.Name) does not match SHA256SUMS.txt - damaged download?"
        }
    }
}

# A running program file may be renamed but not overwritten: the old one becomes <name>.old (filemar removes it at
# its next start), the new one takes its place.
function Install-File([string]$src, [string]$target) {
    $old = "$target.old"
    if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
    if (Test-Path $target) {
        try { Remove-Item $target -Force } catch { Move-Item $target $old -Force }
    }
    Copy-Item $src "$target.new" -Force
    Move-Item "$target.new" $target -Force
}

New-Item -ItemType Directory -Force $dir | Out-Null
if (Get-Process filemar -ErrorAction SilentlyContinue) {
    Write-Host 'Note: filemar is running; the new version is used after it is restarted.'
}
Install-File $Binary $exe
Write-Host "program:    $exe"
if ($hostSrc) {
    Install-File $hostSrc $hostExe
    Write-Host "plugins:    $hostExe"
} else {
    Write-Host 'plugins:    (no filemar-plugin-host.exe next to the program - plugins will not run)'
}
# The plugins that come with filemar, file by file (a running plugin host keeps its libraries locked: they are
# renamed, not overwritten); plugins the new version does not bring are removed where they are not in use.
if ($pluginFiles.Count -gt 0) {
    foreach ($file in $pluginFiles) {
        $target = Join-Path $pluginsDir ($file.Name.Replace('/', '\'))
        New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
        Install-File $file.Path $target
    }
    $shipped = @($pluginFiles | ForEach-Object { $_.Name.Split('/')[0] } | Sort-Object -Unique)
    Get-ChildItem $pluginsDir -Directory | Where-Object { $shipped -notcontains $_.Name } |
        ForEach-Object { Remove-Item $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
}
# The setup's choice for the plugins that come with filemar; without -EnablePlugins an earlier choice stays.
$setup = Join-Path $pluginsDir 'setup.toml'
if ($EnablePlugins) {
    New-Item -ItemType Directory -Force $pluginsDir | Out-Null
    $text = "# Written by install.ps1 -EnablePlugins: the plugins that come with filemar are on.`nenabled = true`n"
    [IO.File]::WriteAllText($setup, $text, (New-Object Text.UTF8Encoding $false))
}
if (Test-Path $pluginsDir) {
    $count = @(Get-ChildItem $pluginsDir -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'plugin.toml') }).Count
    $on = (Test-Path $setup) -and (Select-String -Path $setup -Pattern '^enabled = true' -Quiet)
    Write-Host ("plugins:    $count in $pluginsDir " + $(if ($on) { '(on)' } else { '(off - turn them on in Settings -> Plugins)' }))
}
# The installer goes along, so the uninstall entry works without the release ZIP.
if ($PSCommandPath -and -not (Test-SameDir $here $dir)) { Copy-Item $PSCommandPath (Join-Path $dir 'install.ps1') -Force }
$readme = Join-Path $srcDir 'README.md'
if (Test-Path $readme) { Copy-Item $readme $dir -Force }

# ---- Shortcuts, PATH, "Installed apps" ----------------------------------------------------------------------------
$shell = New-Object -ComObject WScript.Shell
$links = @($shortcuts[0])
if ($Desktop) { $links += $shortcuts[1] }
foreach ($link in $links) {
    New-Item -ItemType Directory -Force (Split-Path $link) | Out-Null
    $s = $shell.CreateShortcut($link)
    $s.TargetPath = $exe
    $s.WorkingDirectory = $dir
    $s.IconLocation = "$exe,0"
    $s.Description = 'Fast file manager'
    $s.Save()
    Write-Host "shortcut:   $link"
}

if ($usePath) {
    $entries = Get-PathEntries
    if (-not ($entries | Where-Object { Test-SameDir $_ $dir })) {
        Set-PathEntries (@($entries) + $dir)
        Write-Host "PATH:       added $dir ($scope; new terminals see it)"
    } elseif (-not (Test-PathExpandable)) {
        Set-PathEntries $entries
        Write-Host "PATH:       $dir already there; the value made an expandable string again ($scope)"
    }
}

if ($useRegistry) {
    $version = (Get-Item $exe).VersionInfo.ProductVersion
    $command = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\install.ps1`" -Uninstall"
    if ($System) { $command += ' -System' }
    if ($Prefix) { $command += " -Prefix `"$dir`"" }
    New-Item -Path $uninstallKey -Force | Out-Null
    $values = [ordered]@{
        DisplayName     = 'filemar'
        DisplayVersion  = "$version"
        Publisher       = 'filemar'
        DisplayIcon     = "$exe,0"
        InstallLocation = $dir
        UninstallString = $command
    }
    foreach ($k in $values.Keys) { New-ItemProperty -Path $uninstallKey -Name $k -Value $values[$k] -Force | Out-Null }
    foreach ($k in @('NoModify', 'NoRepair')) {
        New-ItemProperty -Path $uninstallKey -Name $k -Value 1 -PropertyType DWord -Force | Out-Null
    }
    Write-Host 'apps:       entry in Settings -> Apps -> Installed apps'
}

Write-Host ''
if (-not $System -and -not $Prefix) {
    Write-Host "filemar is installed for $env:USERNAME and updates itself (Help -> Check for updates)."
} else {
    Write-Host 'filemar is installed. Updates: run the install.ps1 of a newer release.'
}
Write-Host 'Start it from the Start menu or with: filemar'
