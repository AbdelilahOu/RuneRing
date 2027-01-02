# Silently installs, verifies, smoke-tests, and uninstalls RuneRing-Setup-*.exe on a
# disposable Windows runner (modeled after anomalyco/hex's scripts/test-windows-installer.ps1).
#
# Usage:
#   scripts/test-windows-installer.ps1 -Installer dist\RuneRing-Setup-0.4.0-windows-x64.exe `
#     -Executable target\release\runering-app.exe -Version 0.4.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Installer,
    [Parameter(Mandatory)] [string]$Executable,
    [Parameter(Mandatory)] [string]$Version
)
$ErrorActionPreference = 'Stop'

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\RuneRing'
$installedExe = Join-Path $installDir 'runering-app.exe'
$startShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\RuneRing.lnk'
$sendToShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\SendTo\RuneRing.lnk'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{8D6B2A4E-4B9E-4F1D-9A7C-2E5A9B0F3C11}_is1'
$logs = Join-Path $env:TEMP 'runering-installer-logs'
New-Item -ItemType Directory -Force -Path $logs | Out-Null

function Check([bool]$condition, [string]$message) {
    if (-not $condition) { throw "FAIL: $message" }
    Write-Output "ok - $message"
}

$expectedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Executable).Hash

# 1. Silent install.
$proc = Start-Process -FilePath $Installer -Wait -PassThru -ArgumentList @(
    '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$logs\install.log"
)
Check ($proc.ExitCode -eq 0) "silent install exited 0 (got $($proc.ExitCode))"
Check (Test-Path -LiteralPath $installedExe) "installed binary exists at $installedExe"
Check ((Get-FileHash -Algorithm SHA256 -LiteralPath $installedExe).Hash -eq $expectedHash) 'installed runering-app.exe matches release SHA-256'

# 2. Verify Windows GUI subsystem (no black console window on double-click).
$dumpbin = Get-ChildItem "${env:ProgramFiles}\Microsoft Visual Studio" -Recurse -Filter dumpbin.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match 'Hostx64\\x64' } | Select-Object -First 1
if ($dumpbin) {
    $headers = & $dumpbin.FullName /headers $installedExe
    Check ($null -ne ($headers | Select-String -SimpleMatch 'subsystem (Windows GUI)')) 'installed runering-app.exe is a Windows GUI program (no console window)'
}

# 3. Verify Start Menu & SendTo shortcuts launch without requiring CLI arguments.
Check (Test-Path -LiteralPath $startShortcut) 'Start Menu shortcut exists'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($startShortcut)
Check ($link.TargetPath -eq $installedExe) 'Start Menu shortcut targets installed runering-app.exe'
Check ([string]::IsNullOrWhiteSpace($link.Arguments)) 'Start Menu shortcut requires zero CLI arguments'
Check (Test-Path -LiteralPath $sendToShortcut) 'Explorer SendTo shortcut exists'

# 4. Verify Apps & Features Uninstall registration.
Check (Test-Path -Path $uninstallKey) 'Apps & Features uninstall registry entry exists'
$entry = Get-ItemProperty -Path $uninstallKey
Check ($entry.DisplayName -eq 'RuneRing') 'Apps & Features lists RuneRing'
Check ($entry.DisplayVersion -eq $Version) "Apps & Features shows version $Version"
$uninstaller = ($entry.UninstallString -replace '"', '').Trim()
Check (Test-Path -LiteralPath $uninstaller) "uninstaller exists at $uninstaller"

# 5. Smoke-test the installed executable directly (headless ring snapshot).
$snapPath = Join-Path $logs 'installed-smoke-snap.png'
$smoke = Start-Process -FilePath $installedExe -Wait -PassThru -ArgumentList @(
    '--snap', $snapPath, '--scene', 'starter', '--settle', '--size', '360x360'
)
Check ($smoke.ExitCode -eq 0) 'installed runering-app.exe headless smoke snap exited 0'
Check ((Test-Path -LiteralPath $snapPath) -and ((Get-Item -LiteralPath $snapPath).Length -gt 0)) 'installed runering-app.exe rendered non-empty PNG'

# 6. Silent uninstall & verify clean removal.
$uninstProc = Start-Process -FilePath $uninstaller -Wait -PassThru -ArgumentList @(
    '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$logs\uninstall.log"
)
Check ($uninstProc.ExitCode -eq 0) "silent uninstall exited 0 (got $($uninstProc.ExitCode))"
Start-Sleep -Milliseconds 500
Check (-not (Test-Path -LiteralPath $installedExe)) 'installed runering-app.exe removed on uninstall'
Check (-not (Test-Path -LiteralPath $startShortcut)) 'Start Menu shortcut removed on uninstall'
Check (-not (Test-Path -LiteralPath $sendToShortcut)) 'Explorer SendTo shortcut removed on uninstall'
Check (-not (Test-Path -Path $uninstallKey)) 'Apps & Features uninstall entry removed on uninstall'
