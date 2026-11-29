use serde_json::Value;
use std::env;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const BRAND: &str = "opencode-unlimited";
const CREATE_NO_WINDOW: u32 = 0x08000000;

const ENDPOINTS: [&str; 4] = [
    "https://opencode.ai/cdn-cgi/trace",
    "https://api64.ipify.org",
    "https://cloudflare.com/cdn-cgi/trace",
    "https://1.1.1.1/cdn-cgi/trace",
];

fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn data_root() -> PathBuf {
    if cfg!(windows) {
        if let Ok(v) = env::var("LOCALAPPDATA") {
            return PathBuf::from(v);
        }
        return dirs_home().join("AppData").join("Local");
    }
    if let Ok(v) = env::var("XDG_DATA_HOME") {
        return PathBuf::from(v);
    }
    dirs_home().join(".local").join("share")
}

fn dirs_home() -> PathBuf {
    if let Ok(v) = env::var("HOME") {
        return PathBuf::from(v);
    }
    if let Ok(v) = env::var("USERPROFILE") {
        return PathBuf::from(v);
    }
    PathBuf::from(".")
}

fn dest_dir() -> PathBuf {
    data_root().join(BRAND)
}
fn scripts_dir() -> PathBuf {
    dest_dir().join("scripts")
}
fn bin_dir() -> PathBuf {
    dest_dir().join("bin")
}
fn guard_dir() -> PathBuf {
    dest_dir().join("guard")
}
fn lane_dir() -> PathBuf {
    dest_dir().join("lane")
}
fn guard_state_file() -> PathBuf {
    guard_dir().join("state.json")
}
fn pause_file() -> PathBuf {
    dest_dir().join("keeper.pause")
}
fn egress_config_file() -> PathBuf {
    lane_dir().join("egress_mode.json")
}

fn ensure_dirs() {
    for d in [dest_dir(), scripts_dir(), bin_dir(), guard_dir(), lane_dir()] {
        let _ = fs::create_dir_all(d);
    }
}

fn run_cmd(program: &str, args: &[&str]) -> (i32, String, String) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(output) => {
            let code = output.status.code().unwrap_or(-1);
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            (code, stdout, stderr)
        }
        Err(e) => (-1, String::new(), e.to_string()),
    }
}

fn find_executable(name: &str) -> Option<String> {
    // Try direct invocation first.
    let (code, _, _) = run_cmd(name, &["--version"]);
    if code == 0 {
        return Some(name.to_string());
    }
    // where.exe on Windows
    #[cfg(windows)]
    {
        let (code, out, _) = run_cmd("where.exe", &[name]);
        if code == 0 {
            for line in out.lines() {
                let p = line.trim();
                if !p.is_empty() && Path::new(p).is_file() {
                    return Some(p.to_string());
                }
            }
        }
    }
    None
}

fn find_warp_cli() -> Option<String> {
    if let Ok(v) = env::var("OUC_WARP_BIN") {
        let v = v.trim().to_string();
        if !v.is_empty() && Path::new(&v).is_file() {
            return Some(v);
        }
    }
    if let Some(p) = find_executable("warp-cli.exe") {
        return Some(p);
    }
    if let Some(p) = find_executable("warp-cli") {
        return Some(p);
    }
    let candidates = [
        r"C:\Program Files\Cloudflare\Cloudflare WARP\warp-cli.exe",
        r"C:\Program Files (x86)\Cloudflare\Cloudflare WARP\warp-cli.exe",
    ];
    for c in candidates {
        if Path::new(c).is_file() {
            return Some(c.to_string());
        }
    }
    // LOCALAPPDATA candidate
    let local = data_root().join("Cloudflare").join("Cloudflare WARP").join("warp-cli.exe");
    if local.is_file() {
        return Some(local.to_string_lossy().to_string());
    }
    None
}

fn warp_run(warp_bin: &str, args: &[&str]) -> (i32, String) {
    // Try --accept-tos first.
    let mut full: Vec<&str> = vec!["--accept-tos"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = run_cmd(warp_bin, &full);
    if code == 0 {
        return (code, format!("{}{}", stdout, if stderr.is_empty() { String::new() } else { format!("\n{}", stderr) }));
    }
    let (code2, stdout2, stderr2) = run_cmd(warp_bin, args);
    let out = format!("{}{}", stdout2, if stderr2.is_empty() { String::new() } else { format!("\n{}", stderr2) });
    if code2 == 0 {
        (code2, out)
    } else {
        // return first failure output if both fail
        let out1 = format!("{}{}", stdout, if stderr.is_empty() { String::new() } else { format!("\n{}", stderr) });
        if out1.trim().is_empty() {
            (code2, out)
        } else {
            (code, out1)
        }
    }
}

fn extract_json(text: &str) -> &str {
    if let Some(start) = text.find('{') {
        if let Some(end) = text.rfind('}') {
            if end >= start {
                return &text[start..=end];
            }
        }
    }
    text
}

fn warp_status(warp_bin: &str) -> (bool, String) {
    let (rc, out) = warp_run(warp_bin, &["-j", "status"]);
    if rc == 0 {
        let json_text = extract_json(&out);
        if let Ok(v) = serde_json::from_str::<Value>(json_text) {
            let status_text = v
                .get("status")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_lowercase();
            let connected = status_text == "connected";
            // mode
            let mut mode = String::new();
            if let Some(reason) = v.get("reason") {
                if let Some(sc) = reason.get("SettingsChanged") {
                    if let Some(current) = sc.get("current") {
                        if let Some(op) = current.get("operation_mode") {
                            if let Some(s) = op.as_str() {
                                mode = s.to_string();
                            } else if let Some(obj) = op.as_object() {
                                mode = obj.keys().cloned().collect::<Vec<_>>().join(",");
                            }
                        }
                    }
                }
            }
            if mode.is_empty() {
                mode = warp_mode(warp_bin);
            }
            let _ = connected;
            return (connected, mode);
        }
    }
    // fallback text
    let (rc2, out2) = warp_run(warp_bin, &["status"]);
    let mut connected = false;
    let mut first = String::new();
    for line in out2.lines() {
        let ls = line.trim();
        if ls.is_empty() {
            continue;
        }
        let low = ls.to_lowercase();
        if low.contains("status") || low.contains("connected") {
            if first.is_empty() {
                first = ls.to_string();
            }
            if low.contains("connected") && !low.contains("disconnected") {
                connected = true;
                first = ls.to_string();
                break;
            }
        }
    }
    let mode = warp_mode(warp_bin);
    let _ = rc2;
    let _ = first;
    (connected, mode)
}

fn warp_mode(warp_bin: &str) -> String {
    let (rc, out) = warp_run(warp_bin, &["-j", "settings", "list"]);
    if rc == 0 {
        let json_text = extract_json(&out);
        if let Ok(v) = serde_json::from_str::<Value>(json_text) {
            let op = v
                .get("settings")
                .and_then(|x| x.get("operation_mode"))
                .or_else(|| v.get("operation_mode"));
            if let Some(op) = op {
                if let Some(s) = op.as_str() {
                    return s.to_string();
                }
                if let Some(obj) = op.as_object() {
                    return obj.keys().cloned().collect::<Vec<_>>().join(",");
                }
            }
        }
    }
    let (rc2, out2) = warp_run(warp_bin, &["settings"]);
    if rc2 == 0 {
        for line in out2.lines() {
            let low = line.to_lowercase();
            if low.contains("mode") && line.contains(':') {
                let value = line.rsplit(':').nth(1).unwrap_or("").trim().to_lowercase();
                if ["warp", "proxy", "dns_only", "tunnel_only"].contains(&value.as_str()) {
                    return value;
                }
            }
        }
    }
    String::new()
}

fn get_protocol(warp_bin: &str) -> String {
    let (rc, out) = warp_run(warp_bin, &["-j", "settings"]);
    if rc == 0 {
        let json_text = extract_json(&out);
        if let Ok(v) = serde_json::from_str::<Value>(json_text) {
            let proto = v
                .get("settings")
                .and_then(|x| x.get("warp_tunnel_protocol"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_lowercase();
            if !proto.is_empty() {
                return proto;
            }
        }
    }
    let (rc2, out2) = warp_run(warp_bin, &["settings"]);
    if rc2 == 0 {
        for line in out2.lines() {
            let low = line.to_lowercase();
            if low.contains("protocol") {
                if low.contains("wireguard") {
                    return "wireguard".to_string();
                }
                if low.contains("masque") {
                    return "masque".to_string();
                }
            }
        }
    }
    String::new()
}

fn ensure_protocol(warp_bin: &str) {
    let current = get_protocol(warp_bin);
    if current == "wireguard" {
        return;
    }
    let _ = warp_run(warp_bin, &["tunnel", "protocol", "set", "WireGuard"]);
}

fn ensure_warp_mode(warp_bin: &str, scope: &str) {
    let desired = if scope == "isolated" {
        "proxy"
    } else {
        "warp"
    };
    if warp_mode(warp_bin) == desired {
        return;
    }
    if desired == "proxy" {
        let _ = warp_run(warp_bin, &["proxy", "port", "40000"]);
    }
    let _ = warp_run(warp_bin, &["mode", desired]);
}

fn registration_healthy(warp_bin: &str) -> bool {
    let (rc, _) = warp_run(warp_bin, &["registration", "show"]);
    rc == 0
}

fn repair_registration(warp_bin: &str, max_tries: i32) -> bool {
    if registration_healthy(warp_bin) {
        return true;
    }
    let backoff = [0.0, 2.0, 4.0, 8.0, 12.0, 16.0];
    for attempt in 0..max_tries.max(1) {
        let wait = backoff[attempt as usize % backoff.len()];
        if wait > 0.0 {
            thread::sleep(Duration::from_secs_f64(wait));
        }
        let (rc, out) = warp_run(warp_bin, &["registration", "new"]);
        if rc == 0 {
            return true;
        }
        if out.to_lowercase().contains("old registration") {
            let _ = warp_run(warp_bin, &["registration", "delete"]);
        }
    }
    false
}

fn read_scope() -> String {
    let default_scope = if cfg!(windows) {
        "tun"
    } else {
        "isolated"
    };
    let path = egress_config_file();
    if path.is_file() {
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(s) = v.get("warp_scope").and_then(|x| x.as_str()) {
                    if !s.trim().is_empty() {
                        return s.to_string();
                    }
                }
            }
        }
    }
    default_scope.to_string()
}

fn find_curl() -> Option<String> {
    if let Some(p) = find_executable("curl.exe") {
        return Some(p);
    }
    if let Some(p) = find_executable("curl") {
        return Some(p);
    }
    None
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_multicast()
                && !v.is_unspecified()
                && !v.is_broadcast()
                && !v.is_documentation()
        }
        IpAddr::V6(v) => {
            !v.is_loopback()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_unique_local()
                && !v.is_unicast_link_local()
        }
    }
}

fn parse_ipv6_groups(addr: &str) -> Option<[u16; 8]> {
    let clean = addr.trim().split('%').next().unwrap_or("").trim();
    if clean.is_empty() {
        return None;
    }
    // Split off zone id already handled. Expand ::.
    let mut left: Vec<&str> = Vec::new();
    let mut right: Vec<&str> = Vec::new();
    if clean.contains("::") {
        let parts: Vec<&str> = clean.split("::").collect();
        if parts.len() != 2 {
            return None;
        }
        if !parts[0].is_empty() {
            left = parts[0].split(':').collect();
        }
        if !parts[1].is_empty() {
            right = parts[1].split(':').collect();
        }
    } else {
        left = clean.split(':').collect();
    }
    // Handle IPv4-mapped tail (not common here) by ignoring.
    let total = left.len() + right.len();
    if total > 8 {
        return None;
    }
    let mut groups = [0u16; 8];
    let mut idx = 0;
    for part in &left {
        if part.is_empty() {
            continue;
        }
        groups[idx] = u16::from_str_radix(part, 16).ok()?;
        idx += 1;
    }
    // fill zeros for ::
    if clean.contains("::") {
        let zeros = 8 - total;
        idx += zeros;
    }
    for part in &right {
        if part.is_empty() {
            continue;
        }
        if idx >= 8 {
            return None;
        }
        groups[idx] = u16::from_str_radix(part, 16).ok()?;
        idx += 1;
    }
    // If no :: and total < 8, invalid.
    if !clean.contains("::") && total != 8 {
        return None;
    }
    Some(groups)
}

fn normalize_prefix(addr: &str) -> Option<[u16; 4]> {
    let groups = parse_ipv6_groups(addr)?;
    Some([groups[0], groups[1], groups[2], groups[3]])
}

fn valid_public_ip(text: &str) -> String {
    let cand = text.trim().split('%').next().unwrap_or("").trim();
    if cand.is_empty() || cand.len() > 64 || cand.contains(' ') || cand.contains('<') || cand.contains('>') || cand.contains('"') || cand.contains('\'') {
        return String::new();
    }
    if let Ok(ip) = cand.parse::<IpAddr>() {
        if is_public_ip(ip) {
            return ip.to_string();
        }
    }
    String::new()
}

fn parse_egress_body(text: &str) -> String {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("ip=") {
            let found = valid_public_ip(&line[3..]);
            if !found.is_empty() {
                return found;
            }
        }
    }
    valid_public_ip(text)
}

fn curl_egress(curl: &str, proxy: &str, ipv6: bool, timeout: f64, insecure: bool) -> String {
    for endpoint in ENDPOINTS {
        let mut args: Vec<String> = vec![
            "-sS".to_string(),
            "--max-time".to_string(),
            ((timeout as i64).max(2)).to_string(),
        ];
        if ipv6 {
            args.push("-6".to_string());
        }
        if !proxy.is_empty() {
            args.push("-x".to_string());
            args.push(proxy.to_string());
            if insecure && proxy.to_lowercase().starts_with("https://") {
                args.push("--proxy-insecure".to_string());
            }
        }
        args.push(endpoint.to_string());
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let (code, stdout, _stderr) = run_cmd(curl, &arg_refs);
        if code == 0 || !stdout.is_empty() {
            let found = parse_egress_body(&stdout);
            if !found.is_empty() {
                return found;
            }
        }
    }
    String::new()
}

fn get_egress_ip(scope: &str) -> String {
    let curl = match find_curl() {
        Some(c) => c,
        None => return String::new(),
    };
    if scope == "isolated" {
        let found = curl_egress(&curl, "socks5h://127.0.0.1:40000", false, 6.0, false);
        if !found.is_empty() {
            return found;
        }
    } else {
        let found = curl_egress(&curl, "", true, 6.0, false);
        if !found.is_empty() {
            return found;
        }
        // urllib-style fallback through the environment proxy (no forced -6).
        let found = curl_egress(&curl, "", false, 6.0, false);
        if !found.is_empty() {
            return found;
        }
    }
    String::new()
}

fn get_public_v6(scope: &str) -> String {
    let egress = get_egress_ip(scope);
    if egress.contains(':') {
        return egress;
    }
    String::new()
}

fn get_warp_local_v6() -> Option<String> {
    let (code, out, _) = run_cmd("netsh", &["interface", "ipv6", "show", "addresses"]);
    if code != 0 {
        return None;
    }
    for line in out.lines() {
        // find IPv6-like tokens
        for token in line.split_whitespace() {
            let cand = token.trim_matches(|c: char| c == ':' || c == ',' || c == ';');
            // crude: try parse
            if let Ok(ip) = cand.parse::<std::net::Ipv6Addr>() {
                let s = ip.to_string();
                if ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() {
                    continue;
                }
                // Cloudflare ranges: 2606:, 2a09:
                let low = ip.to_string().to_lowercase();
                if low.starts_with("2606:") || low.starts_with("2a09:") {
                    return Some(s);
                }
            }
        }
    }
    None
}

fn read_guard_blacklist() -> Vec<String> {
    let path = guard_state_file();
    if !path.is_file() {
        return Vec::new();
    }
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = v.get("blacklist").and_then(|x| x.as_array()) {
                return arr
                    .iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect();
            }
        }
    }
    Vec::new()
}

fn write_pause(reason: &str, seconds: i64) {
    ensure_dirs();
    let until = now_unix() + seconds as f64;
    let pid = std::process::id();
    let payload = serde_json::json!({
        "until": until,
        "reason": reason,
        "pid": pid
    });
    let _ = fs::write(pause_file(), serde_json::to_string(&payload).unwrap_or_default());
}

fn remove_pause() {
    let _ = fs::remove_file(pause_file());
}

fn clear_opencode_free_limit() -> usize {
    let mut candidates = Vec::new();
    if let Ok(appdata) = env::var("APPDATA") {
        candidates.push(PathBuf::from(appdata).join("ai.opencode.desktop").join("drafts.sqlite"));
    }
    candidates.push(dirs_home().join(".config").join("ai.opencode.desktop").join("drafts.sqlite"));
    candidates.push(dirs_home().join(".local").join("share").join("opencode").join("drafts.sqlite"));

    let mut deleted = 0usize;
    for db_path in candidates {
        if !db_path.is_file() {
            continue;
        }
        if let Ok(conn) = rusqlite::Connection::open(&db_path) {
            let _ = conn.execute("PRAGMA busy_timeout=5000", []);
            let res = conn.execute(
                "DELETE FROM state WHERE key IN ('free-limit','go-upsell','free_usage_limit','usage_limit','quota_exceeded')",
                [],
            );
            if let Ok(n) = res {
                deleted += n;
                let _ = conn.execute("COMMIT", []);
            }
        }
    }
    deleted
}

fn full_registration_reset(warp_bin: &str, scope: &str) -> bool {
    let _ = warp_run(warp_bin, &["disconnect"]);
    let _ = warp_run(warp_bin, &["registration", "delete"]);
    for _ in 0..15 {
        if !registration_healthy(warp_bin) {
            break;
        }
        thread::sleep(Duration::from_millis(300));
    }
    if !repair_registration(warp_bin, 4) {
        return false;
    }
    ensure_warp_mode(warp_bin, scope);
    let _ = warp_run(warp_bin, &["connect"]);
    true
}

fn hop_once(warp_bin: &str, avoid_raw: &[String], previous: &str) -> Option<String> {
    let mut avoid: Vec<[u16; 4]> = avoid_raw
        .iter()
        .filter_map(|v| normalize_prefix(v))
        .collect();
    if let Some(p) = normalize_prefix(previous) {
        if !avoid.contains(&p) {
            avoid.push(p);
        }
    }
    let avoid_set = avoid;

    let scope = read_scope();
    ensure_warp_mode(warp_bin, &scope);
    ensure_protocol(warp_bin);

    // connect if disconnected
    let (connected, _) = warp_status(warp_bin);
    if !connected {
        let _ = warp_run(warp_bin, &["connect"]);
        for _ in 0..4 {
            thread::sleep(Duration::from_secs_f64(1.5));
            let (c, _) = warp_status(warp_bin);
            if c {
                break;
            }
        }
        let (c, _) = warp_status(warp_bin);
        if !c {
            return None;
        }
    }

    let mut seen: Option<String> = None;

    for _rotation in 0..3 {
        let _ = warp_run(warp_bin, &["tunnel", "rotate-keys"]);
        let _ = warp_run(warp_bin, &["disconnect"]);
        thread::sleep(Duration::from_millis(800));
        let _ = warp_run(warp_bin, &["connect"]);

        for _ in 0..6 {
            thread::sleep(Duration::from_secs_f64(1.5));
            // rotated_egress
            let (conn, _) = warp_status(warp_bin);
            if conn {
                let cand = get_public_v6(&scope);
                if !cand.is_empty() {
                    if let Some(pref) = normalize_prefix(&cand) {
                        if !avoid_set.contains(&pref) {
                            return Some(cand);
                        }
                    }
                }
            }
        }
        let observed = get_public_v6(&scope);
        if !observed.is_empty() {
            seen = Some(observed);
        }
        let (conn, _) = warp_status(warp_bin);
        if !conn {
            if repair_registration(warp_bin, 4) {
                ensure_warp_mode(warp_bin, &scope);
                let _ = warp_run(warp_bin, &["connect"]);
            }
        }
    }

    // full registration reset
    if full_registration_reset(warp_bin, &scope) {
        for _ in 0..6 {
            thread::sleep(Duration::from_secs_f64(1.5));
            let (conn, _) = warp_status(warp_bin);
            if conn {
                let cand = get_public_v6(&scope);
                if !cand.is_empty() {
                    if let Some(pref) = normalize_prefix(&cand) {
                        if !avoid_set.contains(&pref) {
                            return Some(cand);
                        }
                    }
                }
            }
            let observed = get_public_v6(&scope);
            if !observed.is_empty() {
                seen = Some(observed);
            }
        }
    }

    let (conn, _) = warp_status(warp_bin);
    if !conn {
        return None;
    }
    // reused or unreachable -> None
    let _ = seen;
    None
}

fn install() -> i32 {
    ensure_dirs();
    // Copy current executable to bin dir
    let current_exe = match env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to locate current executable: {}", e);
            return 1;
        }
    };
    let target = bin_dir().join("opc-bypass.exe");
    if current_exe != target {
        if let Err(e) = fs::copy(&current_exe, &target) {
            eprintln!("Failed to copy binary: {}", e);
            return 1;
        }
    }
    // Update user PATH on Windows
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
            let current_path: String = env_key.get_value("Path").unwrap_or_default();
            let target_str = bin_dir().to_string_lossy().to_string();
            let parts: Vec<&str> = current_path.split(';').filter(|p| !p.is_empty()).collect();
            if !parts.iter().any(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(target_str.trim_end_matches('\\'))) {
                let new_path = if current_path.is_empty() {
                    target_str.clone()
                } else {
                    format!("{};{}", target_str, current_path)
                };
                if let Err(e) = env_key.set_value("Path", &new_path) {
                    eprintln!("Failed to update PATH: {}", e);
                    return 1;
                }
                println!("Added {} to user PATH.", target_str);
            } else {
                println!("User PATH already contains {}.", target_str);
            }
        } else {
            eprintln!("Could not open registry Environment key.");
            return 1;
        }
    }
    println!("Install complete. Open a new terminal and run: opc-bypass");
    0
}

fn uninstall() -> i32 {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
            let current_path: String = env_key.get_value("Path").unwrap_or_default();
            let target_str = bin_dir().to_string_lossy().to_string();
            let new_parts: Vec<&str> = current_path
                .split(';')
                .filter(|p| !p.is_empty())
                .filter(|p| p.trim_end_matches('\\').to_lowercase() != target_str.trim_end_matches('\\').to_lowercase())
                .collect();
            let new_path = new_parts.join(";");
            if let Err(e) = env_key.set_value("Path", &new_path) {
                eprintln!("Failed to update PATH: {}", e);
            } else {
                println!("Removed {} from user PATH.", target_str);
            }
        }
    }
    let dir = dest_dir();
    // Best-effort removal; running binary may lock the exe.
    let _ = fs::remove_dir_all(&dir);
    if dir.exists() {
        eprintln!("Could not fully remove {}. Close any running opc-bypass and delete it manually.", dir.display());
        return 1;
    }
    println!("Uninstall complete.");
    0
}

fn kill_opencode_processes() {
    for name in ["opencode-cli.exe", "OpenCode.exe"] {
        let _ = run_cmd("taskkill", &["/F", "/IM", name]);
    }
}

fn open_warp_gui() {
    let candidates = [
        r"C:\Program Files\Cloudflare\Cloudflare WARP\Cloudflare WARP.exe",
        r"C:\Program Files (x86)\Cloudflare\Cloudflare WARP\Cloudflare WARP.exe",
    ];
    for c in candidates {
        if Path::new(c).is_file() {
            let mut cmd = Command::new(c);
            #[cfg(windows)]
            {
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            let _ = cmd.spawn();
            return;
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 && (args[1] == "install" || args[1] == "--install" || args[1] == "setup" || args[1] == "--setup") {
        std::process::exit(install());
    }
    if args.len() > 1 && (args[1] == "uninstall" || args[1] == "--uninstall") {
        std::process::exit(uninstall());
    }
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h" || args[1] == "help") {
        println!("opc-bypass: manually rotate the Cloudflare WARP /64 identity.");
        println!("Usage: opc-bypass [install|uninstall]");
        std::process::exit(0);
    }

    // Open the Cloudflare WARP (1.1.1.1) window, like the original flow.
    open_warp_gui();

    // main hop
    let warp_bin = match find_warp_cli() {
        Some(w) => w,
        None => {
            eprintln!("warp-cli.exe not found");
            std::process::exit(1);
        }
    };

    let old_v6 = get_public_v6(&read_scope());
    let old_display = if old_v6.is_empty() {
        get_warp_local_v6().unwrap_or_else(|| "?".to_string())
    } else {
        old_v6.clone()
    };
    println!("old /64: {}", old_display);

    let avoid_raw = read_guard_blacklist();

    println!("-- rotating --");
    write_pause("zen-hop", 300);

    let new_v6 = hop_once(&warp_bin, &avoid_raw, &old_display);

    remove_pause();

    if new_v6.is_none() {
        println!("-- rotation failed; the keeper will keep the tunnel alive and retry --");
        std::process::exit(1);
    }
    let new_v6 = new_v6.unwrap();

    // Best-effort: stop OpenCode processes so the client-side lockout can be
    // cleared without a locked database. (Requested feature; not exercised in
    // automated tests.)
    let _ = kill_opencode_processes();

    let _ = clear_opencode_free_limit();

    println!("new /64: {}", new_v6);
    let old_prefix = normalize_prefix(&old_display);
    let new_prefix = normalize_prefix(&new_v6);
    if let (Some(op), Some(np)) = (old_prefix, new_prefix) {
        if np != op {
            println!("new /64 prefix accepted; re-send your message.");
            std::process::exit(0);
        }
    }
    if new_v6 != old_display {
        println!("new address accepted; re-send your message.");
        std::process::exit(0);
    }

    println!("Cloudflare returned the same /64 block; run the command again.");
    std::process::exit(1);
}
