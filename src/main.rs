use serde_json::Value;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const BRAND: &str = "opencode-unlimited";
const CREATE_NO_WINDOW: u32 = 0x08000000;
const CREATE_NEW_CONSOLE: u32 = 0x00000010;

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
fn opencode_client_file() -> PathBuf {
    dest_dir().join("opencode_client.json")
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

fn find_on_path(name: &str) -> Option<String> {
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

fn collect_newest_named_file(
    dir: &Path,
    file_name: &str,
    depth: usize,
    max_depth: usize,
    best: &mut Option<(SystemTime, PathBuf)>,
) {
    if depth > max_depth {
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_newest_named_file(&path, file_name, depth + 1, max_depth, best);
        } else if path
            .file_name()
            .map(|n| n.to_string_lossy().eq_ignore_ascii_case(file_name))
            .unwrap_or(false)
        {
            let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
            let replace = match best {
                Some((best_time, _)) => modified > *best_time,
                None => true,
            };
            if replace {
                *best = Some((modified, path));
            }
        }
    }
}

fn find_newest_named_file(root: &Path, file_name: &str, max_depth: usize) -> Option<String> {
    if !root.is_dir() {
        return None;
    }
    let mut best = None;
    collect_newest_named_file(root, file_name, 0, max_depth, &mut best);
    best.map(|(_, path)| path.to_string_lossy().to_string())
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
    let winget_links = data_root()
        .join("Microsoft")
        .join("WinGet")
        .join("Links")
        .join("curl.exe");
    if winget_links.is_file() {
        return Some(winget_links.to_string_lossy().to_string());
    }
    let packages_root = data_root().join("Microsoft").join("WinGet").join("Packages");
    if let Ok(entries) = fs::read_dir(&packages_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_curl_package = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase().starts_with("curl.curl"))
                .unwrap_or(false);
            if is_curl_package {
                if let Some(found) = find_newest_named_file(&path, "curl.exe", 4) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn prompt_yes_no(question: &str) -> bool {
    print!("{} [y/n] ", question);
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

fn run_inherited(program: &str, args: &[&str]) -> bool {
    match Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(e) => {
            eprintln!("Failed to run {}: {}", program, e);
            false
        }
    }
}

fn install_package_with_winget(package_id: &str) -> bool {
    if find_on_path("winget.exe").is_none() && find_on_path("winget").is_none() {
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

fn ensure_dependencies() -> Option<String> {
    let mut warp_bin = find_warp_cli();
    let mut curl_bin = find_curl();
    if warp_bin.is_some() && curl_bin.is_some() {
        return warp_bin;
    }
    let mut missing: Vec<&str> = Vec::new();
    if warp_bin.is_none() {
        missing.push("Cloudflare WARP (warp-cli.exe)");
    }
    if curl_bin.is_none() {
        missing.push("curl (curl.exe)");
    }
    println!("Missing dependencies: {}", missing.join(", "));
    if !prompt_yes_no("Install missing dependencies now?") {
        eprintln!(
            "Cannot continue without: {}. Install them manually, then run opc-bypass again.",
            missing.join(", ")
        );
        return None;
    }
    if warp_bin.is_none() {
        let _ = install_package_with_winget("Cloudflare.Warp");
        for _ in 0..15 {
            if let Some(found) = find_warp_cli() {
                warp_bin = Some(found);
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
        if warp_bin.is_none() {
            eprintln!("Cloudflare WARP still not found. Install it manually from https://1.1.1.1/ and run opc-bypass again.");
        }
    }
    if curl_bin.is_none() {
        let _ = install_package_with_winget("cURL.cURL");
        for _ in 0..10 {
            if let Some(found) = find_curl() {
                curl_bin = Some(found);
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
        if curl_bin.is_none() {
            eprintln!("curl still not found after install. Open a new terminal and run opc-bypass again.");
        }
    }
    if warp_bin.is_none() || curl_bin.is_none() {
        return None;
    }
    println!("Dependencies ready; continuing.");
    warp_bin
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
    let mut value = String::new();
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ) {
            value = env_key.get_value("Path").unwrap_or_default();
        }
    }
    value
}

fn write_user_path(new_path: &String) -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(env_key) = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE) {
            return env_key.set_value("Path", new_path).is_ok();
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
    ensure_dir_in_user_path(&bin_dir())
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
    remove_dir_from_user_path(&bin_dir())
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
        ensure_dirs();
        let target = bin_dir().join("opc-bypass.exe");
        let mut dir_to_add = bin_dir();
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
    ensure_dirs();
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
    let dir = dest_dir();
    let _ = fs::remove_dir_all(&dir);
    if dir.exists() {
        eprintln!("Could not fully remove {}. Close any running opc-bypass and delete it manually.", dir.display());
        return 1;
    }
    println!("Uninstall complete.");
    0
}

struct OpencodeRunState {
    desktop_running: bool,
    cli_running: bool,
    desktop_path: Option<String>,
    cli_path: Option<String>,
}

fn classify_opencode_process(name: &str, exe_path: &str) -> Option<&'static str> {
    let file_name = if exe_path.trim().is_empty() {
        name.to_string()
    } else {
        Path::new(exe_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| name.to_string())
    };
    let lower_name = file_name.to_lowercase();
    if lower_name == "opencode-cli.exe" {
        return Some("cli");
    }
    if lower_name == "opencode-pty.exe" {
        return None;
    }
    let lower_path = exe_path.to_lowercase().replace('/', "\\");
    if lower_path.contains("ai.opencode.desktop") {
        return Some("desktop");
    }
    if lower_path.contains(".opencode\\bin") || lower_path.contains(".bun\\bin") {
        return Some("cli");
    }
    if lower_path.contains("programs\\opencode\\")
        || lower_path.contains("program files\\opencode\\")
        || lower_path.contains("program files (x86)\\opencode\\")
    {
        return Some("desktop");
    }
    if file_name == "OpenCode.exe" {
        return Some("desktop");
    }
    if lower_name == "opencode.exe" {
        return Some("cli");
    }
    None
}

fn running_opencode_process_infos() -> Vec<(String, String)> {
    let script = "Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'OpenCode.exe' -or $_.Name -eq 'opencode-cli.exe' -or $_.Name -eq 'opencode.exe' } | Select-Object Name, ExecutablePath | ConvertTo-Json -Compress";
    let (code, stdout, _) = run_cmd("powershell.exe", &["-NoProfile", "-Command", script]);
    if code != 0 {
        return Vec::new();
    }
    let text = stdout.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let value: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let items = match value {
        Value::Array(items) => items,
        other => vec![other],
    };
    let mut infos = Vec::new();
    for item in items {
        let name = item
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let exe_path = item
            .get("ExecutablePath")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !name.is_empty() {
            infos.push((name, exe_path));
        }
    }
    infos
}

fn tasklist_process_names() -> Vec<String> {
    let (_, out, _) = run_cmd("tasklist", &["/FO", "CSV", "/NH"]);
    let mut names = Vec::new();
    for line in out.lines() {
        let trimmed = line.trim().trim_start_matches('"');
        if trimmed.is_empty() {
            continue;
        }
        let name = trimmed.split(',').next().unwrap_or("").trim_end_matches('"');
        if !name.is_empty() {
            names.push(name.to_string());
        }
    }
    names
}

fn detect_opencode_client() -> OpencodeRunState {
    let mut state = OpencodeRunState {
        desktop_running: false,
        cli_running: false,
        desktop_path: None,
        cli_path: None,
    };
    let infos = running_opencode_process_infos();
    if infos.is_empty() {
        let names = tasklist_process_names();
        state.desktop_running = names.iter().any(|n| n == "OpenCode.exe");
        state.cli_running = names
            .iter()
            .any(|n| n == "opencode-cli.exe" || n == "opencode.exe");
        return state;
    }
    for (name, exe_path) in infos {
        match classify_opencode_process(&name, &exe_path) {
            Some("desktop") => {
                state.desktop_running = true;
                if state.desktop_path.is_none()
                    && !exe_path.is_empty()
                    && Path::new(&exe_path).is_file()
                {
                    state.desktop_path = Some(exe_path);
                }
            }
            Some("cli") => {
                state.cli_running = true;
                if state.cli_path.is_none()
                    && !exe_path.is_empty()
                    && Path::new(&exe_path).is_file()
                {
                    state.cli_path = Some(exe_path);
                }
            }
            _ => {}
        }
    }
    state
}

fn decide_opencode_client_mode(desktop_running: bool, cli_running: bool) -> &'static str {
    if desktop_running {
        "desktop"
    } else if cli_running {
        "cli"
    } else {
        "none"
    }
}

fn save_opencode_client(
    mode: &str,
    exe_path: Option<&str>,
    desktop_running: bool,
    cli_running: bool,
) {
    ensure_dirs();
    let payload = serde_json::json!({
        "mode": mode,
        "executable": exe_path.unwrap_or(""),
        "desktop_running": desktop_running,
        "cli_running": cli_running,
        "updated_at": now_unix()
    });
    let _ = fs::write(
        opencode_client_file(),
        serde_json::to_string(&payload).unwrap_or_default(),
    );
}

fn saved_opencode_executable(mode: &str) -> Option<String> {
    let text = fs::read_to_string(opencode_client_file()).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    if value.get("mode").and_then(|v| v.as_str()) != Some(mode) {
        return None;
    }
    let exe = value
        .get("executable")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !exe.is_empty() && Path::new(&exe).is_file() {
        Some(exe)
    } else {
        None
    }
}

fn find_desktop_exe() -> Option<String> {
    let local = data_root();
    let candidates = [
        local
            .join("Programs")
            .join("ai.opencode.desktop")
            .join("OpenCode.exe"),
        local.join("Programs").join("OpenCode").join("OpenCode.exe"),
        local.join("OpenCode").join("OpenCode.exe"),
        PathBuf::from(r"C:\Program Files\OpenCode\OpenCode.exe"),
        PathBuf::from(r"C:\Program Files\ai.opencode.desktop\OpenCode.exe"),
    ];
    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    find_on_path("OpenCode.exe")
}

fn find_cli_exe() -> Option<String> {
    let appdata = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| dirs_home().join("AppData").join("Roaming"));
    let desktop_cli_root = appdata.join("ai.opencode.desktop").join("cli");
    if let Some(found) = find_newest_named_file(&desktop_cli_root, "opencode-cli.exe", 4) {
        return Some(found);
    }
    let local = data_root();
    let home = dirs_home();
    let candidates = [
        local
            .join("Programs")
            .join("ai.opencode.desktop")
            .join("resources")
            .join("opencode-cli.exe"),
        home.join(".opencode").join("bin").join("opencode.exe"),
        local.join("opencode").join("opencode.exe"),
        home.join(".bun").join("bin").join("opencode.exe"),
        appdata.join("npm").join("opencode.cmd"),
    ];
    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    find_on_path("opencode.exe")
        .or_else(|| find_on_path("opencode.cmd"))
        .or_else(|| find_on_path("opencode-cli.exe"))
        .or_else(|| find_on_path("opencode"))
}

fn resolve_opencode_executable(mode: &str, state: &OpencodeRunState) -> Option<String> {
    match mode {
        "desktop" => state
            .desktop_path
            .clone()
            .filter(|p| Path::new(p.as_str()).is_file())
            .or_else(find_desktop_exe)
            .or_else(|| saved_opencode_executable("desktop")),
        "cli" => state
            .cli_path
            .clone()
            .filter(|p| Path::new(p.as_str()).is_file())
            .or_else(find_cli_exe)
            .or_else(|| saved_opencode_executable("cli")),
        _ => None,
    }
}

fn kill_opencode_processes() {
    for name in ["OpenCode.exe", "opencode-cli.exe", "opencode.exe"] {
        let _ = run_cmd("taskkill", &["/F", "/IM", name]);
    }
}

fn wait_opencode_stopped() {
    let targets = ["opencode.exe", "opencode-cli.exe"];
    for _ in 0..10 {
        let names = tasklist_process_names();
        let still_running = names
            .iter()
            .any(|n| targets.contains(&n.to_lowercase().as_str()));
        if !still_running {
            return;
        }
        thread::sleep(Duration::from_millis(500));
    }
    eprintln!("Warning: OpenCode processes may still be running.");
}

fn reopen_opencode_client(mode: &str, exe_path: Option<String>) {
    let exe = match exe_path {
        Some(p) if Path::new(&p).is_file() => p,
        _ => {
            eprintln!("Could not find the {} executable to reopen.", mode);
            return;
        }
    };
    if mode == "desktop" {
        println!("Reopening OpenCode Desktop: {}", exe);
        let mut cmd = Command::new(&exe);
        if let Ok(cwd) = env::current_dir() {
            cmd.current_dir(cwd);
        }
        match cmd.spawn() {
            Ok(_) => {}
            Err(e) => eprintln!("Failed to reopen OpenCode Desktop: {}", e),
        }
        return;
    }
    if mode == "cli" {
        println!("Reopening OpenCode CLI: {}", exe);
        let cwd = env::current_dir().unwrap_or_else(|_| dirs_home());
        let lower_exe = exe.to_lowercase();
        let mut cmd = if lower_exe.ends_with(".cmd") || lower_exe.ends_with(".bat") {
            let mut cmd = Command::new("cmd");
            cmd.args([
                "/c",
                "start",
                "",
                "/D",
                &cwd.to_string_lossy(),
                &exe,
            ]);
            cmd
        } else {
            let mut cmd = Command::new(&exe);
            cmd.current_dir(&cwd);
            #[cfg(windows)]
            {
                cmd.creation_flags(CREATE_NEW_CONSOLE);
            }
            cmd
        };
        match cmd.spawn() {
            Ok(_) => {}
            Err(e) => eprintln!("Failed to reopen OpenCode CLI: {}", e),
        }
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

fn disconnect_warp() -> i32 {
    let warp_bin = match find_warp_cli() {
        Some(w) => w,
        None => {
            eprintln!("warp-cli.exe not found; Cloudflare WARP does not appear to be installed.");
            return 1;
        }
    };
    let (code, _) = warp_run(&warp_bin, &["disconnect"]);
    if code != 0 {
        eprintln!("Failed to disconnect Cloudflare WARP.");
        return 1;
    }
    let (connected, _) = warp_status(&warp_bin);
    if connected {
        eprintln!("Cloudflare WARP is still connected.");
        return 1;
    }
    println!("Cloudflare WARP disconnected.");
    0
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 && (args[1] == "install" || args[1] == "--install" || args[1] == "setup" || args[1] == "--setup") {
        std::process::exit(install());
    }
    if args.len() > 1 && (args[1] == "uninstall" || args[1] == "--uninstall") {
        std::process::exit(uninstall());
    }
    if args.len() > 1 && (args[1] == "disconnect" || args[1] == "--disconnect" || args[1] == "off") {
        std::process::exit(disconnect_warp());
    }
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h" || args[1] == "help") {
        println!("opc-bypass: manually rotate the Cloudflare WARP /64 identity.");
        println!("Usage: opc-bypass [install|uninstall|disconnect]");
        println!("Run \"opc-bypass disconnect\" to turn Cloudflare WARP off without hunting through hidden icons.");
        println!("Checks for warp-cli.exe and curl.exe and offers to install missing ones with winget.");
        println!("Closes a running OpenCode client before rotating, then reopens it. Desktop takes priority when both Desktop and CLI are running.");
        std::process::exit(0);
    }

    let warp_bin = match ensure_dependencies() {
        Some(w) => w,
        None => std::process::exit(1),
    };

    ensure_opc_bypass_in_path();

    open_warp_gui();

    let run_state = detect_opencode_client();
    let client_mode =
        decide_opencode_client_mode(run_state.desktop_running, run_state.cli_running).to_string();
    let client_exe = resolve_opencode_executable(&client_mode, &run_state);
    if client_mode != "none" {
        if run_state.desktop_running && run_state.cli_running {
            println!("Detected OpenCode Desktop and CLI running; using Desktop.");
        } else if run_state.desktop_running {
            println!("Detected OpenCode Desktop running.");
        } else {
            println!("Detected OpenCode CLI running.");
        }
        save_opencode_client(
            &client_mode,
            client_exe.as_deref(),
            run_state.desktop_running,
            run_state.cli_running,
        );
        println!("Closing OpenCode ({}) before rotation...", client_mode);
        kill_opencode_processes();
        wait_opencode_stopped();
    } else {
        println!("No running OpenCode client detected; nothing to close or reopen.");
    }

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

    let mut exit_code = 0;
    match new_v6 {
        None => {
            println!("-- rotation failed; the keeper will keep the tunnel alive and retry --");
            exit_code = 1;
        }
        Some(new_v6) => {
            let cleared = clear_opencode_free_limit();
            if cleared > 0 {
                println!("Cleared {} OpenCode free-limit row(s).", cleared);
            }
            println!("new /64: {}", new_v6);
            let old_prefix = normalize_prefix(&old_display);
            let new_prefix = normalize_prefix(&new_v6);
            let prefix_accepted = match (old_prefix, new_prefix) {
                (Some(op), Some(np)) => np != op,
                _ => false,
            };
            if prefix_accepted {
                println!("new /64 prefix accepted; re-send your message.");
            } else if new_v6 != old_display {
                println!("new address accepted; re-send your message.");
            } else {
                println!("Cloudflare returned the same /64 block; run the command again.");
                exit_code = 1;
            }
        }
    }

    if client_mode != "none" {
        reopen_opencode_client(&client_mode, client_exe);
    }

    let (warp_connected, _) = warp_status(&warp_bin);
    if warp_connected {
        println!("Cloudflare WARP is still connected.");
        println!("To turn it off later, run: opc-bypass disconnect");
        println!("Or click the ^ icon at the bottom-right of the taskbar (Show hidden icons), then open Cloudflare WARP there.");
    }

    std::process::exit(exit_code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_wins_when_both_running() {
        assert_eq!(decide_opencode_client_mode(true, true), "desktop");
        assert_eq!(decide_opencode_client_mode(true, false), "desktop");
        assert_eq!(decide_opencode_client_mode(false, true), "cli");
        assert_eq!(decide_opencode_client_mode(false, false), "none");
    }

    #[test]
    fn bundled_cli_classifies_as_cli() {
        assert_eq!(
            classify_opencode_process(
                "opencode-cli.exe",
                r"C:\Users\MK\AppData\Roaming\ai.opencode.desktop\cli\2.5.1-x64\opencode-cli.exe"
            ),
            Some("cli")
        );
    }

    #[test]
    fn desktop_exe_classifies_as_desktop() {
        assert_eq!(
            classify_opencode_process(
                "OpenCode.exe",
                r"C:\Users\MK\AppData\Local\Programs\ai.opencode.desktop\OpenCode.exe"
            ),
            Some("desktop")
        );
        assert_eq!(
            classify_opencode_process("OpenCode.exe", r"C:\Tools\OpenCode.exe"),
            Some("desktop")
        );
    }

    #[test]
    fn standalone_cli_classifies_as_cli() {
        assert_eq!(
            classify_opencode_process(
                "opencode.exe",
                r"C:\Users\MK\.opencode\bin\opencode.exe"
            ),
            Some("cli")
        );
        assert_eq!(
            classify_opencode_process("opencode.exe", r"C:\Tools\opencode.exe"),
            Some("cli")
        );
    }

    #[test]
    fn pty_helper_is_ignored() {
        assert_eq!(
            classify_opencode_process(
                "opencode-pty.exe",
                r"C:\Users\MK\.cache\opencode\bin\opencode-pty.exe"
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
}
