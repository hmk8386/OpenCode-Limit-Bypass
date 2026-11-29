# OpenCode Limit Bypass

Original project: https://github.com/ShadowySphinX/Opencode-Unlimited-Limit-Bypass-

Manual Cloudflare WARP `/64` identity rotation for OpenCode.

This is a Rust port of the `opc-bypass` tool from the Python project.
It rotates the active WARP IPv6 `/64` block, pauses the keeper while rotating,
and clears OpenCode client-side rate-limit lockouts.

## Build

```powershell
cargo build --release
```

The binary is created at:

```text
target/release/opc-bypass.exe
```

## Auto setup

Run the auto setup script (builds, installs Cloudflare WARP if needed, installs the hop tool):

```powershell
.\setup.ps1
```

Or:

```bat
setup.bat
```

The script also runs the built-in setup:

```powershell
.\target\release\opc-bypass.exe setup
```

This will:

- Create `%LOCALAPPDATA%\opencode-unlimited\...`
- Copy the binary to `%LOCALAPPDATA%\opencode-unlimited\bin\opc-bypass.exe`
- Add that directory to the user `PATH`

Open a new terminal after setup.

## Usage

Rotate now:

```powershell
opc-bypass
```

Show help:

```powershell
opc-bypass --help
```

## Requirements

- Windows
- Cloudflare WARP installed (`warp-cli.exe`)
- `curl.exe` available in `PATH`
- Optional: OpenCode Desktop/CLI for automatic lockout cleanup

## License

MIT License. See [LICENSE](LICENSE).
