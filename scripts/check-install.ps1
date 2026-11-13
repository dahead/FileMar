<#
.SYNOPSIS
    Checks scripts\install.ps1 end to end on Windows: installs filemar, checks every part of the install, replaces
    a running filemar, uninstalls it through the "Installed apps" entry, checks that nothing is left (also "Open
    folders with filemar" and "Start with Windows") and installs it again.
.DESCRIPTION
    filemar stays installed at the end (with -Remove it does not). The program comes from publish\ (built by
    scripts\build.ps1), else from target\release\, unless -Binary names one. What the check changes on the way in the
    current user's settings - a test entry in the PATH, the folder association, the autostart entry - is put back as
    it was, also when a check fails. The summary lists every check; the exit code is 0 only when all passed. The log
    goes to target\checks\install-<date-time>.log.
.PARAMETER Binary
    The filemar.exe to install; filemar-plugin-host.exe is taken from the same folder.
.PARAMETER System
    Check the install for all users (run it from an administrator PowerShell).
.PARAMETER Remove
    Leave filemar uninstalled at the end.
.EXAMPLE
    .\scripts\build.ps1; .\scripts\check-install.ps1
.NOTES
    Close a filemar that runs from the install folder first (Tray icon -> Exit).
    Blocked script? powershell -ExecutionPolicy Bypass -File .\scripts\check-install.ps1
#>
param([string]$Binary = '', [switch]$System, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$installer = Join-Path $PSScriptRoot 'install.ps1'

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if ($System -and -not $isAdmin) { throw '-System: run this check from an administrator PowerShell.' }
if (-not $Binary) {
    foreach ($candidate in @((Join-Path $root 'publish\filemar.exe'), (Join-Path $root 'target\release\filemar.exe'))) {
        if (Test-Path $candidate) { $Binary = $candidate; break }
    }
}
if (-not $Binary -or -not (Test-Path $Binary)) { throw 'No filemar.exe found: run scripts\build.ps1 first or pass -Binary.' }
$Binary = (Resolve-Path $Binary).Path
$hostSrc = Join-Path (Split-Path $Binary) 'filemar-plugin-host.exe'

if ($System) {
    $dir = Join-Path $env:ProgramFiles 'filemar'
    $startMenu = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'
    $uninstallKey = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\filemar'
    $envHive = [Microsoft.Win32.Registry]::LocalMachine
    $envPath = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
    $probe = '%SystemRoot%\filemar-check-probe'
    $scopeArgs = @('-System')
} else {
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\filemar'
    $startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\filemar'
    $envHive = [Microsoft.Win32.Registry]::CurrentUser
    $envPath = 'Environment'
    $probe = '%USERPROFILE%\filemar-check-probe'
    $scopeArgs = @()
}
$exe = Join-Path $dir 'filemar.exe'
$shortcut = Join-Path $startMenu 'filemar.lnk'
$classes = @('Directory', 'Drive', 'CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}')
$runKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$running = Get-Process filemar -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like "$dir\*" }
if ($running) { throw "filemar runs from $dir - close it first (Tray icon -> Exit)." }

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$work = Join-Path $root "target\checks\install-$stamp"
New-Item -ItemType Directory -Force $work | Out-Null
Start-Transcript -Path "$work.log" | Out-Null
$results = New-Object System.Collections.ArrayList

function Check([string]$Name, [bool]$Ok, [string]$Detail = '') {
    $state = if ($Ok) { 'passed' } else { 'FAILED' }
    [void]$results.Add([pscustomobject]@{ Check = $Name; Result = $state; Detail = $Detail })
    $color = if ($Ok) { 'Green' } else { 'Red' }
    Write-Host ('  {0,-7} {1}  {2}' -f $state, $Name, $Detail) -ForegroundColor $color
}

function Invoke-Installer([string[]]$Arguments) {
    # A PowerShell of its own, as from the Start menu: the installer ends with exit.
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $installer @Arguments | Out-Host
    return $LASTEXITCODE
}

function Get-Hash([string]$Path) { (Get-FileHash $Path -Algorithm SHA256).Hash }

# The PATH as stored (%VAR% entries unexpanded) and its value kind.
function Get-RawPath {
    $key = $envHive.OpenSubKey($envPath)
    try {
        $value = "$($key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames))"
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        try { $kind = $key.GetValueKind('Path') } catch { Write-Verbose 'no PATH value yet' }
        return [pscustomobject]@{ Value = $value; Kind = $kind; Entries = @($value.Split(';') | Where-Object { $_ }) }
    } finally { $key.Dispose() }
}

function Set-RawPath([string[]]$Entries, $Kind) {
    $key = $envHive.OpenSubKey($envPath, $true)
    try { $key.SetValue('Path', ($Entries -join ';'), $Kind) } finally { $key.Dispose() }
}

function Test-HasDir([string[]]$Entries) {
    return [bool]($Entries | Where-Object { [Environment]::ExpandEnvironmentVariables($_).TrimEnd('\') -ieq $dir })
}

# A value of HKCU\Software\Classes\<sub>, $null when it or the key is missing.
function Get-ClassValue([string]$Sub, [string]$Name) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Software\Classes\$Sub")
    if (-not $key) { return $null }
    try { return $key.GetValue($Name) } finally { $key.Dispose() }
}

# "Open folders with filemar" as filemar turns it on (platform windows/default_fm.rs): a verb "filemar" per class,
# made the default, the previous default kept in "filemarPrevious".
function Enable-FolderAssociation {
    foreach ($class in $classes) {
        $shell = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Classes\$class\shell")
        try {
            $current = $shell.GetValue('')
            if ($current -ne 'filemar') { $shell.SetValue('filemarPrevious', "$current") }
            $shell.SetValue('', 'filemar')
            $verb = $shell.CreateSubKey('filemar')
            $verb.SetValue('', 'Open in filemar')
            $verb.SetValue('Icon', "`"$exe`",0")
            $command = $verb.CreateSubKey('command')
            $arg = if ($class -like 'CLSID*') { '"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"' } else { '"%1"' }
            $command.SetValue('', "`"$exe`" $arg")
            $command.Dispose(); $verb.Dispose()
        } finally { $shell.Dispose() }
    }
}

function Test-Installed([string]$When) {
    Write-Host "`n==> $When" -ForegroundColor Cyan
    Check 'program installed' ((Test-Path $exe) -and (Get-Hash $exe) -eq (Get-Hash $Binary)) $exe
    if (Test-Path $hostSrc) {
        $hostExe = Join-Path $dir 'filemar-plugin-host.exe'
        Check 'plugin host installed' ((Test-Path $hostExe) -and (Get-Hash $hostExe) -eq (Get-Hash $hostSrc))
    }
    $pluginsSrc = Join-Path (Split-Path $Binary) 'plugins'
    if (Test-Path $pluginsSrc) {
        $want = @(Get-ChildItem $pluginsSrc -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'plugin.toml') })
        $missing = @($want | Where-Object { -not (Test-Path (Join-Path $dir "plugins\$($_.Name)\plugin.toml")) })
        Check 'plugins that come with filemar installed' ($want.Count -gt 0 -and $missing.Count -eq 0) `
            "$($want.Count) plugins, missing: $(($missing | ForEach-Object Name) -join ', ')"
    }
    Check 'installer copied along' (Test-Path (Join-Path $dir 'install.ps1'))
    $target = if (Test-Path $shortcut) { (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath } else { '' }
    Check 'Start menu entry' ($target -ieq $exe) $target
    $path = Get-RawPath
    Check 'install folder on the PATH' (Test-HasDir $path.Entries)
    Check 'PATH keeps %VAR% entries unexpanded' ($path.Entries -contains $probe) $probe
    Check 'PATH stays an expandable string' ($path.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "$($path.Kind)"
    $entry = Get-ItemProperty $uninstallKey -ErrorAction SilentlyContinue
    $version = if (Test-Path $exe) { (Get-Item $exe).VersionInfo.ProductVersion } else { '' }
    Check '"Installed apps" entry' ($entry -and $entry.DisplayVersion -eq $version -and $entry.InstallLocation -ieq $dir -and
        $entry.UninstallString -like "*$dir\install.ps1*-Uninstall*") "version $version"
    $cargo = Join-Path $root 'Cargo.toml'
    if ((Test-Path $cargo) -and ((Get-Content $cargo -Raw) -match '(?ms)^\[workspace\.package\][ \t]*$(?:(?!^\[).)*?^version\s*=\s*"([^"]+)"')) {
        Check 'version matches Cargo.toml' ($version -like "$($Matches[1])*") "$version / $($Matches[1])"
    }
}

function Test-Removed {
    Write-Host "`n==> After the uninstall" -ForegroundColor Cyan
    Check 'install folder removed' (-not (Test-Path $dir)) $dir
    Check 'Start menu entry removed' (-not (Test-Path $shortcut))
    $path = Get-RawPath
    Check 'install folder off the PATH' (-not (Test-HasDir $path.Entries))
    Check 'PATH keeps %VAR% entries unexpanded' ($path.Entries -contains $probe) $probe
    Check '"Installed apps" entry removed' (-not (Test-Path $uninstallKey))
    if (-not $System) {
        foreach ($class in $classes) {
            $verbGone = $null -eq (Get-ClassValue "$class\shell\filemar\command" '')
            $default = Get-ClassValue "$class\shell" ''
            $expected = $defaults[$class]
            $kept = Get-ClassValue "$class\shell" 'filemarPrevious'
            Check "folder association undone ($class)" ($verbGone -and $default -eq $expected -and $null -eq $kept) `
                "default verb: '$default', expected '$expected'"
        }
        $run = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($runKey)
        $autostart = if ($run) { $run.GetValue('filemar'); $run.Dispose() } else { $null }
        Check '"Start with Windows" undone' ($null -eq $autostart)
    }
}

# ---- Saved state, put back in the end --------------------------------------------------------------------------
$saved = @{}
foreach ($class in $classes) {
    $file = Join-Path $work ("shell-" + ($class -replace '[\\{}]', '_') + '.reg')
    $exists = $null -ne [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Software\Classes\$class\shell")
    if ($exists) {
        & reg.exe export "HKCU\Software\Classes\$class\shell" $file /y | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Could not save HKCU\Software\Classes\$class\shell; nothing was changed." }
    }
    $saved[$class] = if ($exists) { $file } else { $null }
}
$runBefore = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($runKey)
$autostartBefore = if ($runBefore) { $runBefore.GetValue('filemar'); $runBefore.Dispose() } else { $null }
$pathBefore = Get-RawPath

try {
    Set-RawPath (@($pathBefore.Entries | Where-Object { $_ -ne $probe }) + $probe) $pathBefore.Kind
    Write-Host "Checking install.ps1 with $Binary ($(if ($System) { 'all users' } else { 'current user' }))"

    # ---- Install ----------------------------------------------------------------------------------------------
    $code = Invoke-Installer (@('-Binary', $Binary) + $scopeArgs)
    Check 'install.ps1 succeeds' ($code -eq 0) "exit code $code"
    Test-Installed 'After the install'

    # ---- A running filemar: the uninstall refuses, an install replaces it --------------------------------------
    if (-not $System -and (Test-Path $exe)) {
        Write-Host "`n==> With filemar running" -ForegroundColor Cyan
        $env:FILEMAR_CONFIG_DIR = Join-Path $work 'config'
        $process = Start-Process $exe -PassThru
        Remove-Item Env:FILEMAR_CONFIG_DIR
        Start-Sleep -Seconds 3
        Check 'installed filemar starts' (-not $process.HasExited)
        $code = Invoke-Installer (@('-Uninstall') + $scopeArgs)
        Check 'uninstall refuses while it runs' ($code -ne 0 -and (Test-Path $exe)) "exit code $code"
        $code = Invoke-Installer (@('-Binary', $Binary) + $scopeArgs)
        Check 'install replaces a running filemar' ($code -eq 0 -and (Test-Path "$exe.old") -and
            (Get-Hash $exe) -eq (Get-Hash $Binary)) 'the old program becomes filemar.exe.old'
        # filemar and a plugin host it may have started.
        Get-Process | Where-Object { $_.Path -and $_.Path -like "$dir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
        $process.WaitForExit(10000) | Out-Null
    }

    # ---- filemar's own settings that name the program ----------------------------------------------------------
    $defaults = @{}
    foreach ($class in $classes) {
        # With "Open folders with filemar" already on, the uninstall brings back the default filemar replaced.
        $default = Get-ClassValue "$class\shell" ''
        if ($default -eq 'filemar') { $default = Get-ClassValue "$class\shell" 'filemarPrevious' }
        $defaults[$class] = $default
    }
    if (-not $System) {
        # The Drive class gets a previous default verb, which the uninstall has to bring back.
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\Classes\Drive\shell')
        $key.SetValue('', 'filemar-check-previous'); $key.Dispose()
        $defaults['Drive'] = 'filemar-check-previous'
        Enable-FolderAssociation
        $run = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($runKey)
        $run.SetValue('filemar', "`"$exe`" --autostart"); $run.Dispose()
    }

    # ---- Uninstall the way "Installed apps" does it -------------------------------------------------------------
    $command = (Get-ItemProperty $uninstallKey -ErrorAction SilentlyContinue).UninstallString
    if ($command) {
        $process = Start-Process cmd.exe -ArgumentList "/d /c `"$command`"" -Wait -PassThru -NoNewWindow
        Check 'the "Installed apps" uninstall command succeeds' ($process.ExitCode -eq 0) $command
    } else {
        Check 'the "Installed apps" uninstall command succeeds' $false 'no uninstall entry'
    }
    Test-Removed

    # ---- Install again -------------------------------------------------------------------------------------------
    if (-not $Remove) {
        # The folder already on a PATH stored as REG_SZ (an older install did that): the install repairs the kind.
        $before = Get-RawPath
        Set-RawPath (@($before.Entries) + $dir) ([Microsoft.Win32.RegistryValueKind]::String)
        $code = Invoke-Installer (@('-Binary', $Binary) + $scopeArgs)
        Check 'install again' ($code -eq 0) "exit code $code"
        Test-Installed 'After the second install'
    }
} catch {
    Check 'check script ran through' $false "$_"
} finally {
    # ---- Put back what the check changed ------------------------------------------------------------------------
    # reg.exe's messages on stderr must not end the cleanup (Windows PowerShell turns them into errors).
    $ErrorActionPreference = 'Continue'
    $now = Get-RawPath
    Set-RawPath @($now.Entries | Where-Object { $_ -ne $probe }) $now.Kind
    foreach ($class in $classes) {
        & reg.exe delete "HKCU\Software\Classes\$class\shell" /f 2>$null | Out-Null
        if ($saved[$class]) { & reg.exe import $saved[$class] 2>$null | Out-Null }
    }
    $run = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($runKey)
    if ($null -ne $autostartBefore) { $run.SetValue('filemar', $autostartBefore) } else { $run.DeleteValue('filemar', $false) }
    $run.Dispose()
}

$failed = @($results | Where-Object { $_.Result -ne 'passed' })
Write-Host ''
$results | Format-Table -AutoSize Check, Result, Detail | Out-Host
$color = if ($failed.Count) { 'Red' } else { 'Green' }
Write-Host ("{0} of {1} checks passed; log: {2}.log" -f ($results.Count - $failed.Count), $results.Count, $work) -ForegroundColor $color
Stop-Transcript | Out-Null
if ($failed.Count) { exit 1 }
exit 0
