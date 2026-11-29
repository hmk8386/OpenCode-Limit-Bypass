param(
    [switch]$Setup
)

$ErrorActionPreference = "Stop"
cargo build --release
if ($Setup) {
    & ".\target\release\opc-bypass.exe" install
}
Write-Host "Build complete: .\target\release\opc-bypass.exe"
