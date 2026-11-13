<#
.SYNOPSIS
    Drives the Windows desktop for UI checks of filemar: screenshots, mouse clicks and drags, keys through SendInput
    (the Windows key included) and the position of filemar's windows.
.DESCRIPTION
    Coordinates are physical screen pixels (the script is DPI aware), as in the screenshots. Screenshots go to
    target\ui\<name>.png. The desktop must be visible: a minimized RDP window renders nothing, and the UAC prompt on
    the secure desktop cannot be reached.
.EXAMPLE
    .\scripts\ui.ps1 window                       # filemar's windows: handle, x, y, width, height, title
.EXAMPLE
    .\scripts\ui.ps1 shot before                  # whole screen -> target\ui\before.png
.EXAMPLE
    .\scripts\ui.ps1 shot max -Window             # only filemar's (first) window
.EXAMPLE
    .\scripts\ui.ps1 click 1200,15; .\scripts\ui.ps1 dblclick 600,15; .\scripts\ui.ps1 rclick 300,300
.EXAMPLE
    .\scripts\ui.ps1 drag 600,15 5,400            # press at a, move in steps, release at b
.EXAMPLE
    .\scripts\ui.ps1 keys win+up                  # several: "ctrl+shift+t", "alt+f4", "win+left"
.EXAMPLE
    .\scripts\ui.ps1 type 'C:\Windows'            # text as Unicode key events
.EXAMPLE
    .\scripts\ui.ps1 focus -Id 1234               # bring that filemar process' window to the front
#>
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidateSet('shot', 'click', 'dblclick', 'rclick', 'move', 'drag', 'keys', 'type', 'window', 'focus')]
    [string]$Command,
    [Parameter(Position = 1)] [string]$A,
    [Parameter(Position = 2)] [string]$B,
    # shot: only the filemar window (with -Process another program's).
    [switch]$Window,
    [string]$Process = 'filemar',
    # Only the windows of this process id (e.g. a test instance next to the user's own filemar).
    [int]$Id = 0,
    # Pause after the action, so the app can draw before the next screenshot.
    [int]$WaitMs = 300
)
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

if (-not ('FilemarUi.Native' -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
namespace FilemarUi {
public static class Native {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }
    delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);

    [DllImport("user32.dll")] static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint cmd);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out RECT r, int size);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();

    // The process of the foreground window (0 when there is none).
    public static int ForegroundPid() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return (int)pid; }

    const uint INPUT_MOUSE = 0, INPUT_KEYBOARD = 1;
    const uint KEYUP = 2, UNICODE = 4, EXTENDED = 1;

    static void Send(List<INPUT> list) {
        INPUT[] a = list.ToArray();
        if (SendInput((uint)a.Length, a, Marshal.SizeOf(typeof(INPUT))) != a.Length)
            throw new InvalidOperationException("SendInput was blocked (another desktop, e.g. UAC, or a higher integrity window)");
    }
    static INPUT Mouse(uint flags) { INPUT i = new INPUT(); i.type = INPUT_MOUSE; i.u.mi.flags = flags; return i; }
    static INPUT Key(ushort vk, ushort scan, uint flags) {
        INPUT i = new INPUT(); i.type = INPUT_KEYBOARD; i.u.ki.vk = vk; i.u.ki.scan = scan; i.u.ki.flags = flags; return i;
    }
    static bool IsExtended(ushort vk) {
        return (vk >= 0x21 && vk <= 0x2E) || vk == 0x5B || vk == 0x5C || vk == 0x5D || vk == 0x6F || vk == 0x90;
    }

    // button: 0 left, 1 right; clicks: 1 or 2.
    public static void Click(int x, int y, int button, int clicks) {
        SetCursorPos(x, y);
        uint down = button == 1 ? 0x0008u : 0x0002u, up = button == 1 ? 0x0010u : 0x0004u;
        var list = new List<INPUT>();
        for (int c = 0; c < clicks; c++) { list.Add(Mouse(down)); list.Add(Mouse(up)); }
        Send(list);
    }
    public static void Move(int x, int y) { SetCursorPos(x, y); Send(new List<INPUT> { Mouse(0x0001) }); }
    public static void Press(bool down) { Send(new List<INPUT> { Mouse(down ? 0x0002u : 0x0004u) }); }

    // Modifiers are pressed in order and released in reverse order around the last key.
    public static void Chord(ushort[] vks) {
        var list = new List<INPUT>();
        foreach (ushort vk in vks) list.Add(Key(vk, 0, IsExtended(vk) ? EXTENDED : 0));
        for (int k = vks.Length - 1; k >= 0; k--) list.Add(Key(vks[k], 0, KEYUP | (IsExtended(vks[k]) ? EXTENDED : 0)));
        Send(list);
    }
    public static void Text(string text) {
        var list = new List<INPUT>();
        foreach (char c in text) { list.Add(Key(0, c, UNICODE)); list.Add(Key(0, c, UNICODE | KEYUP)); }
        Send(list);
    }

    // Visible top-level windows of a process: "handle|left|top|right|bottom|zoomed|iconic|title". The rectangle is
    // the visible frame (DWM's extended frame bounds), without the invisible resize border.
    public static string[] Windows(int[] pids) {
        var found = new List<string>();
        EnumWindows(delegate (IntPtr h, IntPtr l) {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (!IsWindowVisible(h) || Array.IndexOf(pids, (int)pid) < 0 || GetWindow(h, 4) != IntPtr.Zero) return true;
            RECT r;
            if (DwmGetWindowAttribute(h, 9, out r, Marshal.SizeOf(typeof(RECT))) != 0) GetWindowRect(h, out r);
            var t = new StringBuilder(512); GetWindowText(h, t, 512);
            found.Add(string.Join("|", new string[] { h.ToInt64().ToString(), r.Left.ToString(), r.Top.ToString(),
                r.Right.ToString(), r.Bottom.ToString(), IsZoomed(h).ToString(), IsIconic(h).ToString(), t.ToString() }));
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }

    // Foreground rules: a process may only take the foreground after input of its own. An F24 tap counts and,
    // unlike Alt, does nothing in the app (Alt alone toggles filemar's menu bar).
    public static void Focus(IntPtr h) {
        if (IsIconic(h)) ShowWindow(h, 9);
        Send(new List<INPUT> { Key(0x87, 0, 0), Key(0x87, 0, KEYUP) });
        SetForegroundWindow(h);
    }
}
}
'@
}
[void][FilemarUi.Native]::SetProcessDPIAware()

function Get-Point([string]$Text) {
    if ($Text -notmatch '^\s*(-?\d+)\s*,\s*(-?\d+)\s*$') { throw "A point is x,y (got '$Text')." }
    return @([int]$Matches[1], [int]$Matches[2])
}

function Get-AppWindows {
    $ids = @(Get-Process $Process -ErrorAction SilentlyContinue | ForEach-Object { $_.Id } | Where-Object { -not $Id -or $_ -eq $Id })
    if (-not $ids.Count) { return }
    $list = @([FilemarUi.Native]::Windows([int[]]$ids) | ForEach-Object {
            $f = $_.Split('|', 8)
            [pscustomobject]@{ Handle = [long]$f[0]; X = [int]$f[1]; Y = [int]$f[2]; Width = [int]$f[3] - [int]$f[1]
                Height = [int]$f[4] - [int]$f[2]; Maximized = $f[5] -eq 'True'; Minimized = $f[6] -eq 'True'; Title = $f[7] }
        })
    return $list
}

# Key names as GPUI writes shortcuts ("ctrl-shift-t") or with "+".
$keyCodes = @{
    ctrl = 0x11; control = 0x11; shift = 0x10; alt = 0x12; win = 0x5B; super = 0x5B; cmd = 0x5B
    enter = 0x0D; return = 0x0D; escape = 0x1B; esc = 0x1B; tab = 0x09; space = 0x20; backspace = 0x08
    delete = 0x2E; del = 0x2E; insert = 0x2D; home = 0x24; end = 0x23; pageup = 0x21; pagedown = 0x22
    left = 0x25; up = 0x26; right = 0x27; down = 0x28; menu = 0x5D; apps = 0x5D
    '`' = 0xC0; '-' = 0xBD; '=' = 0xBB; ',' = 0xBC; '.' = 0xBE; '/' = 0xBF; ';' = 0xBA; '[' = 0xDB; ']' = 0xDD
}

function Get-KeyCode([string]$Name) {
    $n = $Name.ToLowerInvariant()
    if ($keyCodes.ContainsKey($n)) { return [uint16]$keyCodes[$n] }
    if ($n -match '^f([1-9]|1[0-9]|2[0-4])$') { return [uint16](0x6F + [int]$Matches[1]) }
    if ($n -match '^[a-z0-9]$') { return [uint16][char]$n.ToUpperInvariant() }
    throw "Unknown key '$Name'."
}

function Save-Shot([string]$Name) {
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    if ($Window) {
        # The largest visible window: a menu or tooltip of the process is a window of its own.
        $w = @(Get-AppWindows) | Where-Object { -not $_.Minimized } | Sort-Object { $_.Width * $_.Height } -Descending | Select-Object -First 1
        if (-not $w) { throw "No visible $Process window." }
        $area = New-Object System.Drawing.Rectangle $w.X, $w.Y, $w.Width, $w.Height
    } else {
        $area = [System.Windows.Forms.SystemInformation]::VirtualScreen
    }
    $bitmap = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    try { $g.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size) } finally { $g.Dispose() }
    $dir = Join-Path $root 'target\ui'
    New-Item -ItemType Directory -Force $dir | Out-Null
    if (-not $Name) { $Name = Get-Date -Format 'yyyyMMdd-HHmmss' }
    $file = Join-Path $dir "$Name.png"
    try { $bitmap.Save($file, [System.Drawing.Imaging.ImageFormat]::Png) } finally { $bitmap.Dispose() }
    Write-Output ("{0} ({1}x{2} at {3},{4})" -f $file, $area.Width, $area.Height, $area.X, $area.Y)
}

# With -Id, input goes out only while that process has the foreground: never into another app the user works in.
if ($Id -and $Command -in @('click', 'dblclick', 'rclick', 'drag', 'keys', 'type')) {
    $fg = [FilemarUi.Native]::ForegroundPid()
    if ($fg -ne $Id) { throw "The foreground window belongs to process $fg, not ${Id}: no input sent." }
}

switch ($Command) {
    'shot' { Save-Shot $A; return }
    'window' { Get-AppWindows | Format-Table -AutoSize | Out-String -Width 200; return }
    'focus' {
        $w = @(Get-AppWindows) | Select-Object -First 1
        if (-not $w) { throw "No $Process window." }
        [FilemarUi.Native]::Focus([IntPtr]$w.Handle)
    }
    'click' { $p = Get-Point $A; [FilemarUi.Native]::Click($p[0], $p[1], 0, 1) }
    'dblclick' { $p = Get-Point $A; [FilemarUi.Native]::Click($p[0], $p[1], 0, 2) }
    'rclick' { $p = Get-Point $A; [FilemarUi.Native]::Click($p[0], $p[1], 1, 1) }
    'move' { $p = Get-Point $A; [FilemarUi.Native]::Move($p[0], $p[1]) }
    'drag' {
        $from = Get-Point $A; $to = Get-Point $B
        [FilemarUi.Native]::Move($from[0], $from[1]); Start-Sleep -Milliseconds 100
        [FilemarUi.Native]::Press($true)
        for ($i = 1; $i -le 20; $i++) {
            Start-Sleep -Milliseconds 25
            [FilemarUi.Native]::Move([int]($from[0] + ($to[0] - $from[0]) * $i / 20), [int]($from[1] + ($to[1] - $from[1]) * $i / 20))
        }
        Start-Sleep -Milliseconds 300
        [FilemarUi.Native]::Press($false)
    }
    'keys' {
        foreach ($chord in @($A, $B) | Where-Object { $_ }) {
            $codes = [uint16[]]@($chord.Split('+-'.ToCharArray(), [StringSplitOptions]::RemoveEmptyEntries) | ForEach-Object { Get-KeyCode $_ })
            [FilemarUi.Native]::Chord($codes)
            Start-Sleep -Milliseconds 150
        }
    }
    'type' { [FilemarUi.Native]::Text($A) }
}
if ($WaitMs -gt 0) { Start-Sleep -Milliseconds $WaitMs }
