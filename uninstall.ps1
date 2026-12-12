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

function Normalize-PathEntry([string]$Entry) {
    return $Entry.Trim().Trim('"').Replace('/', '\').TrimEnd('\').ToLower()
}

function Remove-OpcBypassFromPath {
    $target = Normalize-PathEntry $BinDir
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($userPath) {
        $entries = @($userPath -split ';' | Where-Object { $_.Trim() -ne '' })
        $kept = @()
        $found = $false
        foreach ($entry in $entries) {
            $expanded = [Environment]::ExpandEnvironmentVariables($entry)
            if ((Normalize-PathEntry $expanded) -eq $target) {
                $found = $true
            } else {
                $kept += $entry
            }
        }
        if ($found) {
            [Environment]::SetEnvironmentVariable("Path", ($kept -join ';'), "User")
            Ok "Removed $BinDir from user PATH."
            $checkPath = [Environment]::GetEnvironmentVariable("Path", "User")
            $stillFound = $false
            foreach ($entry in ($checkPath -split ';')) {
                if ($entry -and (Normalize-PathEntry ([Environment]::ExpandEnvironmentVariables($entry))) -eq $target) { $stillFound = $true }
            }
            if ($stillFound) { Warn "$BinDir still in user PATH." }
        } else {
            Say "$BinDir not in user PATH; nothing to remove."
        }
    }
    $sessionKept = @()
    foreach ($entry in ($env:PATH -split ';')) {
        if ($entry.Trim() -ne '' -and (Normalize-PathEntry ([Environment]::ExpandEnvironmentVariables($entry))) -ne $target) {
            $sessionKept += $entry
        }
    }
    $env:PATH = $sessionKept -join ';'
}

Remove-OpcBypassFromPath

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