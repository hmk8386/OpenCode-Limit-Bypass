param(
    [switch]$Setup
)

$ErrorActionPreference = "Stop"
cargo build --release
if ($Setup) {
    & ".\target\release\opencode-unlimited-hop.exe" setup
}
Write-Host "Build complete: .\target\release\opencode-unlimited-hop.exe"
