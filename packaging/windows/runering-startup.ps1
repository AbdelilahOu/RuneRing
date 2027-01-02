<#
.SYNOPSIS
    Registers or unregisters RuneRing (runering-app.exe) for Windows user startup
    and creates/removes its Start Menu shortcut.

.EXAMPLE
    .\runering-startup.ps1 -Action Install -ExePath "$env:LOCALAPPDATA\Programs\RuneRing\runering-app.exe"

.EXAMPLE
    .\runering-startup.ps1 -Action Uninstall
#>
[CmdletBinding()]
param(
    [ValidateSet('Install', 'Uninstall')]
    [string]$Action = 'Install',

    [string]$ExePath = (Join-Path $PSScriptRoot '..\..\target\release\runering-app.exe')
)

$ErrorActionPreference = 'Stop'

$RunKeyPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$RunValueName = 'RuneRing'
$StartMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$ShortcutPath = Join-Path $StartMenuDir 'RuneRing.lnk'

if ($Action -eq 'Install') {
    $ResolvedExe = (Resolve-Path -Path $ExePath -ErrorAction Stop).Path
    if (-not (Test-Path -Path $ResolvedExe -PathType Leaf)) {
        throw "RuneRing executable not found: $ResolvedExe"
    }

    if (-not (Test-Path -Path $RunKeyPath)) {
        New-Item -Path $RunKeyPath -Force | Out-Null
    }
    Set-ItemProperty -Path $RunKeyPath -Name $RunValueName -Value "`"$ResolvedExe`" --daemon"
    Write-Host "Registered HKCU Run entry '$RunValueName' -> $ResolvedExe --daemon"

    if (-not (Test-Path -Path $StartMenuDir)) {
        New-Item -Path $StartMenuDir -ItemType Directory -Force | Out-Null
    }
    $Shell = New-Object -ComObject WScript.Shell
    $Shortcut = $Shell.CreateShortcut($ShortcutPath)
    $Shortcut.TargetPath = $ResolvedExe
    $Shortcut.WorkingDirectory = Split-Path -Path $ResolvedExe -Parent
    $Shortcut.Description = 'RuneRing radial action wheel'
    $Shortcut.Save()
    Write-Host "Created Start Menu shortcut: $ShortcutPath"
}
else {
    if (Test-Path -Path $RunKeyPath) {
        $existing = Get-ItemProperty -Path $RunKeyPath -Name $RunValueName -ErrorAction SilentlyContinue
        if ($null -ne $existing) {
            Remove-ItemProperty -Path $RunKeyPath -Name $RunValueName
            Write-Host "Removed HKCU Run entry '$RunValueName'"
        }
        else {
            Write-Host "HKCU Run entry '$RunValueName' was not present"
        }
    }

    if (Test-Path -Path $ShortcutPath) {
        Remove-Item -Path $ShortcutPath -Force
        Write-Host "Removed Start Menu shortcut: $ShortcutPath"
    }
    else {
        Write-Host "Start Menu shortcut was not present"
    }
}
