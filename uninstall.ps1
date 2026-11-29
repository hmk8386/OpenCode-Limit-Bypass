$ErrorActionPreference = "Continue"

function Say([string]$Msg) { Write-Host "  $Msg" }
function Ok([string]$Msg) { Write-Host "  [OK] $Msg" -ForegroundColor Green }
function Warn([string]$Msg) { Write-Host "  [!]  $Msg" -ForegroundColor Yellow }

Write-Host ""
Write-Host "  ==================================================="
Write-Host "  Opencode Limit Bypass - Uninstall"
Write-Host "  ==================================================="
Write-Host ""

$InstallDir = Join-Path $env:LOCALAPPDATA "opencode-unlimited"
$BinDir = Join-Path $InstallDir "bin"

# Remove BinDir from user PATH
$regPath = "HKCU:\Environment"
$prop = Get-ItemProperty -Path $regPath -Name Path -ErrorAction SilentlyContinue
if ($prop -and $prop.Path) {
    $parts = $prop.Path -split ';' | Where-Object {
        $_.Trim() -ne '' -and ($_.TrimEnd('\').ToLower() -ne $BinDir.TrimEnd('\').ToLower())
    }
    $newPath = $parts -join ';'
    try {
        Set-ItemProperty -Path $regPath -Name Path -Value $newPath
        Ok "Removed $BinDir from user PATH."
    } catch {
        Warn "Could not update user PATH: $_"
    }
}

# Run built-in uninstall if binary exists
$Binary = Join-Path $BinDir "opc-bypass.exe"
if (Test-Path $Binary) {
    Say "Running built-in uninstall..."
    & $Binary uninstall
}

# Remove install directory with retries
for ($i = 0; $i -lt 6; $i++) {
    if (-not (Test-Path $InstallDir)) { break }
    Remove-Item -Recurse -Force $InstallDir -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
}

if (Test-Path $InstallDir) {
    Warn "Could not fully remove $InstallDir. Close any running opc-bypass and delete it manually."
} else {
    Ok "Uninstall complete."
}

Write-Host ""