use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::util;
use crate::warp;

#[derive(Clone, Default)]
pub struct DetectedClient {
    pub mode: String,
    pub pids: Vec<u32>,
    pub desktop_path: Option<String>,
    pub cli_path: Option<String>,
    pub desktop_running: bool,
    pub cli_running: bool,
}

pub struct ProbeResult {
    pub status: String,
    pub detail: String,
}

#[derive(Clone, Default)]
pub struct RememberedSession {
    pub id: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq)]
enum DbSchema {
    Legacy,
    V2,
}

struct OpenDb {
    conn: Connection,
    schema: DbSchema,
}

impl OpenDb {
    fn session_table(&self) -> &'static str {
        match self.schema {
            DbSchema::Legacy => "session",
            DbSchema::V2 => "session_v2",
        }
    }

    fn message_table(&self) -> &'static str {
        match self.schema {
            DbSchema::Legacy => "message",
            DbSchema::V2 => "session_message",
        }
    }

    fn part_table(&self) -> &'static str {
        match self.schema {
            DbSchema::Legacy => "part",
            DbSchema::V2 => "session_part",
        }
    }
}

pub fn classify_opencode_process(name: &str, exe_path: &str, command_line: &str) -> Option<&'static str> {
    let file_name = if exe_path.trim().is_empty() {
        name.to_string()
    } else {
        Path::new(exe_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| name.to_string())
    };
    let lower_name = file_name.to_lowercase();
    if lower_name.starts_with("opencode-pty") {
        return None;
    }
    if command_line.to_lowercase().contains("opc-bypass probe") {
        return None;
    }
    if lower_name == "opencode-desktop.exe" {
        return Some("desktop");
    }
    if lower_name == "opencode-cli.exe" {
        return Some("cli");
    }
    let lower_path = exe_path.to_lowercase().replace('/', "\\");
    if lower_path.contains("ai.opencode.desktop") && lower_name != "opencode-cli.exe" {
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
    if lower_name == "opencode.exe" || lower_name == "opencode.cmd" {
        return Some("cli");
    }
    None
}

fn process_infos() -> Vec<(u32, String, String, String)> {
    let script = "Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'opencode-desktop.exe' -or $_.Name -eq 'opencode-cli.exe' -or $_.Name -eq 'opencode.exe' -or $_.Name -eq 'opencode.cmd' } | Select-Object ProcessId, Name, ExecutablePath, CommandLine | ConvertTo-Json -Compress";
    let (code, stdout, _) = util::run_cmd(
        "powershell.exe",
        &["-NoProfile", "-Command", script],
    );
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
        let pid = item.get("ProcessId").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if pid == 0 || pid == std::process::id() {
            continue;
        }
        let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let exe_path = item
            .get("ExecutablePath")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let command_line = item
            .get("CommandLine")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !name.is_empty() {
            infos.push((pid, name, exe_path, command_line));
        }
    }
    infos
}

pub fn tasklist_process_names() -> Vec<String> {
    let (_, out, _) = util::run_cmd("tasklist", &["/FO", "CSV", "/NH"]);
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

pub fn parse_tasklist_csv_has_pid(output: &str, pid: u32) -> bool {
    let target = pid.to_string();
    output.lines().any(|line| {
        let mut fields = line.trim().split(',');
        let _image = fields.next();
        match fields.next() {
            Some(pid_field) => pid_field.trim().trim_matches('"') == target,
            None => false,
        }
    })
}

#[cfg(windows)]
fn is_pid_running(pid: u32) -> bool {
    use std::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_ACCESS_DENIED: u32 = 5;

    extern "system" {
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut c_void;
        fn GetExitCodeProcess(process: *mut c_void, exit_code: *mut u32) -> i32;
        fn CloseHandle(object: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    if pid == 0 {
        return false;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code);
        CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
fn is_pid_running(pid: u32) -> bool {
    let filter = format!("PID eq {}", pid);
    let (_, out, _) = util::run_cmd("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"]);
    parse_tasklist_csv_has_pid(&out, pid)
}

pub fn detect_opencode_client() -> DetectedClient {
    let mut state = DetectedClient::default();
    let infos = process_infos();
    if infos.is_empty() {
        let names = tasklist_process_names();
        state.desktop_running = names
            .iter()
            .any(|n| n.eq_ignore_ascii_case("opencode-desktop.exe"));
        state.cli_running = names
            .iter()
            .any(|n| n.eq_ignore_ascii_case("opencode-cli.exe") || n.eq_ignore_ascii_case("opencode.exe"));
        state.mode = decide_opencode_client_mode(state.desktop_running, state.cli_running).to_string();
        return state;
    }
    for (pid, name, exe_path, command_line) in infos {
        match classify_opencode_process(&name, &exe_path, &command_line) {
            Some("desktop") => {
                state.desktop_running = true;
                state.pids.push(pid);
                if state.desktop_path.is_none()
                    && !exe_path.is_empty()
                    && Path::new(&exe_path).is_file()
                {
                    state.desktop_path = Some(exe_path);
                }
            }
            Some("cli") => {
                state.cli_running = true;
                state.pids.push(pid);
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
    state.mode = decide_opencode_client_mode(state.desktop_running, state.cli_running).to_string();
    state
}

pub fn decide_opencode_client_mode(desktop_running: bool, cli_running: bool) -> &'static str {
    if desktop_running {
        "desktop"
    } else if cli_running {
        "cli"
    } else {
        "none"
    }
}

pub fn save_opencode_client(client: &DetectedClient) {
    util::ensure_dirs();
    let payload = serde_json::json!({
        "mode": client.mode,
        "executable": resolve_opencode_executable(&client.mode, client),
        "desktop_running": client.desktop_running,
        "cli_running": client.cli_running,
        "pids": client.pids,
        "updated_at": util::now_unix()
    });
    let _ = fs::write(
        util::opencode_client_file(),
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    );
}

fn saved_opencode_executable(mode: &str) -> Option<String> {
    let text = fs::read_to_string(util::opencode_client_file()).ok()?;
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

pub fn find_desktop_exe() -> Option<String> {
    let local = util::data_root();
    let candidates = [
        local.join("Programs").join("ai.opencode.desktop").join("opencode-desktop.exe"),
        local.join("Programs").join("OpenCode").join("opencode-desktop.exe"),
        local.join("OpenCode").join("opencode-desktop.exe"),
        PathBuf::from(r"C:\Program Files\OpenCode\opencode-desktop.exe"),
        PathBuf::from(r"C:\Program Files\ai.opencode.desktop\opencode-desktop.exe"),
    ];
    for candidate in candidates {
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    warp::find_on_path("opencode-desktop.exe")
}

pub fn find_cli_exe() -> Option<String> {
    if let Ok(v) = std::env::var("OUC_OPENCODE_BIN") {
        let v = v.trim().to_string();
        if !v.is_empty() && Path::new(&v).is_file() {
            return Some(v);
        }
    }
    let appdata = util::config_root();
    let desktop_cli_root = appdata.join("ai.opencode.desktop").join("cli");
    if let Some(found) = util::find_newest_named_file(&desktop_cli_root, "opencode-cli.exe", 4) {
        return Some(found);
    }
    let local = util::data_root();
    let home = util::dirs_home();
    let candidates = [
        local.join("Programs").join("ai.opencode.desktop").join("resources").join("opencode-cli.exe"),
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
    warp::find_on_path("opencode.exe")
        .or_else(|| warp::find_on_path("opencode.cmd"))
        .or_else(|| warp::find_on_path("opencode-cli.exe"))
        .or_else(|| warp::find_on_path("opencode"))
}

pub fn resolve_opencode_executable(mode: &str, client: &DetectedClient) -> Option<String> {
    match mode {
        "desktop" => client
            .desktop_path
            .clone()
            .filter(|p| Path::new(p.as_str()).is_file())
            .or_else(find_desktop_exe)
            .or_else(|| saved_opencode_executable("desktop")),
        "cli" => client
            .cli_path
            .clone()
            .filter(|p| Path::new(p.as_str()).is_file())
            .or_else(find_cli_exe)
            .or_else(|| saved_opencode_executable("cli")),
        _ => None,
    }
}

pub fn kill_opencode_processes(client: &DetectedClient) {
    if client.pids.is_empty() {
        util::trace("kill: no pids captured; using image-name taskkill /F");
        for name in ["opencode-desktop.exe", "opencode-cli.exe", "opencode.exe"] {
            let _ = util::run_cmd("taskkill", &["/F", "/T", "/IM", name]);
        }
        util::sleep_ms(150);
        return;
    }

    let alive: Vec<u32> = client.pids.iter().copied().filter(|pid| is_pid_running(*pid)).collect();
    if alive.is_empty() {
        util::trace(&format!("kill: pids {} already exited", format_pids(&client.pids)));
        return;
    }

    util::trace(&format!("kill: sending TERM to pids {}", format_pids(&alive)));
    let mut graceful_sent = false;
    for pid in &alive {
        let pid_s = pid.to_string();
        let (code, _, _) = util::run_cmd("taskkill", &["/PID", &pid_s, "/T"]);
        if code == 0 {
            graceful_sent = true;
        }
    }

    let mut remain = if graceful_sent {
        wait_pids_gone(&alive, 10, 100)
    } else {
        alive.iter().any(|pid| is_pid_running(*pid))
    };
    util::trace(&format!(
        "kill: TERM wait finished (graceful_sent={}, remain={})",
        graceful_sent, remain
    ));

    if remain {
        for pid in &alive {
            if is_pid_running(*pid) {
                let pid_s = pid.to_string();
                let _ = util::run_cmd("taskkill", &["/F", "/PID", &pid_s, "/T"]);
            }
        }
        remain = wait_pids_gone(&alive, 15, 100);
        util::trace(&format!("kill: KILL wait finished (remain={})", remain));
    }
    util::sleep_ms(150);
}

fn wait_pids_gone(pids: &[u32], tries: usize, delay_ms: u64) -> bool {
    for _ in 0..tries {
        if pids.iter().all(|pid| !is_pid_running(*pid)) {
            return false;
        }
        util::sleep_ms(delay_ms);
    }
    pids.iter().any(|pid| is_pid_running(*pid))
}

fn format_pids(pids: &[u32]) -> String {
    pids.iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

fn kv_paths() -> Vec<PathBuf> {
    let home = util::dirs_home();
    dedup_paths(vec![
        util::state_root().join("opencode").join("kv.json"),
        util::data_root().join("opencode").join("kv.json"),
        home.join(".local").join("state").join("opencode").join("kv.json"),
        util::config_root().join("opencode").join("kv.json"),
    ])
}

fn drafts_db_paths() -> Vec<PathBuf> {
    let home = util::dirs_home();
    dedup_paths(vec![
        util::config_root().join("ai.opencode.desktop").join("drafts.sqlite"),
        home.join(".config").join("ai.opencode.desktop").join("drafts.sqlite"),
        util::data_root().join("opencode").join("drafts.sqlite"),
        home.join(".local").join("share").join("opencode").join("drafts.sqlite"),
    ])
}

fn clear_kv_file(path: &Path) -> usize {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return 0,
    };
    let mut data: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return 0,
    };
    let map = match data.as_object_mut() {
        Some(m) => m,
        None => return 0,
    };
    let keys: Vec<String> = map
        .keys()
        .filter(|k| util::limit_key_matches(k))
        .cloned()
        .collect();
    if keys.is_empty() {
        return 0;
    }
    for key in &keys {
        map.remove(key);
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    if serde_json::to_writer(
        match File::create(&tmp) {
            Ok(f) => f,
            Err(_) => return 0,
        },
        &data,
    )
    .is_err()
    {
        let _ = fs::remove_file(&tmp);
        return 0;
    }
    if fs::remove_file(path).is_err() {
        let _ = fs::remove_file(&tmp);
        return 0;
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return 0;
    }
    keys.len()
}

fn kv_table_keys(path: &Path) -> Vec<String> {
    let conn = match Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    ) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    db_retry(|| {
        let mut stmt = conn.prepare("SELECT key FROM kv")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()
    })
    .unwrap_or_default()
}

fn clear_kv_table(path: &Path) -> usize {
    let conn = match Connection::open(path) {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let _ = conn.execute("PRAGMA busy_timeout=5000", []);
    let keys = match db_retry(|| {
        let mut stmt = conn.prepare("SELECT key FROM kv")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()
    }) {
        Some(keys) => keys,
        None => return 0,
    };
    let mut deleted = 0usize;
    for key in keys {
        if util::limit_key_matches(&key) {
            if conn
                .execute("DELETE FROM kv WHERE key = ?", [&key])
                .unwrap_or(0)
                > 0
            {
                deleted += 1;
            }
        }
    }
    deleted
}

pub fn clear_client_state() -> usize {
    let mut total = 0usize;
    for path in kv_paths() {
        if !path.is_file() {
            continue;
        }
        let n = clear_kv_file(&path);
        if n > 0 {
            println!("Cleared {} OpenCode free-limit row(s) from {}.", n, path.display());
            total += n;
        }
    }
    for path in opencode_db_paths() {
        if !path.is_file() {
            continue;
        }
        let n = clear_kv_table(&path);
        if n > 0 {
            println!("Cleared {} OpenCode free-limit row(s) from {}.", n, path.display());
            total += n;
        }
    }
    for db_path in drafts_db_paths() {
        if !db_path.is_file() {
            continue;
        }
        if let Ok(conn) = Connection::open(&db_path) {
            let _ = conn.execute("PRAGMA busy_timeout=5000", []);
            let res = conn.execute(
                "DELETE FROM state WHERE key IN ('free-limit','go-upsell','free_usage_limit','usage_limit','quota_exceeded')",
                [],
            );
            if let Ok(n) = res {
                if n > 0 {
                    println!("Cleared {} OpenCode free-limit row(s) from {}.", n, db_path.display());
                    total += n;
                }
            }
        }
    }
    util::trace(&format!("clear: removed {} marker(s)", total));
    total
}

pub fn kv_limit_keys() -> Vec<String> {
    let mut hits = Vec::new();
    for path in kv_paths() {
        if !path.is_file() {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(data) = serde_json::from_str::<Value>(&text) {
                if let Some(map) = data.as_object() {
                    for key in map.keys() {
                        if util::limit_key_matches(key) && !hits.contains(key) {
                            hits.push(key.clone());
                        }
                    }
                }
            }
        }
    }
    for path in opencode_db_paths() {
        if !path.is_file() {
            continue;
        }
        for key in kv_table_keys(&path) {
            if util::limit_key_matches(&key) && !hits.contains(&key) {
                hits.push(key);
            }
        }
    }
    hits
}

pub fn opencode_db_paths() -> Vec<PathBuf> {
    let home = util::dirs_home();
    dedup_paths(vec![
        util::data_root().join("opencode").join("opencode.db"),
        home.join(".local").join("share").join("opencode").join("opencode.db"),
        if let Ok(v) = std::env::var("XDG_DATA_HOME") {
            PathBuf::from(v).join("opencode").join("opencode.db")
        } else {
            util::data_root().join("opencode").join("opencode.db")
        },
        util::config_root().join("opencode").join("opencode.db"),
    ])
}

fn open_readonly_db(path: &Path) -> Option<Connection> {
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()?;
    let _ = conn.execute("PRAGMA busy_timeout=2000", []);
    Some(conn)
}

fn find_opencode_db() -> Option<OpenDb> {
    for path in opencode_db_paths() {
        let conn = match open_readonly_db(&path) {
            Some(c) => c,
            None => continue,
        };
        let tables = db_retry(|| {
            let mut stmt = conn.prepare(
                "SELECT name FROM sqlite_master WHERE type='table' AND name IN ('session','session_v2')",
            )?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .unwrap_or_default();
        if tables.iter().any(|t| t == "session_v2") {
            return Some(OpenDb { conn, schema: DbSchema::V2 });
        }
        if tables.iter().any(|t| t == "session") {
            return Some(OpenDb { conn, schema: DbSchema::Legacy });
        }
    }
    None
}

fn db_retry<T, F>(mut action: F) -> Option<T>
where
    F: FnMut() -> Result<T, rusqlite::Error>,
{
    for attempt in 0..3 {
        match action() {
            Ok(value) => return Some(value),
            Err(e) => {
                let low = e.to_string().to_lowercase();
                if (low.contains("locked") || low.contains("busy")) && attempt < 2 {
                    util::sleep_ms(100);
                    continue;
                }
                return None;
            }
        }
    }
    None
}

fn query_session(conn: &Connection, sql: &str) -> Option<Vec<(String, String)>> {
    db_retry(|| {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()
    })
}

fn query_messages(
    conn: &Connection,
    schema: DbSchema,
    since_ms: i64,
) -> Option<Vec<(String, String, String, String)>> {
    let sql = match schema {
        DbSchema::Legacy => "SELECT id, session_id, data, '' FROM message WHERE time_created > ? ORDER BY time_created",
        DbSchema::V2 => "SELECT id, session_id, data, type FROM session_message WHERE time_created > ? ORDER BY time_created",
    };
    db_retry(|| {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([since_ms], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()
    })
}

fn query_part_texts(conn: &Connection, part_table: &str, message_id: &str) -> Option<Vec<String>> {
    let sql = format!("SELECT data FROM {} WHERE message_id = ?", part_table);
    db_retry(|| {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([message_id], |row| {
            Ok(row.get::<_, Option<String>>(0)?.unwrap_or_default())
        })?;
        rows.collect::<Result<Vec<_>, _>>()
    })
}

fn query_max_message_time(conn: &Connection, message_table: &str) -> Option<i64> {
    let sql = format!(
        "SELECT COALESCE(MAX(time_created), 0) FROM {}",
        message_table
    );
    db_retry(|| {
        let mut stmt = conn.prepare(&sql)?;
        stmt.query_row([], |row| row.get::<_, i64>(0))
    })
}

pub fn remember_original_session() -> RememberedSession {
    let mut result = RememberedSession::default();
    let db = match find_opencode_db() {
        Some(found) => found,
        None => {
            result.detail = "no OpenCode session database found".to_string();
            util::trace(&format!("remember: status=error detail={}", result.detail));
            return result;
        }
    };
    let table = db.session_table();
    let with_parent = format!(
        "SELECT id, title FROM {} WHERE parent_id IS NULL ORDER BY time_updated DESC LIMIT 1",
        table
    );
    let without_parent = format!(
        "SELECT id, title FROM {} ORDER BY time_updated DESC LIMIT 1",
        table
    );
    let rows = query_session(&db.conn, &with_parent)
        .or_else(|| query_session(&db.conn, &without_parent));
    let row = rows.and_then(|r| r.into_iter().next());
    match row {
        Some((id, title)) if !id.is_empty() => {
            result.id = id;
            result.title = if title.is_empty() {
                result.id.clone()
            } else {
                title
            };
            result.detail = format!("{} (via latest_session)", result.title);
            util::ensure_dirs();
            let payload = serde_json::json!({
                "id": result.id,
                "title": result.title,
                "match": "latest_session",
                "updated_at": util::now_unix()
            });
            let _ = fs::write(
                util::original_session_file(),
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            );
            util::trace(&format!(
                "remember: ok id={} title={} detail={}",
                result.id, result.title, result.detail
            ));
        }
        _ => {
            result.detail = "no OpenCode session found in database".to_string();
            util::trace(&format!("remember: status=error detail={}", result.detail));
        }
    }
    result
}

fn is_batch_exe(exe: &str) -> bool {
    let low = exe.to_lowercase();
    low.ends_with(".cmd") || low.ends_with(".bat")
}

fn launch_env(force_ipv6: bool) -> (Vec<(&'static str, &'static str)>, Vec<&'static str>) {
    if force_ipv6 {
        (
            vec![("BUN_FEATURE_FLAG_DISABLE_IPV4", "1")],
            vec!["BUN_FEATURE_FLAG_DISABLE_IPV6"],
        )
    } else {
        (Vec::new(), Vec::new())
    }
}

pub fn reopen_opencode_client(
    mode: &str,
    exe: &str,
    args: &[&str],
    force_ipv6: bool,
) -> Option<u32> {
    let (env_vars, env_remove) = launch_env(force_ipv6);
    let cwd = std::env::current_dir().unwrap_or_else(|_| util::dirs_home());
    if mode == "desktop" {
        println!("Reopening OpenCode Desktop: {}", exe);
        return match util::spawn_cmd(exe, args, &env_vars, &env_remove, Some(&cwd), false) {
            Ok(child) => Some(child.id()),
            Err(e) => {
                eprintln!("Failed to reopen OpenCode Desktop: {}", e);
                None
            }
        };
    }
    if mode == "cli" {
        println!("Reopening OpenCode CLI: {}", exe);
        if is_batch_exe(exe) {
            let mut cmd_args: Vec<String> = vec![
                "/C".to_string(),
                "start".to_string(),
                String::new(),
                "/D".to_string(),
                cwd.to_string_lossy().to_string(),
                exe.to_string(),
            ];
            cmd_args.extend(args.iter().map(|a| a.to_string()));
            let refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
            return match util::spawn_cmd("cmd.exe", &refs, &env_vars, &env_remove, None, false) {
                Ok(child) => Some(child.id()),
                Err(e) => {
                    eprintln!("Failed to reopen OpenCode CLI: {}", e);
                    None
                }
            };
        }
        return match util::spawn_cmd(exe, args, &env_vars, &env_remove, Some(&cwd), true) {
            Ok(child) => Some(child.id()),
            Err(e) => {
                eprintln!("Failed to reopen OpenCode CLI: {}", e);
                None
            }
        };
    }
    None
}

pub fn open_client_log_offset() -> u64 {
    util::data_root()
        .join("opencode")
        .join("log")
        .join("opencode.log")
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0)
}

pub fn wait_for_cli_ready(log_offset: u64) -> bool {
    let log_path = util::data_root().join("opencode").join("log").join("opencode.log");
    let mut ready = false;
    for _ in 0..60 {
        let client = detect_opencode_client();
        if client.mode == "cli" && !client.pids.is_empty() {
            ready = true;
            break;
        }
        util::sleep_ms(150);
    }
    if !ready {
        return false;
    }
    let mut marker_seen = false;
    for _ in 0..100 {
        if let Ok(mut file) = File::open(&log_path) {
            let _ = file.seek(std::io::SeekFrom::Start(log_offset));
            let mut chunk = String::new();
            let _ = file.read_to_string(&mut chunk);
            if chunk.contains("message=\"booting location services\"") {
                marker_seen = true;
                break;
            }
        }
        util::sleep_ms(150);
    }
    if marker_seen {
        util::sleep_ms(1500);
        util::trace("reopen: TUI init marker seen; ready after settle");
    } else {
        util::sleep_ms(1000);
        util::trace("reopen: TUI init marker not seen; using fallback wait");
    }
    true
}

pub fn focus_and_paste(pid: Option<u32>, title_hint: &str, msg: &str) -> Result<(), String> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$oldClip = $null
try { $oldClip = Get-Clipboard -Raw -ErrorAction Stop } catch {}
try {
  Add-Type -AssemblyName System.Windows.Forms
  [System.Windows.Forms.Clipboard]::SetText($env:OUC_PASTE_MSG)
  $wshell = New-Object -ComObject WScript.Shell
  $targetPid = 0
  if ($env:OUC_TARGET_PID -match '^\d+$') { $targetPid = [int]$env:OUC_TARGET_PID }
  $candidates = @()
  if ($targetPid -gt 0) {
    $cur = $targetPid
    for ($i = 0; $i -lt 8 -and $cur -gt 0; $i++) {
      $procInfo = Get-CimInstance Win32_Process -Filter "ProcessId=$cur" -ErrorAction SilentlyContinue
      if (-not $procInfo) { break }
      $candidates += $cur
      $cur = [int]$procInfo.ParentProcessId
    }
  }
  $ok = $false
  foreach ($c in $candidates) {
    try { if ($wshell.AppActivate($c)) { $ok = $true; break } } catch {}
  }
  if (-not $ok -and $env:OUC_TARGET_TITLE -ne '') {
    try { $ok = $wshell.AppActivate($env:OUC_TARGET_TITLE) } catch {}
  }
  if (-not $ok) { Write-Output 'notfound'; exit 2 }
  Start-Sleep -Milliseconds 300
  $wshell.SendKeys('^v')
  Start-Sleep -Milliseconds 120
  $wshell.SendKeys('{ENTER}')
  Write-Output 'ok'
} finally {
  if ($null -ne $oldClip) {
    try { Set-Clipboard -Value $oldClip -ErrorAction SilentlyContinue } catch {}
  }
}
"#;
    let pid_s = pid.map(|p| p.to_string()).unwrap_or_default();
    let (code, stdout, stderr) = util::run_powershell(
        script,
        &[
            ("OUC_PASTE_MSG", msg),
            ("OUC_TARGET_PID", &pid_s),
            ("OUC_TARGET_TITLE", title_hint),
        ],
    );
    let out = stdout.trim();
    if code == 0 && out == "ok" {
        return Ok(());
    }
    if out == "notfound" {
        return Err("could not find the OpenCode terminal window".to_string());
    }
    let err = util::compact(&stderr, 200);
    Err(if err.is_empty() {
        "clipboard paste failed".to_string()
    } else {
        err
    })
}

fn normalize_message(text: &str) -> String {
    text.trim().to_lowercase()
}

fn text_matches(value: &Value, want: &str) -> bool {
    if let Some(text) = value.get("text").and_then(|v| v.as_str()) {
        if normalize_message(text) == want {
            return true;
        }
    }
    if let Some(text) = value
        .get("metadata")
        .and_then(|v| v.get("displayText"))
        .and_then(|v| v.as_str())
    {
        if normalize_message(text) == want {
            return true;
        }
    }
    false
}

fn message_recorded(db: &OpenDb, since_ms: i64, session_id: &str, msg: &str) -> bool {
    let want = normalize_message(msg);
    let msgs = match query_messages(&db.conn, db.schema, since_ms) {
        Some(rows) => rows,
        None => return false,
    };
    for (mid, sid, data, msg_type) in msgs {
        if !session_id.is_empty() && sid != session_id {
            continue;
        }
        let md: Value = match serde_json::from_str(&data) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let is_user = match db.schema {
            DbSchema::V2 => msg_type == "user",
            DbSchema::Legacy => md.get("role").and_then(|v| v.as_str()) == Some("user"),
        };
        if !is_user {
            continue;
        }
        if db.schema == DbSchema::V2 && text_matches(&md, &want) {
            return true;
        }
        let parts = match query_part_texts(&db.conn, db.part_table(), &mid) {
            Some(rows) => rows,
            None => continue,
        };
        for pdata in parts {
            if let Ok(pd) = serde_json::from_str::<Value>(&pdata) {
                if pd.get("type").and_then(|v| v.as_str()) == Some("text")
                    && text_matches(&pd, &want)
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn continue_tui_session(
    pid: Option<u32>,
    title_hint: &str,
    msg: &str,
    session_id: &str,
    timeout_s: u64,
) -> Result<(), String> {
    let db = match find_opencode_db() {
        Some(found) => found,
        None => return Err("no OpenCode session database found".to_string()),
    };
    let base = if session_id.is_empty() {
        0
    } else {
        query_max_message_time(&db.conn, db.message_table()).unwrap_or(0)
    };
    focus_and_paste(pid, title_hint, msg)?;
    let timeout_s = timeout_s.max(1);
    let deadline = Instant::now() + std::time::Duration::from_secs(timeout_s);
    while Instant::now() < deadline {
        if message_recorded(&db, base, session_id, msg) {
            util::trace(&format!("continue: message recorded in {}", session_id));
            return Ok(());
        }
        util::sleep_ms(200);
    }
    Err(format!(
        "message was not recorded in session {} after {}s (TUI may have been loading and dropped it)",
        session_id, timeout_s
    ))
}

pub fn probe_opencode_once(bin: &str, timeout_s: f64, msg: &str, force_v6: bool) -> ProbeResult {
    let mut result = ProbeResult {
        status: String::new(),
        detail: String::new(),
    };
    let (env_vars, env_remove) = launch_env(force_v6);
    let env_refs: Vec<(&str, &str)> = env_vars.iter().map(|(k, v)| (*k, *v)).collect();
    let remove_refs: Vec<&str> = env_remove.iter().copied().collect();
    let tmp = util::unique_temp_dir("opc-bypass-probe");
    let out_path = tmp.join("out");
    let err_path = tmp.join("err");
    let (program, args): (String, Vec<String>) = if is_batch_exe(bin) {
        let standalone = if force_v6 { " --standalone" } else { "" };
        (
            "cmd.exe".to_string(),
            vec![
                "/D".to_string(),
                "/S".to_string(),
                "/C".to_string(),
                format!(
                    "\"{}\" run \"{}\" --title \"opc-bypass probe\" --print-logs{}",
                    bin, msg, standalone
                ),
            ],
        )
    } else {
        let mut args = vec![
            "run".to_string(),
            msg.to_string(),
            "--title".to_string(),
            "opc-bypass probe".to_string(),
            "--print-logs".to_string(),
        ];
        if force_v6 {
            args.push("--standalone".to_string());
        }
        (bin.to_string(), args)
    };
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let mut child = match File::create(&out_path).and_then(|fo| {
        File::create(&err_path).map(|fe| (fo, fe))
    }) {
        Ok((fo, fe)) => {
            match util::spawn_cmd_files(
                &program,
                &arg_refs,
                &env_refs,
                &remove_refs,
                Some(&tmp),
                fo,
                fe,
            ) {
                Ok(child) => child,
                Err(e) => {
                    result.status = "error".to_string();
                    result.detail = format!("could not start opencode: {}", e);
                    let _ = fs::remove_dir_all(&tmp);
                    return result;
                }
            }
        }
        Err(e) => {
            result.status = "error".to_string();
            result.detail = format!("could not create probe output: {}", e);
            let _ = fs::remove_dir_all(&tmp);
            return result;
        }
    };
    let pid = child.id();
    let start = Instant::now();
    loop {
        let rc = child.try_wait().ok().flatten();
        let err_text = fs::read_to_string(&err_path).unwrap_or_default();
        let out_text = fs::read_to_string(&out_path).unwrap_or_default();
        if let Some(line) = nonzero_fail_line(&err_text).or_else(|| nonzero_fail_line(&out_text)) {
            result.status = "limit".to_string();
            result.detail = line;
            break;
        }
        if rc.is_some() {
            break;
        }
        if start.elapsed().as_secs_f64() >= timeout_s {
            result.status = "timeout".to_string();
            result.detail = format!("no reply within {}s", timeout_s as i64);
            break;
        }
        util::sleep_ms(100);
    }
    if child.try_wait().ok().flatten().is_none() {
        let pid_s = pid.to_string();
        let _ = util::run_cmd("taskkill", &["/F", "/T", "/PID", &pid_s]);
        let _ = child.wait();
    }
    let out_text = fs::read_to_string(&out_path).unwrap_or_default();
    let err_text = fs::read_to_string(&err_path).unwrap_or_default();
    if result.status.is_empty() {
        if let Some(line) = nonzero_fail_line(&err_text).or_else(|| nonzero_fail_line(&out_text)) {
            result.status = "limit".to_string();
            result.detail = line;
        } else {
            let ans = util::strip_ansi(&out_text).trim().to_string();
            let rc = child.try_wait().ok().flatten().map(|s| s.code()).flatten();
            match rc {
                Some(0) if !ans.is_empty() => {
                    result.status = "success".to_string();
                    result.detail = util::compact(&ans, 160);
                }
                Some(0) => {
                    result.status = "empty".to_string();
                    result.detail = "exit 0 but no reply text".to_string();
                }
                code => {
                    let clean_err = util::strip_ansi(&err_text);
                    let lines: Vec<&str> = clean_err
                        .lines()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty())
                        .collect();
                    result.status = "error".to_string();
                    result.detail = format!(
                        "exit {}: {}",
                        code.unwrap_or(-1),
                        lines.last().copied().unwrap_or("no output")
                    );
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn nonzero_fail_line(text: &str) -> Option<String> {
    let line = util::fail_line(text);
    if line.is_empty() {
        None
    } else {
        Some(line)
    }
}
