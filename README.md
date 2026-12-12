# OpenCode Limit Bypass

Original project: https://github.com/ShadowySphinX/Opencode-Unlimited-Limit-Bypass-

Manual Cloudflare WARP `/64` identity rotation for OpenCode.

This is a Rust port of the `opencode-unlimited-hop` tool from the Python project.
It rotates the active WARP IPv6 `/64` block and clears OpenCode client-side rate-limit lockouts.

## Build

```powershell
cargo build --release
```

The binary is created at:

```text
target/release/opc-bypass.exe
```

## Auto install

Run the auto install script (builds, installs Cloudflare WARP if needed, installs the hop tool):

```powershell
.\install.ps1
```

Or:

```bat
install.bat
```

The script also runs the built-in install:

```powershell
.\target\release\opc-bypass.exe install
```

To uninstall, run:

```powershell
.\uninstall.ps1
```

Or:

```bat
uninstall.bat
```

This will:

- Create `%LOCALAPPDATA%\opencode-unlimited\...`
- Copy the binary to `%LOCALAPPDATA%\opencode-unlimited\bin\opc-bypass.exe`
- Add that directory to the user `PATH` if it is not already there

Running `opc-bypass` directly from outside `PATH` adds it the same way. Uninstall removes the directory from the user `PATH` again if present.

Open a new terminal after install.

## Usage

Rotate now:

```powershell
opc-bypass
```

On each run it:

1. Checks for `warp-cli.exe` and `curl.exe`. If any are missing, it lists them and asks whether to install them with `winget`. Declining (or having no `winget`) stops before anything is closed or rotated.
2. Detects a running OpenCode client. If Desktop and CLI are both running, Desktop is used; if only the CLI is running, the CLI is used. The result is saved to `%LOCALAPPDATA%\opencode-unlimited\opencode_client.json`.
3. Closes the detected client first, then rotates the WARP `/64` block and clears the client-side free-limit rows.
4. Reopens the detected client (Desktop, or CLI in a new console window in the current directory) so work can continue, even if the rotation itself failed.
5. Prints how to turn WARP off later, since closing the WARP window only hides it in the taskbar hidden icons.

Turn WARP off later without hunting through the system tray:

```powershell
opc-bypass disconnect
```

Otherwise, click the `^` icon at the bottom-right of the taskbar (Show hidden icons), then open Cloudflare WARP there and toggle it off.

Show help:

```powershell
opc-bypass --help
```

## Requirements

- Windows
- Cloudflare WARP installed (`warp-cli.exe`), offered via `winget` (`Cloudflare.Warp`) when missing
- `curl.exe` available in `PATH`, offered via `winget` (`cURL.cURL`) when missing
- Optional: OpenCode Desktop/CLI for automatic lockout cleanup and reopening

## License

MIT License. See [LICENSE](LICENSE).
