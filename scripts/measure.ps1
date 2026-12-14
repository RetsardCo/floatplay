param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath,
    [switch]$M0,
    [int]$HiddenSeconds = 60,
    [int]$ActiveSeconds = 30
)

$ErrorActionPreference = 'Stop'
$ExeFull = (Resolve-Path $ExePath).Path
$TmpDir = Join-Path $env:TEMP "floatplay_measure"
New-Item -ItemType Directory -Force $TmpDir | Out-Null

Get-Process -Name "floatplay" -ErrorAction SilentlyContinue | Stop-Process -Force

Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class WinMeasure {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll")] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

    public static IntPtr FindByTitle(uint targetPid, string title) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid == targetPid) {
                var sb = new StringBuilder(64); GetWindowText(h, sb, 64);
                if (sb.ToString() == title) found = h;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindByClass(uint targetPid, string cls) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid == targetPid) {
                var sb = new StringBuilder(64); GetClassName(h, sb, 64);
                if (sb.ToString() == cls) found = h;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@

$StartupLog = Join-Path $TmpDir "startup_ms.txt"
$PerfLog = Join-Path $TmpDir "perf.txt"
Remove-Item $StartupLog, $PerfLog -ErrorAction SilentlyContinue

# Isolate save file from real %APPDATA% during automated benchmark
$OrigAppData = $env:APPDATA
$FakeAppData = Join-Path $TmpDir "appdata"
New-Item -ItemType Directory -Force $FakeAppData | Out-Null
$env:APPDATA = $FakeAppData
$env:FLOATPLAY_NO_AUTOSTART = "1"

# 1. Visible launch: startup time (C8), active Runner RAM (C2), CPU% (C4), frame time p50/p99 (C5)
$env:FLOATPLAY_STARTUP_LOG = $StartupLog
$env:FLOATPLAY_PERF_LOG = $PerfLog
$proc = Start-Process -FilePath $ExeFull -PassThru

$deadline = (Get-Date).AddSeconds(5)
while (-not (Test-Path $StartupLog) -and (Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 25
}
Start-Sleep -Milliseconds 350
$proc.Refresh()
$startupMs = if (Test-Path $StartupLog) { (Get-Content $StartupLog -Raw).Trim() } else { "n/a" }

$mainHwnd = [WinMeasure]::FindByTitle([uint32]$proc.Id, "FloatPlay")
$helperHwnd = [WinMeasure]::FindByClass([uint32]$proc.Id, "FloatPlayHelperWnd")

$activeCpuPct = $null
$visPrivMB = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
$visWsMB = [math]::Round($proc.WorkingSet64 / 1MB, 2)

if (-not $M0 -and $mainHwnd -ne [IntPtr]::Zero) {
    # Press Space to start Runner, then jump periodically so Runner keeps playing & animating
    [WinMeasure]::PostMessage($mainHwnd, 0x0100, [IntPtr]0x20, [IntPtr]0x00390001) | Out-Null
    Start-Sleep -Milliseconds 60
    [WinMeasure]::PostMessage($mainHwnd, 0x0101, [IntPtr]0x20, [IntPtr]0x00390001) | Out-Null

    $proc.Refresh()
    $t0 = Get-Date
    $cpu0 = $proc.TotalProcessorTime.TotalSeconds
    $end = $t0.AddSeconds($ActiveSeconds)
    while ((Get-Date) -lt $end) {
        Start-Sleep -Milliseconds 500
        # Space triggers jump if alive or retries if crashed so Runner keeps actively simulating
        [WinMeasure]::PostMessage($mainHwnd, 0x0100, [IntPtr]0x20, [IntPtr]0x00390001) | Out-Null
        Start-Sleep -Milliseconds 80
        [WinMeasure]::PostMessage($mainHwnd, 0x0101, [IntPtr]0x20, [IntPtr]0x00390001) | Out-Null
    }
    $proc.Refresh()
    $cpu1 = $proc.TotalProcessorTime.TotalSeconds
    $wall = ((Get-Date) - $t0).TotalSeconds
    $cores = [Environment]::ProcessorCount
    $activeCpuPct = [math]::Round((($cpu1 - $cpu0) / ($wall * $cores)) * 100.0, 3)
    $visPrivMB = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
    $visWsMB = [math]::Round($proc.WorkingSet64 / 1MB, 2)
}

if ($helperHwnd -ne [IntPtr]::Zero) {
    [WinMeasure]::PostMessage($helperHwnd, 0x0010, [IntPtr]0, [IntPtr]0) | Out-Null # WM_CLOSE -> graceful quit + perf log
    $proc.WaitForExit(3000) | Out-Null
}
if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 300

# 2. Hidden launch: measure hidden RAM (C1) & hidden CPU delta (C3)
Remove-Item Env:FLOATPLAY_STARTUP_LOG -ErrorAction SilentlyContinue
Remove-Item Env:FLOATPLAY_PERF_LOG -ErrorAction SilentlyContinue
$hProc = Start-Process -FilePath $ExeFull -ArgumentList "--hidden" -PassThru
Start-Sleep -Seconds 2
$hProc.Refresh()
$hCpuStart = $hProc.TotalProcessorTime.TotalSeconds
$hPrivMB = [math]::Round($hProc.PrivateMemorySize64 / 1MB, 2)
$hWsMB = [math]::Round($hProc.WorkingSet64 / 1MB, 2)

Start-Sleep -Seconds $HiddenSeconds
$hProc.Refresh()
$hCpuEnd = $hProc.TotalProcessorTime.TotalSeconds
$hCpuDelta = [math]::Round($hCpuEnd - $hCpuStart, 4)
$hPrivEndMB = [math]::Round($hProc.PrivateMemorySize64 / 1MB, 2)

$hHelper = [WinMeasure]::FindByClass([uint32]$hProc.Id, "FloatPlayHelperWnd")
if ($hHelper -ne [IntPtr]::Zero) {
    [WinMeasure]::PostMessage($hHelper, 0x0010, [IntPtr]0, [IntPtr]0) | Out-Null
    $hProc.WaitForExit(3000) | Out-Null
}
if (-not $hProc.HasExited) { Stop-Process -Id $hProc.Id -Force -ErrorAction SilentlyContinue }

$env:APPDATA = $OrigAppData
Remove-Item Env:FLOATPLAY_NO_AUTOSTART -ErrorAction SilentlyContinue
$exeMB = [math]::Round((Get-Item $ExeFull).Length / 1MB, 2)

Write-Host "=== FloatPlay Measurement ($(if ($M0) { 'M0 Shell' } else { 'Release' })) ==="
Write-Host "Exe size (C6):            $exeMB MB"
Write-Host "Startup visible (C8):     $startupMs ms"
Write-Host "Active Private RAM (C2):  $visPrivMB MB  (WorkingSet: $visWsMB MB)"
Write-Host "Hidden Private RAM (C1):  $hPrivEndMB MB  (initial: $hPrivMB MB, WorkingSet: $hWsMB MB)"
Write-Host "Hidden CPU delta (C3):    $hCpuDelta s over $HiddenSeconds s"
if ($null -ne $activeCpuPct) {
    Write-Host "Active CPU % (C4):        $activeCpuPct % over $ActiveSeconds s"
}
if (Test-Path $PerfLog) {
    Write-Host "Perf log (C5):            $(Get-Content $PerfLog -Raw)"
}
