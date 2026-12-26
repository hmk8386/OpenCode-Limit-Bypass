use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CREATE_NO_WINDOW: u32 = 0x08000000;
pub const CREATE_NEW_CONSOLE: u32 = 0x00000010;

pub fn now_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

#[cfg(windows)]
pub fn local_hms() -> String {
    #[repr(C)]
    struct WinSystemTime {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut WinSystemTime);
    }
    let mut st = WinSystemTime {
        w_year: 0,
        w_month: 0,
        w_day_of_week: 0,
        w_day: 0,
        w_hour: 0,
        w_minute: 0,
        w_second: 0,
        w_milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!("{:02}:{:02}:{:02}", st.w_hour, st.w_minute, st.w_second)
}

#[cfg(not(windows))]
pub fn local_hms() -> String {
    let secs = now_unix() as u64 % 86400;
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

pub fn dirs_home() -> PathBuf {
    if let Ok(v) = env::var("HOME") {
        return PathBuf::from(v);
    }
    if let Ok(v) = env::var("USERPROFILE") {
        return PathBuf::from(v);
    }
    PathBuf::from(".")
}

pub fn data_root() -> PathBuf {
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

pub fn state_root() -> PathBuf {
    if let Ok(v) = env::var("XDG_STATE_HOME") {
        return PathBuf::from(v);
    }
    if cfg!(windows) {
        return data_root();
    }
    dirs_home().join(".local").join("state")
}

pub fn config_root() -> PathBuf {
    if let Ok(v) = env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(v);
    }
    if cfg!(windows) {
        return env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| dirs_home().join("AppData").join("Roaming"));
    }
    dirs_home().join(".config")
}

pub fn dest_dir() -> PathBuf {
    data_root().join(crate::BRAND)
}

pub fn scripts_dir() -> PathBuf {
    dest_dir().join("scripts")
}

pub fn bin_dir() -> PathBuf {
    dest_dir().join("bin")
}

pub fn guard_dir() -> PathBuf {
    dest_dir().join("guard")
}

pub fn lane_dir() -> PathBuf {
    dest_dir().join("lane")
}

pub fn guard_state_file() -> PathBuf {
    guard_dir().join("state.json")
}

pub fn pause_file() -> PathBuf {
    dest_dir().join("keeper.pause")
}

pub fn egress_config_file() -> PathBuf {
    lane_dir().join("egress_mode.json")
}

pub fn opencode_client_file() -> PathBuf {
    dest_dir().join("opencode_client.json")
}

pub fn original_session_file() -> PathBuf {
    dest_dir().join("original_session.json")
}

pub fn trace_file() -> PathBuf {
    dest_dir().join("last_run.log")
}

pub fn ensure_dirs() {
    for dir in [dest_dir(), scripts_dir(), bin_dir(), guard_dir(), lane_dir()] {
        let _ = fs::create_dir_all(dir);
    }
}

pub fn reset_trace() {
    ensure_dirs();
    let _ = fs::write(trace_file(), "");
}

pub fn trace(msg: &str) {
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(trace_file())
        .and_then(|mut file| writeln!(file, "{} {}", local_hms(), msg));
}

pub fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

pub fn run_cmd(program: &str, args: &[&str]) -> (i32, String, String) {
    run_cmd_ex(program, args, &[], &[], false, None)
}

pub fn run_cmd_ex(
    program: &str,
    args: &[&str],
    env_vars: &[(&str, &str)],
    env_remove: &[&str],
    new_console: bool,
    cwd: Option<&Path>,
) -> (i32, String, String) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (key, value) in env_vars {
        cmd.env(key, value);
    }
    for key in env_remove {
        cmd.env_remove(key);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        let mut flags = CREATE_NO_WINDOW;
        if new_console {
            flags = CREATE_NEW_CONSOLE;
        }
        cmd.creation_flags(flags);
    }
    #[cfg(not(windows))]
    let _ = new_console;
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

pub fn spawn_cmd(
    program: &str,
    args: &[&str],
    env_vars: &[(&str, &str)],
    env_remove: &[&str],
    cwd: Option<&Path>,
    new_console: bool,
) -> io::Result<Child> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (key, value) in env_vars {
        cmd.env(key, value);
    }
    for key in env_remove {
        cmd.env_remove(key);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        let mut flags = CREATE_NO_WINDOW;
        if new_console {
            flags = CREATE_NEW_CONSOLE;
        }
        cmd.creation_flags(flags);
    }
    #[cfg(not(windows))]
    let _ = new_console;
    cmd.spawn()
}

pub fn spawn_cmd_files(
    program: &str,
    args: &[&str],
    env_vars: &[(&str, &str)],
    env_remove: &[&str],
    cwd: Option<&Path>,
    stdout: File,
    stderr: File,
) -> io::Result<Child> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (key, value) in env_vars {
        cmd.env(key, value);
    }
    for key in env_remove {
        cmd.env_remove(key);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdout(Stdio::from(stdout)).stderr(Stdio::from(stderr));
    cmd.spawn()
}

pub fn run_powershell(script: &str, env_vars: &[(&str, &str)]) -> (i32, String, String) {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-Command", "-"]);
    for (key, value) in env_vars {
        cmd.env(key, value);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return (-1, String::new(), e.to_string()),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(script.as_bytes());
    }
    match child.wait_with_output() {
        Ok(output) => (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).to_string(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        ),
        Err(e) => (-1, String::new(), e.to_string()),
    }
}

pub fn env_bool(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(raw) => match raw.trim().to_lowercase().as_str() {
            "0" | "false" | "no" | "off" => false,
            "1" | "true" | "yes" | "on" => true,
            _ => default,
        },
        Err(_) => default,
    }
}

pub fn env_usize(name: &str, default: usize) -> usize {
    match env::var(name) {
        Ok(raw) => {
            let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
            digits.parse::<usize>().unwrap_or(default)
        }
        Err(_) => default,
    }
}

pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

pub fn compact(text: &str, limit: usize) -> String {
    let collapsed: String = strip_ansi(text).split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= limit {
        collapsed
    } else {
        collapsed.chars().take(limit).collect()
    }
}

pub fn limit_key_matches(key: &str) -> bool {
    let compact_key: String = key
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    [
        "ratelimit",
        "upsell",
        "quota",
        "freelimit",
        "usagelimit",
        "lockout",
        "exceeded",
    ]
    .iter()
    .any(|token| compact_key.contains(token))
}

pub fn fail_line(text: &str) -> String {
    for line in strip_ansi(text).lines() {
        let low = line.to_lowercase();
        let compact_line: String = low.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let retry_limit = low.contains("retrying in ")
            && low
                .split("retrying in ")
                .nth(1)
                .and_then(|rest| rest.chars().next())
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false);
        let has_attempt = low.contains("attempt #");
        let matched = compact_line.contains("freeusageexceeded")
            || compact_line.contains("freeusagelimit")
            || compact_line.contains("freeusagereached")
            || compact_line.contains("subscribetoopencodego")
            || compact_line.contains("subscribetogo")
            || compact_line.contains("ratelimit")
            || compact_line.contains("usagelimitreached")
            || compact_line.contains("toomanyrequests")
            || compact_line.contains("airetryerror")
            || retry_limit
            || has_attempt;
        if matched {
            let mut cleaned = line.trim();
            loop {
                let first = cleaned.split_whitespace().next().unwrap_or("");
                if first.starts_with("timestamp=")
                    || first.starts_with("level=")
                    || first.starts_with("run=")
                {
                    if let Some(rest) = cleaned.strip_prefix(first) {
                        cleaned = rest.trim_start();
                        continue;
                    }
                }
                break;
            }
            return compact(cleaned, 160);
        }
    }
    String::new()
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

pub fn find_newest_named_file(root: &Path, file_name: &str, max_depth: usize) -> Option<String> {
    if !root.is_dir() {
        return None;
    }
    let mut best = None;
    collect_newest_named_file(root, file_name, 0, max_depth, &mut best);
    best.map(|(_, path)| path.to_string_lossy().to_string())
}

pub fn stdin_is_terminal() -> bool {
    io::stdin().is_terminal()
}

pub fn unique_temp_dir(prefix: &str) -> PathBuf {
    let base = env::temp_dir();
    let pid = std::process::id();
    let nanos = now_unix() as u128;
    let dir = base.join(format!("{}.{}.{}", prefix, pid, nanos));
    let _ = fs::create_dir_all(&dir);
    dir
}
