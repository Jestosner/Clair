<#
.SYNOPSIS
    Builds (if needed) and starts Clair as a detached Windows background tray service.

.DESCRIPTION
    Because Windows Session-0 SCM services cannot capture global hotkeys, clipboard, or
    render desktop popups, Clair runs as an interactive Session-1 background tray daemon
    (single-instance, no console window, survives closing PowerShell, optional auto-start
    at Windows sign-in).

.EXAMPLE
    .\scripts\start-service.ps1              # Launch silently in the system tray
    .\scripts\start-service.ps1 -ShowWindow  # Launch and open the Companion window
    .\scripts\start-service.ps1 -Release     # Build & launch optimized release binary
#>
param(
    [switch]$Release,
    [switch]$ShowWindow,
    [switch]$Rebuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    if ($Release) {
        $exePath = Join-Path $RepoRoot "target\release\clair.exe"
        if ($Rebuild -or -not (Test-Path $exePath)) {
            Write-Host "Building optimized release binary..." -ForegroundColor Cyan
            npx --prefix ui tauri build --no-bundle
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        }
    } else {
        $exePath = Join-Path $RepoRoot "target\debug\clair.exe"
        if ($Rebuild -or -not (Test-Path $exePath)) {
            Write-Host "Building Clair desktop binary..." -ForegroundColor Cyan
            npx --prefix ui tauri build --debug --no-bundle
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        }
    }

    $argsList = if ($ShowWindow) { @() } else { @("--minimized") }
    if ($argsList.Count -gt 0) {
        Start-Process -FilePath $exePath -ArgumentList $argsList -WorkingDirectory $RepoRoot
    } else {
        Start-Process -FilePath $exePath -WorkingDirectory $RepoRoot
    }

    Write-Host "Clair background service started ($exePath)." -ForegroundColor Green
    Write-Host "Look for the Clair icon in your Windows system tray and press Ctrl+Alt+T anywhere!" -ForegroundColor DarkGray
} finally {
    Pop-Location
}
