# opc-bypass


<a href="https://opc.hmk.us.ci">
  <img src="https://opc.hmk.us.ci/og.png" alt="opc-bypass banner">
</a>
<p align="center"><strong>Manual Cloudflare WARP <code>/64</code> identity rotation for OpenCode.</strong></p>

This is a Rust port of the `opencode-unlimited-hop` tool from the Python project, with feature parity to the `opc-bypass 1.4.0` macOS script. It rotates the active WARP IPv6 `/64` block, clears OpenCode client-side free-limit lockouts, probes OpenCode for a real reply, and reopens the remembered session.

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
2. Detects a running OpenCode Desktop app (`opencode-desktop.exe`) or CLI (`opencode-cli.exe`, `opencode.exe`), remembers the newest CLI session from OpenCode's SQLite database (`session` or `session_v2`), and saves client details to `%LOCALAPPDATA%\opencode-unlimited\opencode_client.json`.
3. Closes the detected client first, then rotates the WARP `/64` block: up to 3 `tunnel rotate-keys` reconnects, followed by a full WARP registration reset if Cloudflare keeps returning the same `/64`. Previously rejected `/64` prefixes are skipped. Rotation succeeds only when a genuinely new `/64` is confirmed via `https://opencode.ai/cdn-cgi/trace` and friends (IPv6 and IPv4 egress are both shown).
4. Clears client-side free-limit/upsell keys from `kv.json`, the `kv` table in `opencode.db`, and `drafts.sqlite`.
5. Probes OpenCode headlessly with `opencode run "Chào" --title "opc-bypass probe" --print-logs --standalone` while forcing IPv6 (`BUN_FEATURE_FLAG_DISABLE_IPV4=1`, with `BUN_FEATURE_FLAG_DISABLE_IPV6` unset). A reply means the new `/64` works. Only a free-usage-limit notice triggers another rotation; timeouts and other errors are retried on the same IP (`OUC_PROBE_RETRIES`) without marking the `/64` as exhausted.
6. Reopens the remembered CLI session with `opencode --session <id>` (still forcing IPv6), pastes "tiếp tục" + Enter into that terminal (`OUC_CONTINUE_MSG`), and verifies the message in OpenCode's database. Desktop clients are simply reopened. The client is also reopened if rotation fails.
7. Prints how to turn WARP off later, since closing the WARP window only hides it in the taskbar hidden icons.

Other commands:

```powershell
opc-bypass status          # WARP status, egress IPv6/IPv4, active /64, limit keys, client
opc-bypass clear           # Only clear OpenCode client-side limit state
opc-bypass disconnect      # Turn Cloudflare WARP off
opc-bypass --version       # Show version
opc-bypass --help          # Show help
```

Run `opc-bypass --keep-client` to leave a running OpenCode client alone (useful when running from inside OpenCode itself).

Environment variables:

| Variable | Default | Meaning |
| --- | --- | --- |
| `OUC_FORCE_IPV6` | `1` | Set to `0` to stop disabling IPv4 for OpenCode launch and probes |
| `OUC_PROBE_TIMEOUT` | `30` | Seconds to wait for each headless probe reply |
| `OUC_PROBE_RETRIES` | `1` | Non-limit probe retries on the same IP (max 5) |
| `OUC_MAX_ATTEMPTS` | `0` | Maximum rotation attempts (`0` = unlimited) |
| `OUC_CONTINUE_MSG` | `tiếp tục` | Message pasted after reopening the CLI session |
| `OUC_RESTORE_TIMEOUT` | `10` | Seconds to wait for the continue message to be recorded |
| `OUC_WARP_BIN` | auto | Explicit path to `warp-cli.exe` |
| `OUC_OPENCODE_BIN` | auto | Explicit path to the OpenCode CLI executable |

Turn WARP off later without hunting through the system tray:

```powershell
opc-bypass disconnect
```

Otherwise, click the `^` icon at the bottom-right of the taskbar (Show hidden icons), then open Cloudflare WARP there and toggle it off.

## Requirements

- Windows
- Cloudflare WARP installed (`warp-cli.exe`), offered via `winget` (`Cloudflare.Warp`) when missing
- `curl.exe` available in `PATH`, offered via `winget` (`cURL.cURL`) when missing
- Optional: OpenCode Desktop/CLI for automatic lockout cleanup, session restore and reopening

## License

MIT License. See [LICENSE](LICENSE).
