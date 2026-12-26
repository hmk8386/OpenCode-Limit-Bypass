mod opencode;
mod util;
mod warp;

use std::env;
use std::fs;
use std::path::Path;

const VERSION: &str = "2.1.0";
const BRAND: &str = "opencode-unlimited";
const PROBE_MESSAGE: &str = "Ch\u{00e0}o";
const DEFAULT_CONTINUE_MSG: &str = "ti\u{1ebf}p t\u{1ee5c}";

struct Config {
    keep_client: bool,
    probe_timeout: f64,
    max_attempts: usize,
    force_ipv6: bool,
    probe_retries: usize,
    continue_msg: String,
    restore_timeout: usize,
}

impl Config {
    fn from_env(keep_client: bool) -> Self {
        let probe_timeout = util::env_usize("OUC_PROBE_TIMEOUT", 30).max(1) as f64;
        let max_attempts = util::env_usize("OUC_MAX_ATTEMPTS", 0);
        let force_ipv6 = util::env_bool("OUC_FORCE_IPV6", true);
        let probe_retries = util::env_usize("OUC_PROBE_RETRIES", 1).min(5);
        let continue_msg = env::var("OUC_CONTINUE_MSG")
            .unwrap_or_else(|_| DEFAULT_CONTINUE_MSG.to_string());
        let restore_timeout = util::env_usize("OUC_RESTORE_TIMEOUT", 10).max(1);
        Self {
            keep_client,
            probe_timeout,
            max_attempts,
            force_ipv6,
            probe_retries,
            continue_msg,
            restore_timeout,
        }
    }
}

fn usage() {
    println!(
        "opc-bypass {} - rotate the Cloudflare WARP IPv6 /64 identity for OpenCode (Windows)",
        VERSION
    );
    println!();
    println!("Usage:");
    println!("  opc-bypass                 Rotate now, reopen OpenCode, send \"{}\" to verify", PROBE_MESSAGE);
    println!("                             it replies, and repeat the rotation until it does");
    println!("  opc-bypass status          Show WARP status, egress IPv6/IPv4, /64 prefix, limit keys");
    println!("  opc-bypass clear           Only clear OpenCode client-side limit state");
    println!("  opc-bypass disconnect      Turn Cloudflare WARP off");
    println!("  opc-bypass install         Install to %LOCALAPPDATA%\\opencode-unlimited\\bin and add it to PATH");
    println!("  opc-bypass uninstall       Remove the installed binary, state and PATH entry");
    println!("  opc-bypass -h | --help     Show this help");
    println!("  opc-bypass -V | --version  Show version");
    println!();
    println!("Options:");
    println!("  --keep-client              Do not close/reopen a running OpenCode client");
    println!("                             (useful when running from inside OpenCode itself)");
    println!("  OUC_FORCE_IPV6=0           Do not launch OpenCode with IPv4 disabled; IPv6 is");
    println!("                             forced by default so the rotated /64 is actually used");
    println!("  OUC_PROBE_RETRIES=1        Retries for non-limit probe failures on the same IP (max 5)");
    println!("  OUC_MAX_ATTEMPTS=0         Maximum rotation attempts (0 = unlimited)");
    println!("  OUC_PROBE_TIMEOUT=30       Seconds to wait for each headless probe reply");
    println!("  OUC_CONTINUE_MSG           Message sent after reopening the CLI session");
    println!();
    println!("Requirements:");
    println!("  Windows, Cloudflare WARP (warp-cli.exe, https://1.1.1.1/), curl.exe.");
    println!("  WARP and curl are offered via winget when missing.");
    println!();
    println!("How it works:");
    println!("  1. Detects a running OpenCode Desktop app or CLI, remembers the open CLI");
    println!("     session id from OpenCode's SQLite database, and stops it before rotating.");
    println!("  2. Rotates the WARP identity: tunnel rotate-keys + reconnect, and if the");
    println!("     IPv6 /64 prefix does not change, deletes and re-creates the WARP");
    println!("     registration so Cloudflare assigns a fresh /64 block. Verifies egress");
    println!("     IPv6 and IPv4 via https://opencode.ai/cdn-cgi/trace and friends.");
    println!("  3. Clears client-side free-limit/upsell markers from OpenCode's local state");
    println!("     (kv.json and drafts.sqlite).");
    println!("  4. Probes OpenCode headlessly with `opencode run \"{}\"` while forcing IPv6", PROBE_MESSAGE);
    println!("     (BUN_FEATURE_FLAG_DISABLE_IPV4=1, since OpenCode otherwise tends to connect");
    println!("     over the shared WARP IPv4 pool). A reply means the new /64 is usable.");
    println!("     A free-usage-limit notice is the ONLY result that triggers another rotation");
    println!("     (skipping previously rejected /64 prefixes and tracking rejected IPv4 egress");
    println!("     for the OUC_FORCE_IPV6=0 fallback). Timeout, empty or other probe errors are");
    println!("     retried on the same IP (OUC_PROBE_RETRIES) and never mark the /64 as exhausted.");
    println!("  5. After a successful probe it reopens the remembered CLI session directly");
    println!("     with `opencode --session <id>` (still with IPv4 disabled), pastes");
    println!("     \"{}\" + Enter into that terminal (override with OUC_CONTINUE_MSG),", DEFAULT_CONTINUE_MSG);
    println!("     verifies the message in OpenCode's database, and reports success.");
    println!("     Return instructions: run `opc-bypass disconnect`.");
}

fn prompt_yes_no(question: &str) -> bool {
    print!("{} [y/n] ", question);
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

fn run_inherited(program: &str, args: &[&str]) -> bool {
    match std::process::Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(e) => {
            eprintln!("Failed to run {}: {}", program, e);
            false
        }
    }
}

fn install_package_with_winget(package_id: &str) -> bool {
    if warp::find_on_path("winget.exe").is_none() && warp::find_on_path("winget").is_none() {
        eprintln!("winget not found; install {} manually.", package_id);
        return false;
    }
    println!("Installing {} with winget...", package_id);
    run_inherited(
        "winget",
        &[
            "install",
            "--id",
            package_id,
            "-e",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ],
    )
}

fn require_deps() -> Option<(String, String)> {
    let mut warp_bin = warp::find_warp_cli();
    let mut curl_bin = warp::find_curl();
    if let (Some(w), Some(c)) = (&warp_bin, &curl_bin) {
        return Some((w.clone(), c.clone()));
    }
    let mut missing: Vec<&str> = Vec::new();
    if warp_bin.is_none() {
        missing.push("Cloudflare WARP (warp-cli.exe)");
    }
    if curl_bin.is_none() {
        missing.push("curl (curl.exe)");
    }
    println!("Missing dependencies: {}", missing.join(", "));
    if util::stdin_is_terminal() && prompt_yes_no("Install missing dependencies now with winget?") {
        if warp_bin.is_none() {
            let _ = install_package_with_winget("Cloudflare.Warp");
            for _ in 0..15 {
                if let Some(found) = warp::find_warp_cli() {
                    warp_bin = Some(found);
                    break;
                }
                util::sleep_ms(1000);
            }
            if warp_bin.is_none() {
                eprintln!("Cloudflare WARP still not found. Install it manually from https://1.1.1.1/ and run opc-bypass again.");
            }
        }
        if curl_bin.is_none() {
            let _ = install_package_with_winget("cURL.cURL");
            for _ in 0..10 {
                if let Some(found) = warp::find_curl() {
                    curl_bin = Some(found);
                    break;
                }
                util::sleep_ms(1000);
            }
            if curl_bin.is_none() {
                eprintln!("curl still not found after install. Open a new terminal and run opc-bypass again.");
            }
        }
    }
    match (warp_bin, curl_bin) {
        (Some(w), Some(c)) => {
            println!("Dependencies ready; continuing.");
            Some((w, c))
        }
        _ => {
            eprintln!(
                "Cannot continue without: {}. Install them manually, then run opc-bypass again.",
                missing.join(", ")
            );
            None
        }
    }
}

fn normalize_path_entry(entry: &str) -> String {
    let mut expanded = entry.trim().trim_matches('"').replace('/', "\\");
    for name in ["LOCALAPPDATA", "USERPROFILE", "APPDATA"] {
        if let Ok(value) = env::var(name) {
            expanded = expanded.replace(&format!("%{}%", name), &value);
        }
    }
    expanded.trim_end_matches('\\').to_lowercase()
}

fn read_user_path() -> String {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ) {
            return env_key.get_value("Path").unwrap_or_default();
        }
    }
    String::new()
}

fn write_user_path(new_path: &str) -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
            return env_key.set_value("Path", &new_path.to_string()).is_ok();
        }
    }
    false
}

fn user_path_contains(dir: &Path) -> bool {
    let target = normalize_path_entry(&dir.to_string_lossy());
    read_user_path()
        .split(';')
        .any(|entry| normalize_path_entry(entry) == target)
}

fn process_path_contains(dir: &str) -> bool {
    let target = normalize_path_entry(dir);
    env::var("PATH")
        .unwrap_or_default()
        .split(';')
        .any(|entry| normalize_path_entry(entry) == target)
}

fn prepend_to_process_path(dir: &str) {
    if process_path_contains(dir) {
        return;
    }
    let current = env::var("PATH").unwrap_or_default();
    let new_path = if current.is_empty() {
        dir.to_string()
    } else {
        format!("{};{}", dir, current)
    };
    env::set_var("PATH", new_path);
}

fn remove_from_process_path(dir: &str) {
    let target = normalize_path_entry(dir);
    let current = env::var("PATH").unwrap_or_default();
    let kept: Vec<&str> = current
        .split(';')
        .filter(|entry| !entry.trim().is_empty() && normalize_path_entry(entry) != target)
        .collect();
    env::set_var("PATH", kept.join(";"));
}

fn ensure_dir_in_user_path(dir: &Path) -> bool {
    let dir_str = dir.to_string_lossy().to_string();
    if user_path_contains(dir) {
        println!("User PATH already contains {}.", dir_str);
        prepend_to_process_path(&dir_str);
        return true;
    }
    let current_path = read_user_path();
    let new_path = if current_path.trim().is_empty() {
        dir_str.clone()
    } else {
        format!("{};{}", dir_str, current_path)
    };
    if !write_user_path(&new_path) {
        eprintln!("Failed to update user PATH.");
        return false;
    }
    println!("Added {} to user PATH.", dir_str);
    prepend_to_process_path(&dir_str);
    user_path_contains(dir)
}

fn ensure_bin_dir_in_user_path() -> bool {
    ensure_dir_in_user_path(&util::bin_dir())
}

fn remove_dir_from_user_path(dir: &Path) -> bool {
    let dir_str = dir.to_string_lossy().to_string();
    let target = normalize_path_entry(&dir_str);
    let current_path = read_user_path();
    let entries: Vec<&str> = current_path
        .split(';')
        .filter(|entry| !entry.trim().is_empty())
        .collect();
    if !entries
        .iter()
        .any(|entry| normalize_path_entry(entry) == target)
    {
        println!("User PATH does not contain {}.", dir_str);
        remove_from_process_path(&dir_str);
        return true;
    }
    let kept: Vec<&str> = entries
        .into_iter()
        .filter(|entry| normalize_path_entry(entry) != target)
        .collect();
    if !write_user_path(&kept.join(";")) {
        eprintln!("Failed to update user PATH.");
        return false;
    }
    println!("Removed {} from user PATH.", dir_str);
    remove_from_process_path(&dir_str);
    !user_path_contains(dir)
}

fn remove_bin_dir_from_user_path() -> bool {
    remove_dir_from_user_path(&util::bin_dir())
}

fn ensure_opc_bypass_in_path() {
    #[cfg(windows)]
    {
        let current_exe = match env::current_exe() {
            Ok(p) => p,
            Err(_) => return,
        };
        if let Some(dir) = current_exe.parent() {
            if user_path_contains(dir) {
                return;
            }
        }
        util::ensure_dirs();
        let target = util::bin_dir().join("opc-bypass.exe");
        let mut dir_to_add = util::bin_dir();
        if current_exe != target {
            if let Err(e) = fs::copy(&current_exe, &target) {
                eprintln!("Could not copy opc-bypass to {}: {}", target.display(), e);
                if let Some(dir) = current_exe.parent() {
                    dir_to_add = dir.to_path_buf();
                }
            }
        }
        if ensure_dir_in_user_path(&dir_to_add) {
            println!("Open a new terminal to run opc-bypass from any directory.");
        }
    }
}

fn install() -> i32 {
    util::ensure_dirs();
    let current_exe = match env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to locate current executable: {}", e);
            return 1;
        }
    };
    let target = util::bin_dir().join("opc-bypass.exe");
    if current_exe != target {
        if let Err(e) = fs::copy(&current_exe, &target) {
            eprintln!("Failed to copy binary: {}", e);
            return 1;
        }
    }
    #[cfg(windows)]
    {
        if !ensure_bin_dir_in_user_path() {
            return 1;
        }
    }
    println!("Install complete. Open a new terminal and run: opc-bypass");
    0
}

fn uninstall() -> i32 {
    #[cfg(windows)]
    {
        let _ = remove_bin_dir_from_user_path();
    }
    let dir = util::dest_dir();
    let _ = fs::remove_dir_all(&dir);
    if dir.exists() {
        eprintln!("Could not fully remove {}. Close any running opc-bypass and delete it manually.", dir.display());
        return 1;
    }
    println!("Uninstall complete.");
    0
}

fn open_warp_gui() {
    let candidates = [
        r"C:\Program Files\Cloudflare\Cloudflare WARP\Cloudflare WARP.exe",
        r"C:\Program Files (x86)\Cloudflare\Cloudflare WARP\Cloudflare WARP.exe",
    ];
    for candidate in candidates {
        if Path::new(candidate).is_file() {
            let _ = util::spawn_cmd(candidate, &[], &[], &[], None, false);
            return;
        }
    }
}

fn cmd_status() -> i32 {
    let warp_bin = warp::find_warp_cli();
    let curl_bin = warp::find_curl();
    if let Some(ref bin) = warp_bin {
        println!("warp-cli: {}", bin);
        let (_, out) = warp::warp_run(bin, &["-j", "status"]);
        println!("{}", out.split_whitespace().collect::<Vec<_>>().join(" "));
        let mode = warp::warp_mode(bin);
        if !mode.is_empty() {
            println!("mode: {}", mode);
        }
        if warp::registration_healthy(bin) {
            println!("registration: present");
        } else {
            println!("registration: missing");
        }
    } else {
        println!("warp-cli: not found");
    }
    let scope = warp::read_scope(warp_bin.as_deref().unwrap_or(""));
    if let (Some(ref bin), Some(_)) = (&warp_bin, &curl_bin) {
        if warp::warp_status_connected(bin) {
            let ip = warp::get_public_v6(&scope);
            println!("egress IPv6: {}", if ip.is_empty() { "none" } else { &ip });
            if let Some(pref) = warp::ipv6_prefix(&ip) {
                println!("active /64: {}", pref);
            }
            let ip4 = warp::get_public_v4(&scope);
            println!("egress IPv4: {}", if ip4.is_empty() { "none" } else { &ip4 });
        }
    }
    let hits = opencode::kv_limit_keys();
    println!(
        "limit keys: {}",
        if hits.is_empty() {
            "none".to_string()
        } else {
            hits.join(", ")
        }
    );
    let client = opencode::detect_opencode_client();
    if client.mode == "none" {
        println!("OpenCode client: not running");
    } else {
        let exe = opencode::resolve_opencode_executable(&client.mode, &client);
        match exe {
            Some(path) => println!("OpenCode client: running ({}) -> {}", client.mode, path),
            None => println!("OpenCode client: running ({})", client.mode),
        }
    }
    0
}

fn cmd_clear() -> i32 {
    let count = opencode::clear_client_state();
    println!("Cleared {} OpenCode limit marker(s).", count);
    0
}

fn cmd_disconnect() -> i32 {
    let warp_bin = match warp::find_warp_cli() {
        Some(b) => b,
        None => {
            eprintln!("warp-cli.exe not found; Cloudflare WARP does not appear to be installed.");
            return 1;
        }
    };
    if warp::warp_run(&warp_bin, &["disconnect"]).0 != 0 {
        eprintln!("Failed to disconnect Cloudflare WARP.");
        return 1;
    }
    if warp::warp_status_connected(&warp_bin) {
        eprintln!("Cloudflare WARP is still connected.");
        return 1;
    }
    println!("Cloudflare WARP disconnected.");
    0
}

fn open_client_for_user(
    client: &opencode::DetectedClient,
    config: &Config,
    remembered: &opencode::RememberedSession,
) -> Option<u32> {
    if config.keep_client || client.mode == "none" {
        return None;
    }
    let exe = opencode::resolve_opencode_executable(&client.mode, client)?;
    let mut session_args: Vec<String> = Vec::new();
    if client.mode == "cli"
        && !remembered.id.is_empty()
        && remembered
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        session_args.push("--session".to_string());
        session_args.push(remembered.id.clone());
    }
    let refs: Vec<&str> = session_args.iter().map(|s| s.as_str()).collect();
    util::trace(&format!(
        "reopen: mode={} exe={} args={} force_ipv6={}",
        client.mode,
        exe,
        session_args.join(","),
        config.force_ipv6
    ));
    let log_off = opencode::open_client_log_offset();
    let pid = opencode::reopen_opencode_client(&client.mode, &exe, &refs, config.force_ipv6)?;
    if client.mode == "cli" {
        if !opencode::wait_for_cli_ready(log_off) {
            return None;
        }
        let after = opencode::detect_opencode_client();
        util::trace(&format!(
            "reopen: wait result=0 mode={} pids={}",
            after.mode,
            after.pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",")
        ));
    }
    Some(pid)
}

fn cmd_rotate(config: &Config) -> i32 {
    util::reset_trace();
    util::trace(&format!(
        "rotate: start (version {}, warp={:?})",
        VERSION,
        warp::find_warp_cli()
    ));
    let (warp_bin, curl_bin) = match require_deps() {
        Some(deps) => deps,
        None => return 1,
    };
    util::trace(&format!(
        "rotate: deps ok (warp={} curl={})",
        warp_bin, curl_bin
    ));
    ensure_opc_bypass_in_path();
    open_warp_gui();

    let scope = warp::read_scope(&warp_bin);
    let mut probe_bin = opencode::find_cli_exe();
    let client = opencode::detect_opencode_client();
    if client.mode == "cli" {
        if let Some(exe) = opencode::resolve_opencode_executable("cli", &client) {
            probe_bin = Some(exe);
        }
    }
    util::trace(&format!(
        "rotate: detected mode={} exe={:?} pids={} probe={:?}",
        client.mode,
        opencode::resolve_opencode_executable(&client.mode, &client),
        client.pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(","),
        probe_bin
    ));

    let remembered = if client.mode == "cli" {
        let session = opencode::remember_original_session();
        if session.id.is_empty() {
            util::trace(&format!("rotate: remember failed detail={}", session.detail));
            if !config.keep_client {
                eprintln!(
                    "Could not remember the current OpenCode session: {}.",
                    if session.detail.is_empty() { "unknown" } else { &session.detail }
                );
                eprintln!("Refusing to close OpenCode without a remembered session.");
                return 1;
            }
        } else {
            println!("Remembered OpenCode session: {}", session.title);
            util::trace(&format!(
                "rotate: remembered session id={} title={} detail={}",
                session.id, session.title, session.detail
            ));
        }
        session
    } else {
        opencode::RememberedSession::default()
    };

    let have_probe = match &probe_bin {
        Some(bin) if Path::new(bin).is_file() => true,
        _ => {
            println!("OpenCode CLI not found; skipping the chat probe and retry loop.");
            false
        }
    };

    let mut failed_prefs: Vec<String> = Vec::new();
    let mut failed_v4s: Vec<String> = Vec::new();
    let mut attempt = 1usize;
    let mut rc = 1i32;

    loop {
        util::trace(&format!("rotate: attempt {} start", attempt));
        if attempt == 1 {
            if client.mode != "none" {
                if config.keep_client {
                    println!(
                        "Detected OpenCode ({}); keeping it running (--keep-client).",
                        client.mode
                    );
                } else {
                    opencode::save_opencode_client(&client);
                    println!("Closing OpenCode ({}) before rotation...", client.mode);
                    println!("Waiting for OpenCode to exit...");
                    opencode::kill_opencode_processes(&client);
                    println!("OpenCode closed.");
                    util::trace("rotate: client closed");
                }
            } else {
                println!("No running OpenCode client detected; nothing to close or reopen.");
            }
        }

        let mut old = String::new();
        let mut old_v4 = String::new();
        let mut new: String;
        let mut new_v4: String;
        let mut old_pref = String::new();
        let mut new_pref = String::new();
        let mut accepted = false;

        loop {
            if old.is_empty() {
                util::trace("rotate: reading current egress IPv6/IPv4");
                old = warp::get_public_v6(&scope);
                old_v4 = warp::get_public_v4(&scope);
                util::trace(&format!("rotate: old={} old_v4={}", old, old_v4));
            }
            println!("old /64: {}", if old.is_empty() { "?" } else { &old });
            if !old_v4.is_empty() {
                println!("old IPv4: {}", old_v4);
            }
            println!("-- rotating --");
            warp::write_pause("zen-hop", 300);
            new = warp::hop_once(&warp_bin, &scope, &failed_prefs, &old).unwrap_or_default();
            warp::remove_pause();
            util::trace(&format!("rotate: hop result={}", new));
            new_v4 = warp::get_public_v4(&scope);
            util::trace(&format!("rotate: new_v4={}", new_v4));
            if new.is_empty() {
                println!("-- rotation failed; WARP left connected, retrying --");
                rc = 1;
                old.clear();
                if !have_probe {
                    break;
                }
                util::sleep_ms(500);
                continue;
            }
            old_pref = warp::ipv6_prefix(&old).unwrap_or_default();
            new_pref = warp::ipv6_prefix(&new).unwrap_or_default();
            if !old_pref.is_empty() && !new_pref.is_empty() && old_pref == new_pref {
                println!("Cloudflare returned the same /64 block; retrying rotation...");
                rc = 1;
                old = new.clone();
                old_v4 = new_v4.clone();
                if !have_probe {
                    break;
                }
                util::sleep_ms(200);
                continue;
            }
            if !new_pref.is_empty() && failed_prefs.contains(&new_pref) {
                println!("Cloudflare returned a previously rejected /64 block; rotating again...");
                util::trace(&format!("rotate: skipping previously rejected prefix {}", new_pref));
                rc = 1;
                old = new.clone();
                old_v4 = new_v4.clone();
                if !have_probe {
                    break;
                }
                util::sleep_ms(200);
                continue;
            }
            if !config.force_ipv6 && !new_v4.is_empty() && failed_v4s.contains(&new_v4) {
                println!(
                    "Cloudflare returned a previously rejected IPv4 egress ({}); rotating again...",
                    new_v4
                );
                util::trace(&format!("rotate: skipping previously rejected IPv4 {}", new_v4));
                rc = 1;
                old = new.clone();
                old_v4 = new_v4.clone();
                if !have_probe {
                    break;
                }
                util::sleep_ms(200);
                continue;
            }
            accepted = true;
            break;
        }

        if !accepted {
            if client.mode != "none" && !config.keep_client {
                util::trace("rotate: reopening client after failed rotation");
                let _ = open_client_for_user(&client, config, &remembered);
            }
            break;
        }

        opencode::clear_client_state();
        println!("new /64: {}", new);
        if !new_v4.is_empty() {
            println!("new IPv4: {}", new_v4);
        }
        if !old_pref.is_empty() && !new_pref.is_empty() && old_pref != new_pref {
            println!("new /64 prefix accepted.");
        } else if new != old {
            println!("new address accepted.");
        }

        if !have_probe {
            if client.mode != "none" && !config.keep_client {
                let _ = open_client_for_user(&client, config, &remembered);
            }
            rc = 0;
            break;
        }

        let probe_exe = probe_bin.clone().unwrap_or_default();
        let mut probe_ok = false;
        let mut probe_retry = 0usize;
        let mut last_status: String;
        let mut last_detail: String;
        loop {
            println!(
                "Waiting for OpenCode to reply to \"{}\" (headless probe, timeout {}s, force_ipv6={})...",
                PROBE_MESSAGE,
                config.probe_timeout as i64,
                config.force_ipv6
            );
            let res = opencode::probe_opencode_once(
                &probe_exe,
                config.probe_timeout,
                PROBE_MESSAGE,
                config.force_ipv6,
            );
            last_status = res.status;
            last_detail = res.detail;
            if last_status == "success" {
                probe_ok = true;
                println!("OpenCode replied: {}", if last_detail.is_empty() { "ok" } else { &last_detail });
                break;
            }
            if last_status == "limit" {
                break;
            }
            if probe_retry < config.probe_retries {
                probe_retry += 1;
                println!(
                    "Probe inconclusive ({}{}); retrying the same egress IP (retry {}/{})...",
                    last_status,
                    if last_detail.is_empty() { String::new() } else { format!(": {}", last_detail) },
                    probe_retry,
                    config.probe_retries
                );
                util::trace(&format!(
                    "probe: non-limit retry {} status={} detail={}",
                    probe_retry, last_status, last_detail
                ));
                util::sleep_ms(500);
                continue;
            }
            break;
        }

        if probe_ok {
            if client.mode != "none" && !config.keep_client {
                if let Some(spawned_pid) = open_client_for_user(&client, config, &remembered) {
                    if client.mode == "cli" && !remembered.id.is_empty() {
                        println!("Reopened OpenCode session: {}", remembered.title);
                        util::sleep_ms(300);
                        match opencode::continue_tui_session(
                            Some(spawned_pid),
                            "",
                            &config.continue_msg,
                            &remembered.id,
                            config.restore_timeout as u64,
                        ) {
                            Ok(()) => {
                                println!(
                                    "Sent \"{}\" in OpenCode session: {}",
                                    config.continue_msg, remembered.title
                                );
                                rc = 0;
                            }
                            Err(e) => {
                                eprintln!(
                                    "Could not send \"{}\" in OpenCode session {}: {}",
                                    config.continue_msg, remembered.title, e
                                );
                                util::trace(&format!("rotate: continue failed detail={}", e));
                                rc = 1;
                            }
                        }
                    } else {
                        rc = 0;
                    }
                } else {
                    eprintln!("Could not reopen OpenCode; start it manually or pass --keep-client.");
                    rc = 1;
                }
            } else {
                rc = 0;
            }
            break;
        }

        match last_status.as_str() {
            "limit" => println!("OpenCode still reports the free-usage limit."),
            "timeout" => println!("OpenCode did not reply within {}s.", config.probe_timeout as i64),
            "empty" => println!("OpenCode returned no reply."),
            _ => println!(
                "OpenCode probe failed ({}).",
                if last_detail.is_empty() { &last_status } else { &last_detail }
            ),
        }

        if last_status != "limit" {
            println!("Probe did not report the free-usage limit; not rotating the IP and not marking this /64 as exhausted.");
            if client.mode != "none" && !config.keep_client {
                let _ = open_client_for_user(&client, config, &remembered);
            }
            rc = 1;
            break;
        }

        if !new_pref.is_empty() && !failed_prefs.contains(&new_pref) {
            failed_prefs.push(new_pref.clone());
            util::trace(&format!("rotate: remembered rejected prefix {}", new_pref));
        }
        if !new_v4.is_empty() && !failed_v4s.contains(&new_v4) {
            failed_v4s.push(new_v4.clone());
            util::trace(&format!("rotate: remembered rejected IPv4 {}", new_v4));
        }
        rc = 1;
        if config.max_attempts > 0 && attempt >= config.max_attempts {
            println!("Reached the maximum number of attempts ({}).", config.max_attempts);
            if client.mode != "none" && !config.keep_client {
                let _ = open_client_for_user(&client, config, &remembered);
            }
            break;
        }
        println!("Trying another WARP /64 block (attempt {})...", attempt + 1);
        attempt += 1;
        util::sleep_ms(300);
    }

    util::trace(&format!("rotate: done rc={} attempts={}", rc, attempt));
    if rc == 0 {
        println!("Done: OpenCode is responding.");
    }
    if warp::warp_status_connected(&warp_bin) {
        println!("Cloudflare WARP is still connected.");
        println!("To turn it off later, run: opc-bypass disconnect");
        println!("Or click the ^ icon at the bottom-right of the taskbar (Show hidden icons), then open Cloudflare WARP there.");
    }
    rc
}

fn parse_args(args: &[String]) -> Result<Option<(String, Config)>, i32> {
    let mut cmd = String::new();
    let mut keep = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "install" | "--install" | "setup" | "--setup" => cmd = "install".to_string(),
            "uninstall" | "--uninstall" => cmd = "uninstall".to_string(),
            "disconnect" | "--disconnect" | "off" => cmd = "disconnect".to_string(),
            "status" | "--status" => cmd = "status".to_string(),
            "clear" | "--clear" | "clear-limit" => cmd = "clear".to_string(),
            "rotate" => cmd = "rotate".to_string(),
            "--keep-client" | "--no-kill" => keep = true,
            "-h" | "--help" | "help" => {
                usage();
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("opc-bypass {}", VERSION);
                return Ok(None);
            }
            other => {
                eprintln!("Unknown argument: {}", other);
                usage();
                return Err(2);
            }
        }
    }
    let config = Config::from_env(keep);
    if cmd.is_empty() {
        cmd = "rotate".to_string();
    }
    Ok(Some((cmd, config)))
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let (cmd, config) = match parse_args(&args) {
        Ok(None) => std::process::exit(0),
        Ok(Some(parsed)) => parsed,
        Err(code) => std::process::exit(code),
    };
    let code = match cmd.as_str() {
        "rotate" => cmd_rotate(&config),
        "status" => cmd_status(),
        "clear" => cmd_clear(),
        "disconnect" => cmd_disconnect(),
        "install" => install(),
        "uninstall" => uninstall(),
        _ => 2,
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opencode::classify_opencode_process;
    use crate::warp::{ipv6_prefix, parse_ipv6_groups};

    #[test]
    fn desktop_wins_when_both_running() {
        assert_eq!(opencode::decide_opencode_client_mode(true, true), "desktop");
        assert_eq!(opencode::decide_opencode_client_mode(true, false), "desktop");
        assert_eq!(opencode::decide_opencode_client_mode(false, true), "cli");
        assert_eq!(opencode::decide_opencode_client_mode(false, false), "none");
    }

    #[test]
    fn bundled_cli_classifies_as_cli() {
        assert_eq!(
            classify_opencode_process(
                "opencode-cli.exe",
                r"C:\Users\MK\AppData\Roaming\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe",
                ""
            ),
            Some("cli")
        );
    }

    #[test]
    fn desktop_exe_classifies_as_desktop() {
        assert_eq!(
            classify_opencode_process(
                "opencode-desktop.exe",
                r"C:\Users\MK\AppData\Local\Programs\ai.opencode.desktop\opencode-desktop.exe",
                ""
            ),
            Some("desktop")
        );
        assert_eq!(
            classify_opencode_process("opencode-desktop.exe", r"C:\Tools\opencode-desktop.exe", ""),
            Some("desktop")
        );
    }

    #[test]
    fn standalone_cli_classifies_as_cli() {
        assert_eq!(
            classify_opencode_process(
                "opencode.exe",
                r"C:\Users\MK\.opencode\bin\opencode.exe",
                ""
            ),
            Some("cli")
        );
        assert_eq!(
            classify_opencode_process("opencode.exe", r"C:\Tools\opencode.exe", ""),
            Some("cli")
        );
    }

    #[test]
    fn pty_helper_is_ignored() {
        assert_eq!(
            classify_opencode_process(
                "opencode-pty.exe",
                r"C:\Users\MK\.cache\opencode\bin\opencode-pty.exe",
                ""
            ),
            None
        );
    }

    #[test]
    fn probe_command_is_ignored() {
        assert_eq!(
            classify_opencode_process(
                "opencode.exe",
                r"C:\Tools\opencode.exe",
                "opencode.exe run Chao --title opc-bypass probe --print-logs"
            ),
            None
        );
    }

    #[test]
    fn path_entry_normalization_handles_case_quotes_and_slashes() {
        assert_eq!(normalize_path_entry("C:\\Tools\\bin\\"), "c:\\tools\\bin");
        assert_eq!(
            normalize_path_entry("\"C:\\Tools\\bin\""),
            "c:\\tools\\bin"
        );
        assert_eq!(normalize_path_entry("C:/Tools/bin/"), "c:\\tools\\bin");
        assert_eq!(
            normalize_path_entry("  C:\\Tools\\BIN  "),
            normalize_path_entry("c:\\tools\\bin")
        );
        assert_ne!(
            normalize_path_entry("C:\\Tools\\bin"),
            normalize_path_entry("C:\\Tools\\other")
        );
    }

    #[test]
    fn ipv6_prefix_extracts_first_64_bits() {
        assert_eq!(
            ipv6_prefix("2a09:bac5:d46c:18be::277:99"),
            Some("2a09:bac5:d46c:18be".to_string())
        );
        assert_eq!(ipv6_prefix("2606:4700:1108:a1b2:1:2:3:4"), Some("2606:4700:1108:a1b2".to_string()));
        assert_eq!(parse_ipv6_groups("::1"), Some([0, 0, 0, 0, 0, 0, 0, 1]));
    }

    #[test]
    fn limit_key_matcher_covers_variants() {
        assert!(util::limit_key_matches("free-limit"));
        assert!(util::limit_key_matches("rate_limit_v2"));
        assert!(util::limit_key_matches("go-upsell"));
        assert!(util::limit_key_matches("quota.exceeded"));
        assert!(!util::limit_key_matches("session_title"));
    }

    #[test]
    fn fail_notice_matcher_cases() {
        assert!(!util::fail_line("Free usage exceeded, subscribe to Go [retrying in 30s attempt #1]").is_empty());
        assert!(!util::fail_line("AI_RetryError: Too Many Requests").is_empty());
        assert!(util::fail_line("Hello, how can I help you?").is_empty());
    }

    #[test]
    fn tasklist_csv_pid_match_is_exact() {
        let out = "\"opencode-desktop.exe\",\"1372\",\"Console\",\"1\",\"12,345 K\"\r\n";
        assert!(opencode::parse_tasklist_csv_has_pid(out, 1372));
        assert!(!opencode::parse_tasklist_csv_has_pid(out, 137));
        assert!(!opencode::parse_tasklist_csv_has_pid(out, 12));
        assert!(!opencode::parse_tasklist_csv_has_pid(
            "INFO: No tasks are running which match the specified criteria.\r\n",
            1372
        ));
    }
}
