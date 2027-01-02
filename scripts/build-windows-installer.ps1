# Builds RuneRing-Setup-<version>-windows-<arch>.exe using Inno Setup 6
# (modeled after anomalyco/hex's scripts/build-windows-installer.ps1).
#
# Usage:
#   scripts/build-windows-installer.ps1 -Executable target\release\runering-app.exe -Version 0.4.0 -Arch x64 -OutputDir dist
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Executable,
    [Parameter(Mandatory)] [string]$Version,
    [ValidateSet('x64', 'arm64')] [string]$Arch = 'x64',
    [string]$OutputDir = 'dist'
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$issFile = Join-Path $root 'packaging\windows\runering.iss'
$resolvedExe = (Resolve-Path -LiteralPath $Executable).Path
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$resolvedOut = (Resolve-Path -LiteralPath $OutputDir).Path

function Find-Iscc {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue | ForEach-Object Source)
    )
    $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}

$iscc = Find-Iscc
if (-not $iscc) {
    if (Get-Command choco.exe -ErrorAction SilentlyContinue) {
        Write-Host 'Installing Inno Setup 6 via Chocolatey...'
        choco install innosetup --yes --no-progress | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "choco install innosetup failed (exit $LASTEXITCODE)" }
    } else {
        throw 'Inno Setup 6 (ISCC.exe) not found and Chocolatey is unavailable.'
    }
    $iscc = Find-Iscc
    if (-not $iscc) { throw 'ISCC.exe still not found after installing Inno Setup 6.' }
}

$isccArgs = @(
    "/DAppVersion=$Version",
    "/DArch=$Arch",
    "/DExecutable=$resolvedExe",
    "/DOutputDir=$resolvedOut",
    $issFile
)

Write-Host "Compiling Windows installer with $iscc..."
& $iscc @isccArgs | Out-Host
if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }

$expected = Join-Path $resolvedOut "RuneRing-Setup-$Version-windows-$Arch.exe"
if (-not (Test-Path -LiteralPath $expected)) {
    throw "Expected installer not produced at $expected"
}
Write-Output $expected
