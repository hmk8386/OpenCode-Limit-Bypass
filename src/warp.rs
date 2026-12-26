use serde_json::Value;
use std::env;
use std::fs;
use std::net::IpAddr;
use std::path::Path;

use crate::util;

const ENDPOINTS: [&str; 4] = [
    "https://opencode.ai/cdn-cgi/trace",
    "https://api64.ipify.org",
    "https://cloudflare.com/cdn-cgi/trace",
    "https://1.1.1.1/cdn-cgi/trace",
];

pub fn find_on_path(name: &str) -> Option<String> {
    let (code, out, _) = util::run_cmd("where.exe", &[name]);
    if code == 0 {
        for line in out.lines() {
            let p = line.trim();
            if !p.is_empty() && Path::new(p).is_file() {
                return Some(p.to_string());
            }
        }
    }
    None
}

pub fn find_executable(name: &str) -> Option<String> {
    let (code, _, _) = util::run_cmd(name, &["--version"]);
    if code == 0 {
        return Some(name.to_string());
    }
    find_on_path(name)
}

pub fn find_warp_cli() -> Option<String> {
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
    for candidate in candidates {
        if Path::new(candidate).is_file() {
            return Some(candidate.to_string());
        }
    }
    let local = util::data_root()
        .join("Cloudflare")
        .join("Cloudflare WARP")
        .join("warp-cli.exe");
    if local.is_file() {
        return Some(local.to_string_lossy().to_string());
    }
    None
}

pub fn find_curl() -> Option<String> {
    if let Ok(v) = env::var("OUC_CURL_BIN") {
        let v = v.trim().to_string();
        if !v.is_empty() && Path::new(&v).is_file() {
            return Some(v);
        }
    }
    if let Some(p) = find_executable("curl.exe") {
        return Some(p);
    }
    if let Some(p) = find_executable("curl") {
        return Some(p);
    }
    let winget_links = util::data_root()
        .join("Microsoft")
        .join("WinGet")
        .join("Links")
        .join("curl.exe");
    if winget_links.is_file() {
        return Some(winget_links.to_string_lossy().to_string());
    }
    let packages_root = util::data_root()
        .join("Microsoft")
        .join("WinGet")
        .join("Packages");
    if let Ok(entries) = fs::read_dir(&packages_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_curl_package = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase().starts_with("curl.curl"))
                .unwrap_or(false);
            if is_curl_package {
                if let Some(found) = util::find_newest_named_file(&path, "curl.exe", 4) {
                    return Some(found);
                }
            }
        }
    }
    None
}

pub fn warp_run(warp_bin: &str, args: &[&str]) -> (i32, String) {
    let mut full: Vec<&str> = vec!["--accept-tos"];
    full.extend_from_slice(args);
    let (code, stdout, stderr) = util::run_cmd(warp_bin, &full);
    let out1 = format!(
        "{}{}",
        stdout,
        if stderr.is_empty() {
            String::new()
        } else {
            format!("\n{}", stderr)
        }
    );
    if code == 0 {
        return (code, out1);
    }
    let (code2, stdout2, stderr2) = util::run_cmd(warp_bin, args);
    let out2 = format!(
        "{}{}",
        stdout2,
        if stderr2.is_empty() {
            String::new()
        } else {
            format!("\n{}", stderr2)
        }
    );
    if code2 == 0 {
        (code2, out2)
    } else if out1.trim().is_empty() {
        (code2, out2)
    } else {
        (code, out1)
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

pub fn warp_status(warp_bin: &str) -> (bool, String) {
    let (rc, out) = warp_run(warp_bin, &["-j", "status"]);
    if rc == 0 {
        if let Ok(v) = serde_json::from_str::<Value>(extract_json(&out)) {
            let status_text = v
                .get("status")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_lowercase();
            let connected = status_text == "connected";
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
            return (connected, mode);
        }
    }
    let (_, out2) = warp_run(warp_bin, &["status"]);
    let mut connected = false;
    for line in out2.lines() {
        let low = line.trim().to_lowercase();
        if low.contains("connected") && !low.contains("disconnected") {
            connected = true;
            break;
        }
    }
    (connected, warp_mode(warp_bin))
}

pub fn warp_status_connected(warp_bin: &str) -> bool {
    warp_status(warp_bin).0
}

pub fn warp_mode(warp_bin: &str) -> String {
    let (rc, out) = warp_run(warp_bin, &["-j", "settings", "list"]);
    if rc == 0 {
        if let Ok(v) = serde_json::from_str::<Value>(extract_json(&out)) {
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

pub fn get_protocol(warp_bin: &str) -> String {
    let (rc, out) = warp_run(warp_bin, &["-j", "settings"]);
    if rc == 0 {
        if let Ok(v) = serde_json::from_str::<Value>(extract_json(&out)) {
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

pub fn ensure_protocol(warp_bin: &str) {
    if get_protocol(warp_bin) == "wireguard" {
        return;
    }
    let _ = warp_run(warp_bin, &["tunnel", "protocol", "set", "WireGuard"]);
}

pub fn ensure_warp_mode(warp_bin: &str, scope: &str) {
    let desired = if scope == "isolated" { "proxy" } else { "warp" };
    if warp_mode(warp_bin) == desired {
        return;
    }
    if desired == "proxy" {
        let _ = warp_run(warp_bin, &["proxy", "port", "40000"]);
    }
    let _ = warp_run(warp_bin, &["mode", desired]);
}

pub fn registration_healthy(warp_bin: &str) -> bool {
    warp_run(warp_bin, &["registration", "show"]).0 == 0
}

pub fn repair_registration(warp_bin: &str, max_tries: i32) -> bool {
    if registration_healthy(warp_bin) {
        return true;
    }
    let backoff = [0.0, 2.0, 4.0, 8.0, 12.0, 16.0];
    for attempt in 0..max_tries.max(1) {
        let wait = backoff[attempt as usize % backoff.len()];
        if wait > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(wait));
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

pub fn read_scope(warp_bin: &str) -> String {
    let path = util::egress_config_file();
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
    if !warp_bin.is_empty() && warp_mode(warp_bin) == "proxy" {
        return "isolated".to_string();
    }
    "tun".to_string()
}

pub fn read_guard_blacklist() -> Vec<String> {
    let path = util::guard_state_file();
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

pub fn write_pause(reason: &str, seconds: i64) {
    util::ensure_dirs();
    let until = util::now_unix() + seconds as f64;
    let pid = std::process::id();
    let payload = serde_json::json!({
        "until": until,
        "reason": reason,
        "pid": pid
    });
    let _ = fs::write(util::pause_file(), serde_json::to_string(&payload).unwrap_or_default());
}

pub fn remove_pause() {
    let _ = fs::remove_file(util::pause_file());
}

pub fn is_public_ip(ip: IpAddr) -> bool {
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

pub fn parse_ipv6_groups(addr: &str) -> Option<[u16; 8]> {
    let clean = addr.trim().split('%').next().unwrap_or("").trim();
    if clean.is_empty() {
        return None;
    }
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
        if idx >= 8 {
            return None;
        }
        groups[idx] = u16::from_str_radix(part, 16).ok()?;
        idx += 1;
    }
    if clean.contains("::") {
        idx += 8 - total;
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
    if !clean.contains("::") && total != 8 {
        return None;
    }
    Some(groups)
}

pub fn normalize_prefix(addr: &str) -> Option<[u16; 4]> {
    let groups = parse_ipv6_groups(addr)?;
    Some([groups[0], groups[1], groups[2], groups[3]])
}

pub fn prefix_string(groups: &[u16; 4]) -> String {
    groups
        .iter()
        .map(|g| format!("{:04x}", g))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn ipv6_prefix(addr: &str) -> Option<String> {
    normalize_prefix(addr).map(|g| prefix_string(&g))
}

fn valid_public_ip(text: &str) -> String {
    let cand = text.trim().split('%').next().unwrap_or("").trim();
    if cand.is_empty()
        || cand.len() > 64
        || cand.contains(' ')
        || cand.contains('<')
        || cand.contains('>')
        || cand.contains('"')
        || cand.contains('\'')
    {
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

fn curl_egress(
    curl: &str,
    proxy: &str,
    ip_version: Option<bool>,
    timeout: f64,
    insecure: bool,
) -> String {
    for endpoint in ENDPOINTS {
        let mut args: Vec<String> = vec![
            "-sS".to_string(),
            "--connect-timeout".to_string(),
            "2".to_string(),
            "--max-time".to_string(),
            ((timeout as i64).max(2)).to_string(),
        ];
        if let Some(ipv6) = ip_version {
            args.push(if ipv6 { "-6".to_string() } else { "-4".to_string() });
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
        let (code, stdout, _) = util::run_cmd(curl, &arg_refs);
        if code == 0 || !stdout.is_empty() {
            let found = parse_egress_body(&stdout);
            if !found.is_empty() {
                return found;
            }
        }
    }
    String::new()
}

fn scope_proxy(scope: &str) -> (&'static str, bool) {
    if scope == "isolated" {
        ("socks5h://127.0.0.1:40000", true)
    } else {
        ("", false)
    }
}

pub fn get_public_v6(scope: &str) -> String {
    let curl = match find_curl() {
        Some(c) => c,
        None => return String::new(),
    };
    let (proxy, insecure) = scope_proxy(scope);
    let found = curl_egress(&curl, proxy, if proxy.is_empty() { Some(true) } else { None }, 4.0, insecure);
    if found.contains(':') {
        return found;
    }
    if proxy.is_empty() {
        let fallback = curl_egress(&curl, "", None, 4.0, false);
        if fallback.contains(':') {
            return fallback;
        }
    }
    String::new()
}

pub fn get_public_v4(scope: &str) -> String {
    let curl = match find_curl() {
        Some(c) => c,
        None => return String::new(),
    };
    let (proxy, insecure) = scope_proxy(scope);
    let found = curl_egress(&curl, proxy, if proxy.is_empty() { Some(false) } else { None }, 4.0, insecure);
    if !found.is_empty() && !found.contains(':') {
        return found;
    }
    String::new()
}

fn prefix_avoided(cand: &str, avoid: &[String]) -> bool {
    let cand_pref = ipv6_prefix(cand);
    for item in avoid {
        let item = item.trim();
        if item.is_empty() {
            continue;
        }
        if let Some(item_pref) = ipv6_prefix(item) {
            if let Some(ref cp) = cand_pref {
                if cp == &item_pref {
                    return true;
                }
                continue;
            }
        }
        if cand.to_lowercase().starts_with(&item.to_lowercase()) {
            return true;
        }
    }
    false
}

pub fn wait_new_prefix(warp_bin: &str, scope: &str, avoid: &[String], tries: usize) -> Option<String> {
    for _ in 0..tries {
        util::sleep_ms(500);
        if !warp_status_connected(warp_bin) {
            continue;
        }
        let cand = get_public_v6(scope);
        if cand.is_empty() {
            continue;
        }
        if !prefix_avoided(&cand, avoid) {
            return Some(cand);
        }
    }
    None
}

pub fn ensure_connected(warp_bin: &str) -> bool {
    if warp_status_connected(warp_bin) {
        return true;
    }
    let _ = warp_run(warp_bin, &["connect"]);
    for _ in 0..15 {
        util::sleep_ms(400);
        if warp_status_connected(warp_bin) {
            return true;
        }
    }
    false
}

pub fn hop_once(warp_bin: &str, scope: &str, avoid_raw: &[String], previous: &str) -> Option<String> {
    let mut avoid = read_guard_blacklist();
    avoid.extend(avoid_raw.iter().cloned());
    if !previous.is_empty() {
        avoid.push(previous.to_string());
        if let Some(pref) = ipv6_prefix(previous) {
            avoid.push(pref);
        }
    }
    let scope = if scope.is_empty() {
        read_scope(warp_bin)
    } else {
        scope.to_string()
    };
    ensure_warp_mode(warp_bin, &scope);
    ensure_protocol(warp_bin);
    if !ensure_connected(warp_bin) {
        return None;
    }
    util::trace(&format!("hop: start (old={} avoid={})", previous, avoid.join(",")));

    for rot in 1..=3 {
        util::trace(&format!("hop: rotate attempt {}", rot));
        let _ = warp_run(warp_bin, &["tunnel", "rotate-keys"]);
        let _ = warp_run(warp_bin, &["disconnect"]);
        util::sleep_ms(500);
        let _ = warp_run(warp_bin, &["connect"]);
        if let Some(cand) = wait_new_prefix(warp_bin, &scope, &avoid, 12) {
            util::trace(&format!("hop: new prefix from rotate-keys: {}", cand));
            return Some(cand);
        }
        util::trace(&format!("hop: rotate attempt {} did not yield a new prefix", rot));
        if !warp_status_connected(warp_bin) && repair_registration(warp_bin, 4) {
            let _ = warp_run(warp_bin, &["connect"]);
        }
    }

    util::trace("hop: full registration reset");
    let _ = warp_run(warp_bin, &["disconnect"]);
    let _ = warp_run(warp_bin, &["registration", "delete"]);
    for _ in 0..20 {
        if !registration_healthy(warp_bin) {
            break;
        }
        util::sleep_ms(300);
    }
    if repair_registration(warp_bin, 4) {
        ensure_warp_mode(warp_bin, &scope);
        let _ = warp_run(warp_bin, &["connect"]);
        if let Some(cand) = wait_new_prefix(warp_bin, &scope, &avoid, 16) {
            util::trace(&format!("hop: new prefix from registration reset: {}", cand));
            return Some(cand);
        }
    }
    util::trace("hop: failed to obtain a new prefix");
    None
}
