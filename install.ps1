$ErrorActionPreference = "Stop"

function Say([string]$Msg) { Write-Host "  $Msg" }
function Ok([string]$Msg) { Write-Host "  [OK] $Msg" -ForegroundColor Green }
function Warn([string]$Msg) { Write-Host "  [!]  $Msg" -ForegroundColor Yellow }
function Die([string]$Msg) { Write-Host "  [X]  $Msg" -ForegroundColor Red; exit 1 }

function Normalize-PathEntry([string]$Entry) {
    return $Entry.Trim().Trim('"').Replace('/', '\').TrimEnd('\').ToLower()
}

function Ensure-OpcBypassInPath {
    $BinDir = Join-Path $env:LOCALAPPDATA "opencode-unlimited\bin"
    $target = Normalize-PathEntry $BinDir
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if ($userPath) {
        $entries = @($userPath -split ';' | Where-Object { $_.Trim() -ne '' })
    }
    $found = $false
    foreach ($entry in $entries) {
        $expanded = [Environment]::ExpandEnvironmentVariables($entry)
        if ((Normalize-PathEntry $expanded) -eq $target) { $found = $true }
    }
    if ($found) {
        Ok "$BinDir already in user PATH."
    } else {
        $newPath = if ($userPath) { "$BinDir;$userPath" } else { $BinDir }
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Say "Added $BinDir to user PATH."
    }
    $sessionFound = $false
    foreach ($entry in ($env:PATH -split ';')) {
        if ($entry -and (Normalize-PathEntry ([Environment]::ExpandEnvironmentVariables($entry))) -eq $target) { $sessionFound = $true }
    }
    if (-not $sessionFound) { $env:PATH = "$BinDir;$env:PATH" }
    $checkPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $checkFound = $false
    foreach ($entry in ($checkPath -split ';')) {
        if ($entry -and (Normalize-PathEntry ([Environment]::ExpandEnvironmentVariables($entry))) -eq $target) { $checkFound = $true }
    }
    if (-not $checkFound) { Warn "$BinDir still not in user PATH." }
}

Write-Host ""
Write-Host "  ==================================================="
Write-Host "  Opencode Limit Bypass - Auto Install"
Write-Host "  ==================================================="
Write-Host ""

$CargoToml = Join-Path $PSScriptRoot "Cargo.toml"
$Binary = Join-Path $PSScriptRoot "target\release\opc-bypass.exe"
$ReleaseUrl = "https://github.com/hmk8386/OpenCode-Limit-Bypass/releases/latest/download/opc-bypass.exe"

if (Test-Path $CargoToml) {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        Say "Building Rust binary from source..."
        Push-Location $PSScriptRoot
        try {
            cargo build --release
            if ($LASTEXITCODE -ne 0) { Die "cargo build failed." }
        } finally {
            Pop-Location
        }
        Ok "build complete: $Binary"
    } else {
        Warn "cargo not found; trying to download a prebuilt binary from the release page."
    }
}

if (-not (Test-Path $Binary)) {
    $BinaryDir = Split-Path $Binary -Parent
    New-Item -ItemType Directory -Force -Path $BinaryDir | Out-Null
    Say "Downloading opc-bypass.exe from GitHub Releases..."
    try {
        Invoke-WebRequest -Uri $ReleaseUrl -OutFile $Binary -UseBasicParsing
        Ok "downloaded: $Binary"
    } catch {
        Die "Could not download the binary. Install Rust and build from source, or download it manually from the repository releases."
    }
}

if (-not (Test-Path $Binary)) {
    Die "Binary not found: $Binary"
}

$WarpCandidates = @(
    "C:\Program Files\Cloudflare\Cloudflare WARP\warp-cli.exe",
    "C:\Program Files (x86)\Cloudflare\Cloudflare WARP\warp-cli.exe"
)
$WarpBin = $WarpCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $WarpBin) {
    $cmd = Get-Command warp-cli.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { $WarpBin = $cmd.Source }
}
if (-not $WarpBin) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Say "Cloudflare WARP not found - installing via winget..."
        winget install --id Cloudflare.Warp -e --silent --accept-package-agreements --accept-source-agreements | Out-Null
        Start-Sleep -Seconds 3
        $WarpBin = $WarpCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    } else {
        Warn "winget not available. Install Cloudflare WARP manually from https://1.1.1.1/"
    }
}
if ($WarpBin) {
    Ok "warp-cli found: $WarpBin"
} else {
    Warn "warp-cli.exe not found. The hop tool will not work until Cloudflare WARP is installed."
}

if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) {
    Warn "curl.exe not found in PATH. Windows 10/11 normally ships curl.exe in System32."
}

Say "Installing opc-bypass..."
& $Binary install
if ($LASTEXITCODE -ne 0) {
    Die "built-in install failed."
}
Ensure-OpcBypassInPath

function Find-OpencodeCli {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\ai.opencode.desktop\resources\opencode-cli.exe"),
        (Join-Path $env:USERPROFILE ".opencode\bin\opencode.exe"),
        (Join-Path $env:LOCALAPPDATA "opencode\opencode.exe"),
        (Join-Path $env:USERPROFILE ".bun\bin\opencode.exe"),
        (Join-Path $env:APPDATA "npm\opencode.cmd")
    )
    $desktopCliRoot = Join-Path $env:APPDATA "ai.opencode.desktop\cli"
    if (Test-Path $desktopCliRoot) {
        $found = Get-ChildItem -Path $desktopCliRoot -Recurse -Filter "opencode-cli.exe" -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($found) { $candidates = @($found.FullName) + $candidates }
    }
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    $onPath = Get-Command opencode -All -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($onPath) { return $onPath.Source }
    return $null
}

function Find-OpencodeDesktop {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Programs\ai.opencode.desktop\opencode-desktop.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\OpenCode\opencode-desktop.exe"),
        (Join-Path $env:LOCALAPPDATA "OpenCode\opencode-desktop.exe"),
        "C:\Program Files\OpenCode\opencode-desktop.exe",
        "C:\Program Files\ai.opencode.desktop\opencode-desktop.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    return $null
}

Write-Host ""
$openChoice = Read-Host "Open opencode-cli or opencode desktop after install? (cli/desktop/skip)"
switch ($openChoice.Trim().ToLower()) {
    "cli" {
        $cli = Find-OpencodeCli
        if ($cli) {
            Say "Opening OpenCode CLI: $cli"
            Start-Process -FilePath $cli
        } else {
            Warn "OpenCode CLI not found."
        }
    }
    "desktop" {
        $desktop = Find-OpencodeDesktop
        if ($desktop) {
            Say "Opening OpenCode Desktop: $desktop"
            Start-Process -FilePath $desktop
        } else {
            Warn "OpenCode Desktop not found."
        }
    }
    default {
        Say "Skipping OpenCode launch."
    }
}

Write-Host ""
$closeChoice = Read-Host "Do you want to close this program now? (y/n)"
if ($closeChoice.Trim().ToLower() -in @("y", "yes")) {
    exit 0
}

Write-Host ""
Write-Host "  Auto install complete."
Write-Host "  Open a NEW terminal window and run:  opc-bypass"
Write-Host ""