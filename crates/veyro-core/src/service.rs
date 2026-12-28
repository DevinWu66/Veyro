use crate::config::{build_sing_box_config, build_xray_config};
use crate::model::*;
use crate::parser::{export_uri, fingerprint, parse_shares};
use crate::store::Store;
use crate::system;
use chrono::Utc;
use parking_lot::{Mutex, RwLock};
use reqwest::blocking::Client;
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_LOGS: usize = 2000;

struct RunningCore {
    child: Child,
    pid: u32,
    started_at: Instant,
    engine: String,
    profile_id: String,
    profile_name: String,
}

struct FetchedSubscription {
    title: String,
    profiles: Vec<Profile>,
    userinfo: Option<SubscriptionUserInfo>,
}

pub struct VeyroService {
    pub store: Store,
    runtime_dir: PathBuf,
    db: RwLock<Database>,
    running: Mutex<Option<RunningCore>>,
    logs: Arc<Mutex<VecDeque<LogEntry>>>,
    traffic: Arc<Mutex<system::SystemTraffic>>,
    proxy_backup_path: PathBuf,
    last_exit_error: Mutex<Option<String>>,
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn resolve_runtime_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    if let Ok(dir) = std::env::var("VEYRO_RUNTIME_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut cursor = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..6 {
            if let Some(dir) = cursor.clone() {
                candidates.push(dir.join("runtime"));
                candidates.push(dir.join("resources").join("runtime"));
                cursor = dir.parent().map(|p| p.to_path_buf());
            } else {
                break;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("runtime"));
        candidates.push(cwd.join("src-tauri").join("resources").join("runtime"));
    }
    candidates
        .iter()
        .find(|p| p.join("bin").is_dir())
        .cloned()
        .unwrap_or_else(|| PathBuf::from("runtime"))
}

fn command_no_window(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn detect_binary(name: &str, exe: &Path) -> BinaryInfo {
    if !exe.exists() {
        return BinaryInfo {
            name: name.to_string(),
            path: exe.to_string_lossy().to_string(),
            version: "未找到内核文件".to_string(),
            available: false,
        };
    }
    let version = command_no_window(exe)
        .arg("version")
        .output()
        .ok()
        .map(|out| {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines().next().unwrap_or("未知版本").trim().to_string()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "版本未知".to_string());
    BinaryInfo {
        name: name.to_string(),
        path: exe.to_string_lossy().to_string(),
        version,
        available: true,
    }
}

pub fn detect_binaries(runtime_dir: &Path) -> RuntimeAvailability {
    let sing_box = runtime_dir.join("bin").join("sing_box").join("sing-box.exe");
    let xray = runtime_dir.join("bin").join("xray").join("xray.exe");
    RuntimeAvailability {
        sing_box: Some(detect_binary("sing-box", &sing_box)),
        xray: Some(detect_binary("xray", &xray)),
    }
}

fn clean_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(next) = chars.next() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn spawn_log_reader<R: Read + Send + 'static>(reader: R, source_name: &'static str, logs: Arc<Mutex<VecDeque<LogEntry>>>) {
    let _ = std::thread::Builder::new().name(format!("veyro-{source_name}")).spawn(move || {
        let reader = BufReader::new(reader);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let message = clean_ansi(&line);
            if message.is_empty() {
                continue;
            }
            let lower = message.to_ascii_lowercase();
            let level = if lower.contains("error") || lower.contains("failed") || lower.contains("fatal") || lower.contains("panic") {
                "error"
            } else if lower.contains("warn") {
                "warn"
            } else if lower.contains("debug") || lower.contains("trace") {
                "debug"
            } else {
                "info"
            };
            let entry = LogEntry {
                ts: now_ms(),
                level: level.to_string(),
                source: source_name.to_string(),
                message,
            };
            push_log_ring(&logs, entry);
        }
    });
}

fn push_log_ring(logs: &Arc<Mutex<VecDeque<LogEntry>>>, entry: LogEntry) {
    let mut guard = logs.lock();
    guard.push_back(entry);
    while guard.len() > MAX_LOGS {
        guard.pop_front();
    }
}

fn port_available(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn parse_header_title(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("profile-title")?.to_str().ok()?.trim();
    if let Some(encoded) = raw.strip_prefix("base64:") {
        return crate::parser::decode_b64_any(encoded).map(|b| String::from_utf8_lossy(&b).trim().to_string());
    }
    if raw.is_empty() { None } else { Some(raw.to_string()) }
}

fn http_client(timeout_secs: u64, proxy_port: Option<u16>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(8))
        .user_agent("Veyro/0.1 (v2rayN compatible)");
    if let Some(port) = proxy_port {
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).map_err(|e| format!("本地代理地址无效: {e}"))?;
        builder = builder.proxy(proxy);
    } else {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
}

fn parse_doh_ipv4(body: &str) -> Vec<IpAddr> {
    let Ok(value) = serde_json::from_str::<Value>(body) else { return Vec::new(); };
    let mut ips = Vec::new();
    if let Some(answers) = value.get("Answer").and_then(Value::as_array) {
        for answer in answers {
            if answer.get("type").and_then(Value::as_u64) != Some(1) {
                continue;
            }
            if let Some(text) = answer.get("data").and_then(Value::as_str) {
                if let Ok(ip) = text.trim().parse::<IpAddr>() {
                    if !ip.is_loopback() && !ip.is_unspecified() && !ips.contains(&ip) {
                        ips.push(ip);
                    }
                }
            }
        }
    }
    ips
}

/// Some ISPs return poisoned A records for proxy panel domains. If the system-resolved
/// address cannot be reached, ask a DNS-over-HTTPS JSON resolver for the genuine A set.
fn resolve_subscription_via_doh(host: &str) -> Vec<IpAddr> {
    let Ok(client) = Client::builder()
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3))
        .no_proxy()
        .user_agent("Veyro/0.1 subscription-resolver")
        .build()
    else {
        return Vec::new();
    };
    for endpoint in ["https://doh.pub/dns-query", "https://dns.alidns.com/resolve"] {
        let request_url = format!("{endpoint}?name={host}&type=A");
        let Ok(response) = client.get(&request_url).header("Accept", "application/dns-json").send() else { continue; };
        if !response.status().is_success() {
            continue;
        }
        let Ok(body) = response.text() else { continue; };
        let ips = parse_doh_ipv4(&body);
        if !ips.is_empty() {
            return ips;
        }
    }
    Vec::new()
}

fn subscription_pinned_candidates(host: &str, port: u16) -> Vec<IpAddr> {
    if host.parse::<IpAddr>().is_ok() || host.eq_ignore_ascii_case("localhost") {
        return Vec::new();
    }
    if let Ok(addrs) = (host, port).to_socket_addrs() {
        for addr in addrs {
            if TcpStream::connect_timeout(&addr, Duration::from_millis(1500)).is_ok() {
                // Normal system DNS already points at a reachable server; keep default routing.
                return Vec::new();
            }
        }
    }
    // DoH already supplied the genuine A records. Let the HTTP client attempt each candidate
    // directly; a separate TCP preflight adds latency and can behave differently on Windows.
    let _ = port;
    resolve_subscription_via_doh(host)
}

fn subscription_client(host: &str, port: u16, pinned: Option<IpAddr>, timeout_secs: u64, connect_secs: u64) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(connect_secs))
        .user_agent("v2rayN/7.10 Veyro/0.1");
    if let Some(ip) = pinned {
        builder = builder.resolve(host, SocketAddr::new(ip, port));
    }
    builder.build().map_err(|e| format!("初始化订阅客户端失败: {e}"))
}

struct EphemeralCore {
    child: Child,
    config_path: PathBuf,
    client_port: u16,
}

impl Drop for EphemeralCore {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.config_path);
    }
}

fn free_local_port() -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("申请本地测试端口失败: {e}"))?;
    listener.local_addr().map(|addr| addr.port()).map_err(|e| format!("读取本地测试端口失败: {e}"))
}

/// Starts an isolated, temporary proxy core for one node. This is how Veyro performs a
/// v2rayN-style real-connection latency test without disturbing the currently selected core.
fn spawn_probe_core(profile: &Profile, settings: &Settings, runtime_dir: &Path, data_dir: &Path) -> Result<EphemeralCore, String> {
    profile.validate()?;
    let engine = if settings.engine == "xray" && profile.protocol.supports_xray() { "xray" } else { "sing-box" };
    let exe = if engine == "xray" {
        runtime_dir.join("bin").join("xray").join("xray.exe")
    } else {
        runtime_dir.join("bin").join("sing_box").join("sing-box.exe")
    };
    if !exe.exists() {
        return Err(format!("未找到 {engine} 测试内核: {}", exe.display()));
    }
    let client_port = free_local_port()?;
    let mut api_port = free_local_port()?;
    while api_port == client_port {
        api_port = free_local_port()?;
    }
    let mut probe_settings = settings.clone();
    probe_settings.client_port = client_port;
    probe_settings.api_port = api_port;
    probe_settings.tun_mode = false;
    probe_settings.route_mode = "global".to_string();
    probe_settings.log_level = "error".to_string();
    let runtime_bin = runtime_dir.join("bin");
    let config = if engine == "xray" {
        build_xray_config(profile, &probe_settings, &runtime_bin)?
    } else {
        build_sing_box_config(profile, &probe_settings, &runtime_bin)?
    };
    let config_path = data_dir.join("config").join(format!("probe-{}.json", uuid::Uuid::new_v4()));
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建测试配置目录失败: {e}"))?;
    }
    fs::write(&config_path, config).map_err(|e| format!("写入测试配置失败: {e}"))?;
    let mut command = command_no_window(&exe);
    command.arg("run").arg("-c").arg(&config_path).current_dir(&runtime_bin);
    if engine == "xray" {
        command.env("XRAY_LOCATION_ASSET", &runtime_bin);
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(err) => {
            let _ = fs::remove_file(&config_path);
            return Err(format!("启动测试内核失败: {err}"));
        }
    };
    let deadline = Instant::now() + Duration::from_millis(3200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let _ = fs::remove_file(&config_path);
                return Err(format!("测试内核提前退出 ({status})"));
            }
            Ok(None) => {}
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&config_path);
                return Err(format!("检查测试内核状态失败: {err}"));
            }
        }
        if TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], client_port)), Duration::from_millis(80)).is_ok() {
            return Ok(EphemeralCore { child, config_path, client_port });
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&config_path);
            return Err("测试内核启动超时".to_string());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn real_ping_urls() -> Vec<String> {
    if let Ok(url) = std::env::var("VEYRO_PING_URL") {
        if !url.trim().is_empty() {
            return vec![url];
        }
    }
    vec![
        "https://www.gstatic.com/generate_204".to_string(),
        "https://cp.cloudflare.com/generate_204".to_string(),
    ]
}

/// v2rayN-style real ping: send the same GET through the node's local proxy twice and use
/// the faster response. The first request also includes real protocol/transport handshake.
fn measure_proxy_ping(proxy_port: u16) -> Result<u64, String> {
    let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{proxy_port}")).map_err(|e| format!("测试代理配置无效: {e}"))?;
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3))
        .proxy(proxy)
        .user_agent("Veyro/0.1 RealPing")
        .build()
        .map_err(|e| format!("初始化真连接测试客户端失败: {e}"))?;
    let urls = real_ping_urls();
    let mut last_error = String::new();
    for url in &urls {
        let start = Instant::now();
        match client.get(url).header("Cache-Control", "no-cache").send() {
            Ok(response) if response.status().is_success() => {
                let first_ms = (start.elapsed().as_millis() as u64).max(1);
                // Discard body so the connection can be reused for the second timing sample.
                let _ = response.bytes();
                let mut best = first_ms;
                std::thread::sleep(Duration::from_millis(80));
                let second_start = Instant::now();
                if let Ok(second) = client.get(url).header("Cache-Control", "no-cache").send() {
                    if second.status().is_success() {
                        let _ = second.bytes();
                        best = best.min((second_start.elapsed().as_millis() as u64).max(1));
                    }
                }
                return Ok(best);
            }
            Ok(response) => last_error = format!("HTTP {}", response.status()),
            Err(err) => last_error = err.to_string(),
        }
    }
    Err(format!("真连接失败: {last_error}"))
}

fn fetch_exit_once(proxy_port: Option<u16>, via_proxy: bool) -> Result<ExitInfo, String> {
    let timeout = if proxy_port.is_some() { 7 } else { 12 };
    let client = http_client(timeout, proxy_port)?;
    let mut info = ExitInfo { success: false, via_proxy, ..ExitInfo::default() };
    let mut got_any = false;
    let mut errors: Vec<String> = Vec::new();

    match client.get("https://ipwho.is/").send() {
        Ok(response) if response.status().is_success() => {
            match response.json::<Value>() {
                Ok(value) if value.get("success").and_then(Value::as_bool) != Some(false) => {
                    info.ip = value.get("ip").and_then(Value::as_str).unwrap_or("").to_string();
                    info.country = value.get("country").and_then(Value::as_str).unwrap_or("").to_string();
                    info.country_code = value.get("country_code").and_then(Value::as_str).unwrap_or("").to_string();
                    info.region = value.get("region").and_then(Value::as_str).unwrap_or("").to_string();
                    info.city = value.get("city").and_then(Value::as_str).unwrap_or("").to_string();
                    info.isp = value.pointer("/connection/isp").and_then(Value::as_str).or_else(|| value.get("org").and_then(Value::as_str)).unwrap_or("").to_string();
                    info.connection_type = value.pointer("/connection/type").and_then(Value::as_str).unwrap_or("").to_string();
                    info.timezone = value.pointer("/timezone/id").and_then(Value::as_str).unwrap_or("").to_string();
                    info.latitude = value.get("latitude").and_then(Value::as_f64).unwrap_or(0.0);
                    info.longitude = value.get("longitude").and_then(Value::as_f64).unwrap_or(0.0);
                    info.source = "ipwho.is".to_string();
                    got_any = !info.ip.is_empty();
                }
                Ok(value) => errors.push(value.get("message").and_then(Value::as_str).unwrap_or("ipwho.is 查询被拒绝").to_string()),
                Err(err) => errors.push(format!("ipwho.is 解析失败: {err}")),
            }
        }
        Ok(response) => errors.push(format!("ipwho.is HTTP {}", response.status())),
        Err(err) => errors.push(format!("ipwho.is: {err}")),
    }

    // Orin-v2rayN's trust score and location source: ip.net.coffee.
    let trace_url = format!("https://ip.net.coffee/cdn-cgi/trace?t={}", now_ms());
    let trace_ip = match client.get(&trace_url).header("Cache-Control", "no-cache, no-store").send() {
        Ok(response) if response.status().is_success() => response.text().ok().and_then(|text| {
            text.lines().find_map(|line| line.trim().strip_prefix("ip=")).map(str::trim).filter(|ip| ip.parse::<IpAddr>().is_ok()).map(str::to_string)
        }),
        _ => None,
    };
    if let Some(trace_ip) = trace_ip {
        let lookup_url = format!("https://ip.net.coffee/api/ip/lookup/{trace_ip}");
        match client.get(&lookup_url).send() {
            Ok(response) if response.status().is_success() => {
                if let Ok(root) = response.json::<Value>() {
                    let read = |name: &str| root.get(name).and_then(Value::as_str).unwrap_or("").trim().to_string();
                    let observed = root.get("ip").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or(trace_ip);
                    let score = root.get("trust_score").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok())));
                    info.ip = observed;
                    info.country = read("country");
                    info.country_code = read("countryCode");
                    info.region = read("region");
                    info.city = read("city");
                    info.trust_score = score;
                    if info.isp.is_empty() {
                        let isp = read("asOrganization");
                        info.isp = if isp.is_empty() { root.get("company_name").and_then(Value::as_str).unwrap_or("").to_string() } else { isp };
                    }
                    if info.connection_type.is_empty() {
                        if root.get("is_residential").and_then(Value::as_bool) == Some(true) {
                            info.connection_type = "住宅网络".to_string();
                        } else if root.get("is_mobile").and_then(Value::as_bool) == Some(true) {
                            info.connection_type = "移动网络".to_string();
                        } else if root.get("is_datacenter").and_then(Value::as_bool) == Some(true) {
                            info.connection_type = "数据中心".to_string();
                        }
                    }
                    info.source = if got_any { "ip.net.coffee · ipwho.is".to_string() } else { "ip.net.coffee".to_string() };
                    got_any = true;
                } else {
                    errors.push("ip.net.coffee 返回数据格式异常".to_string());
                }
            }
            Ok(response) => errors.push(format!("ip.net.coffee HTTP {}", response.status())),
            Err(err) => errors.push(format!("ip.net.coffee: {err}")),
        }
    } else if errors.is_empty() || info.ip.is_empty() {
        errors.push("ip.net.coffee 未返回可识别的 IP".to_string());
    }

    if got_any {
        info.success = true;
        Ok(info)
    } else {
        Err(format!("出口信息查询失败（{}）", errors.into_iter().take(2).collect::<Vec<_>>().join("；")))
    }
}

impl VeyroService {
    pub fn new(data_dir: Option<PathBuf>, runtime_dir: Option<PathBuf>) -> Result<Self, String> {
        let data_dir = data_dir.unwrap_or_else(system::default_data_dir);
        let store = Store::new(data_dir.clone());
        let mut db = store.load()?;
        let runtime_dir = resolve_runtime_dir(runtime_dir);
        let proxy_backup_path = data_dir.join("proxy_backup.json");
        // Fail open before the core is (re)started. A backup means a previous process may have
        // left WinINet pointed at our local port. Restore the captured original first; start_core
        // applies the user's remembered preference again if it was enabled. Never rewrite
        // system_proxy/tun_mode here: those flags are persisted preferences, not active state.
        let registry_enabled = system::read_proxy_state().unwrap_or(false);
        if proxy_backup_path.exists() {
            if registry_enabled {
                if let Err(err) = system::disable_system_proxy(&proxy_backup_path) {
                    eprintln!("[Veyro] 启动前恢复系统代理失败: {err}");
                }
            } else {
                // The OS no longer points at Veyro (for example the user disabled it manually).
                // Drop only our stale backup instead of overwriting the user's current choice.
                let _ = fs::remove_file(&proxy_backup_path);
            }
        }
        db.settings.start_with_windows = system::startup_enabled();
        db.normalize();
        store.save(&db)?;
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let traffic = Arc::new(Mutex::new(system::SystemTraffic::new()));
        // Sample all physical adapters twice per second, independent of the proxy core.
        let weak_traffic = Arc::downgrade(&traffic);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(monitor) = weak_traffic.upgrade() else { break; };
            monitor.lock().sample();
        });
        let service = Self {
            store,
            runtime_dir,
            db: RwLock::new(db),
            running: Mutex::new(None),
            logs,
            traffic,
            proxy_backup_path,
            last_exit_error: Mutex::new(None),
        };
        service.push_log("info", "app", &format!("Veyro {} 已启动，数据目录: {}", env!("CARGO_PKG_VERSION"), data_dir.display()));
        let auto_start = service.db.read().settings.auto_start_core;
        if auto_start {
            if let Err(err) = service.start_core() {
                service.push_log("error", "app", &format!("自动启动内核失败: {err}"));
            }
        } else if let Err(err) = service.restore_direct("内核未运行") {
            service.push_log("error", "app", &format!("恢复直连网络失败: {err}"));
        }
        Ok(service)
    }

    pub fn data_dir(&self) -> &Path {
        self.store.data_dir()
    }

    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    pub fn push_log(&self, level: &str, source: &str, message: &str) {
        push_log_ring(
            &self.logs,
            LogEntry {
                ts: now_ms(),
                level: level.to_string(),
                source: source.to_string(),
                message: message.to_string(),
            },
        );
    }

    pub fn database(&self) -> Database {
        self.db.read().clone()
    }

    pub fn bootstrap(&self) -> Bootstrap {
        let db = self.database();
        let status = self.status();
        Bootstrap {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: self.store.data_dir().to_string_lossy().to_string(),
            runtime_dir: self.runtime_dir.to_string_lossy().to_string(),
            availability: detect_binaries(&self.runtime_dir),
            db,
            status,
            os: system::os_name(),
        }
    }

    pub fn get_logs(&self, limit: Option<usize>) -> Vec<LogEntry> {
        let guard = self.logs.lock();
        let take = limit.unwrap_or(500).min(MAX_LOGS);
        let skip = guard.len().saturating_sub(take);
        guard.iter().skip(skip).cloned().collect()
    }

    pub fn clear_logs(&self) {
        self.logs.lock().clear();
        self.push_log("info", "app", "日志已清空");
    }

    pub fn status(&self) -> RuntimeStatus {
        let mut guard = self.running.lock();
        let mut exited: Option<String> = None;
        if let Some(proc) = guard.as_mut() {
            match proc.child.try_wait() {
                Ok(Some(exit)) => {
                    let msg = format!("内核 {} 已意外退出 ({})", proc.engine, exit);
                    exited = Some(msg);
                }
                Ok(None) => {}
                Err(err) => {
                    exited = Some(format!("检查内核状态失败: {err}"));
                }
            }
        }
        if let Some(msg) = exited {
            guard.take();
            self.push_log("error", "app", &msg);
            let mut error = msg;
            if let Err(cleanup) = self.restore_direct("内核已退出") {
                self.push_log("error", "app", &format!("内核退出后恢复直连网络失败: {cleanup}"));
                error = format!("{error}；恢复直连失败: {cleanup}");
            }
            *self.last_exit_error.lock() = Some(error);
        }
        let settings = self.db.read().settings.clone();
        let mut status = RuntimeStatus::idle(&settings);
        if let Some(proc) = guard.as_ref() {
            status.running = true;
            status.pid = Some(proc.pid);
            status.uptime_secs = proc.started_at.elapsed().as_secs();
            status.engine = proc.engine.clone();
            status.profile_id = Some(proc.profile_id.clone());
            status.profile_name = Some(proc.profile_name.clone());
            status.local_port = settings.client_port;
            status.api_port = settings.api_port;
            // RuntimeStatus describes what is actually intercepting traffic. The remembered
            // preferences live in db.settings and become active only with a running core.
            status.system_proxy = settings.system_proxy;
            status.tun_mode = settings.tun_mode;
        }
        status.last_error = self.last_exit_error.lock().clone();
        drop(guard);
        // Dashboard throughput is whole-computer traffic, so it keeps updating even
        // while the proxy core is stopped or uses another engine.
        let network = self.traffic.lock().snapshot();
        status.download_speed = network.download_speed;
        status.upload_speed = network.upload_speed;
        status.download_total = network.download_total;
        status.upload_total = network.upload_total;
        status
    }

    pub fn update_settings(&self, mut incoming: Settings) -> Result<Database, String> {
        incoming.normalize();
        if incoming.client_port == 0 || incoming.api_port == 0 {
            return Err("本地端口和 API 端口必须大于 0".into());
        }
        if incoming.client_port == incoming.api_port {
            return Err("本地端口与 API 端口不能相同".into());
        }
        // Reconcile a dead child first. Its exit must restore direct networking before
        // any new settings are validated or persisted.
        let was_running = self.status().running;
        let old = self.db.read().settings.clone();
        if incoming.tun_mode && incoming.engine == "xray" {
            return Err("TUN 模式仅支持 sing-box 内核，请先切换内核".into());
        }
        // While stopped, system_proxy/tun_mode are remembered preferences for the next start,
        // not active OS interception. They can be changed without touching WinINet or TUN.
        // Fail before persisting or stopping the running core: a non-elevated process would otherwise
        // save tun_mode=true, kill the working core and leave the user with no connectivity at all.
        if incoming.tun_mode && !old.tun_mode && incoming.engine == "sing-box" && !system::is_elevated() {
            return Err("TUN 虚拟网卡需要管理员权限：请退出 Veyro，右键以管理员身份重新启动后再开启 TUN".into());
        }
        if incoming.start_with_windows != old.start_with_windows {
            let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败: {e}"))?;
            system::set_startup(incoming.start_with_windows, &exe)?;
            self.push_log("info", "app", if incoming.start_with_windows { "已开启开机自启" } else { "已关闭开机自启" });
        }
        // Only a running core may change the OS proxy. A stopped core already restored direct
        // networking, so persisting the switch is enough; start_core will apply it later.
        if was_running {
            if incoming.system_proxy != old.system_proxy {
                self.apply_system_proxy(incoming.system_proxy, incoming.client_port)?;
            } else if incoming.system_proxy && incoming.client_port != old.client_port {
                self.apply_system_proxy(true, incoming.client_port)?;
            }
        }
        let restart_keys_changed = incoming.engine != old.engine
            || incoming.client_port != old.client_port
            || incoming.api_port != old.api_port
            || incoming.route_mode != old.route_mode
            || incoming.bypass_lan != old.bypass_lan
            || incoming.bypass_cn != old.bypass_cn
            || incoming.block_ads != old.block_ads
            || incoming.custom_direct != old.custom_direct
            || incoming.custom_block != old.custom_block
            || incoming.custom_proxy != old.custom_proxy
            || incoming.tun_mode != old.tun_mode
            || incoming.log_level != old.log_level
            || incoming.selected_profile != old.selected_profile;
        {
            let mut db = self.db.write();
            db.settings = incoming;
            db.normalize();
            self.store.save(&db)?;
        }
        self.push_log("info", "app", "设置已保存");
        if was_running && restart_keys_changed {
            // Hot reload keeps the requested proxy/TUN modes. If the new core cannot start,
            // restart_core fails open so the desktop returns to direct networking while the
            // remembered switch preferences remain saved for the next start.
            if let Err(err) = self.restart_core() {
                self.push_log("error", "app", &format!("应用新设置后内核启动失败: {err}"));
                return Err(format!("设置已保存，但内核重启失败: {err}"));
            }
        }
        Ok(self.database())
    }

    fn apply_system_proxy(&self, enabled: bool, port: u16) -> Result<(), String> {
        if enabled {
            system::enable_system_proxy(port, &self.proxy_backup_path)?;
            self.push_log("info", "app", &format!("系统代理已指向 127.0.0.1:{port}"));
        } else {
            system::disable_system_proxy(&self.proxy_backup_path)?;
            self.push_log("info", "app", "系统代理已关闭并恢复原设置");
        }
        Ok(())
    }

    /// Fail open: a stopped or exited core must never leave the desktop pointing at a dead
    /// local proxy port or an unmanaged TUN. Restore WinINet only when our backup proves we
    /// own the change. Persisted system_proxy/tun_mode flags stay untouched as the user's
    /// remembered preference for the next start.
    /// Callers hold the running-core lock so a concurrent start cannot be disabled by mistake.
    fn restore_direct(&self, reason: &str) -> Result<(), String> {
        let settings = self.db.read().settings.clone();
        let mut errors: Vec<String> = Vec::new();
        if self.proxy_backup_path.exists() {
            match system::disable_system_proxy(&self.proxy_backup_path) {
                Ok(()) => self.push_log("info", "app", &format!("{reason}，系统代理已恢复为原设置，流量回到本机直连")),
                Err(err) => {
                    let msg = format!("恢复系统代理失败: {err}");
                    self.push_log("error", "app", &msg);
                    errors.push(msg);
                }
            }
        }
        if settings.tun_mode {
            self.push_log("info", "app", &format!("{reason}，TUN 接管已撤销，流量回到本机直连"));
        }
        let mut remembered = Vec::new();
        if settings.system_proxy { remembered.push("系统代理"); }
        if settings.tun_mode { remembered.push("TUN"); }
        if !remembered.is_empty() {
            self.push_log("info", "app", &format!("已记住{}开启状态，下次启动内核时自动恢复", remembered.join("、")));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("；")) }
    }

    pub fn set_system_proxy(&self, enabled: bool) -> Result<RuntimeStatus, String> {
        let mut settings = self.db.read().settings.clone();
        settings.system_proxy = enabled;
        self.update_settings(settings)?;
        Ok(self.status())
    }

    pub fn set_startup(&self, enabled: bool) -> Result<Database, String> {
        let mut settings = self.db.read().settings.clone();
        settings.start_with_windows = enabled;
        self.update_settings(settings)
    }

    pub fn select_profile(&self, id: &str) -> Result<RuntimeStatus, String> {
        let was_running = self.status().running;
        {
            let mut db = self.db.write();
            if !db.profiles.iter().any(|p| p.id == id) {
                return Err("所选节点不存在".into());
            }
            db.settings.selected_profile = Some(id.to_string());
            self.store.save(&db)?;
        }
        let profile_name = self.db.read().profiles.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
        self.push_log("info", "app", &format!("已切换节点: {profile_name}"));
        if was_running {
            match self.restart_core() {
                Ok(status) => return Ok(status),
                Err(err) => {
                    self.push_log("error", "app", &format!("切换节点后内核启动失败: {err}"));
                    return Err(format!("节点已选中，但内核启动失败: {err}"));
                }
            }
        }
        Ok(self.status())
    }

    pub fn upsert_profile(&self, mut profile: Profile) -> Result<Profile, String> {
        profile.name = profile.name.trim().to_string();
        if profile.name.is_empty() {
            profile.name = profile.endpoint();
        }
        profile.address = profile.address.trim().to_string();
        profile.validate()?;
        let timestamp = now_ms();
        let mut active_changed = false;
        {
            let mut db = self.db.write();
            if profile.group_id.is_empty() || !db.groups.iter().any(|g| g.id == profile.group_id) {
                profile.group_id = DEFAULT_GROUP_ID.to_string();
            }
            if profile.id.trim().is_empty() {
                profile.id = uuid::Uuid::new_v4().to_string();
                profile.created_at = timestamp;
                profile.updated_at = timestamp;
                profile.sort = db.profiles.iter().map(|p| p.sort).max().unwrap_or(0) + 1;
                db.profiles.push(profile.clone());
            } else {
                active_changed = db.settings.selected_profile.as_deref() == Some(profile.id.as_str());
                let existing = db.profiles.iter_mut().find(|p| p.id == profile.id).ok_or_else(|| "要编辑的节点不存在".to_string())?;
                profile.created_at = existing.created_at;
                profile.sort = existing.sort;
                profile.updated_at = timestamp;
                if profile.delay_ms.is_none() && profile.delay_updated_at == 0 {
                    profile.delay_ms = existing.delay_ms;
                    profile.delay_error = existing.delay_error.clone();
                    profile.speed_mbps = existing.speed_mbps;
                    profile.delay_updated_at = existing.delay_updated_at;
                }
                *existing = profile.clone();
            }
            self.store.save(&db)?;
        }
        self.push_log("info", "app", &format!("已保存节点: {}", profile.name));
        if active_changed && self.status().running {
            self.restart_core()?;
        }
        Ok(profile)
    }

    pub fn delete_profile(&self, id: &str) -> Result<RuntimeStatus, String> {
        let active_removed;
        {
            let mut db = self.db.write();
            let before = db.profiles.len();
            db.profiles.retain(|p| p.id != id);
            if db.profiles.len() == before {
                return Err("节点不存在".into());
            }
            active_removed = db.settings.selected_profile.as_deref() == Some(id);
            if active_removed {
                db.settings.selected_profile = None;
            }
            self.store.save(&db)?;
        }
        self.push_log("info", "app", "已删除节点");
        if active_removed && self.running.lock().is_some() {
            self.stop_core()?;
        }
        Ok(self.status())
    }

    pub fn duplicate_profile(&self, id: &str) -> Result<Profile, String> {
        let mut db = self.db.write();
        let source = db.profiles.iter().find(|p| p.id == id).cloned().ok_or_else(|| "节点不存在".to_string())?;
        let mut copy = source;
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name = format!("{} 副本", copy.name);
        copy.delay_ms = None;
        copy.delay_error = None;
        copy.speed_mbps = None;
        copy.delay_updated_at = 0;
        copy.created_at = now_ms();
        copy.updated_at = copy.created_at;
        copy.sort = db.profiles.iter().map(|p| p.sort).max().unwrap_or(0) + 1;
        db.profiles.push(copy.clone());
        self.store.save(&db)?;
        drop(db);
        self.push_log("info", "app", &format!("已复制节点: {}", copy.name));
        Ok(copy)
    }

    pub fn import_profiles(&self, text: &str, group_id: Option<String>) -> ImportResult {
        let parsed = parse_shares(text);
        let mut result = ImportResult {
            errors: parsed.errors,
            ..ImportResult::default()
        };
        let timestamp = now_ms();
        let mut db = self.db.write();
        let target_group = group_id
            .filter(|g| db.groups.iter().any(|x| &x.id == g))
            .unwrap_or_else(|| DEFAULT_GROUP_ID.to_string());
        let mut existing: HashSet<String> = db.profiles.iter().map(fingerprint).collect();
        let mut next_sort = db.profiles.iter().map(|p| p.sort).max().unwrap_or(0) + 1;
        let mut first_id: Option<String> = None;
        for mut profile in parsed.profiles {
            let fp = fingerprint(&profile);
            if existing.contains(&fp) {
                result.skipped += 1;
                continue;
            }
            existing.insert(fp);
            profile.id = uuid::Uuid::new_v4().to_string();
            profile.group_id = target_group.clone();
            profile.created_at = timestamp;
            profile.updated_at = timestamp;
            profile.delay_ms = None;
            profile.speed_mbps = None;
            profile.delay_updated_at = 0;
            profile.sort = next_sort;
            next_sort += 1;
            if first_id.is_none() {
                first_id = Some(profile.id.clone());
            }
            result.names.push(profile.name.clone());
            db.profiles.push(profile);
            result.imported += 1;
        }
        if result.imported > 0 {
            if db.settings.selected_profile.is_none() {
                db.settings.selected_profile = first_id;
            }
            if let Err(err) = self.store.save(&db) {
                result.errors.push(err);
            }
        }
        drop(db);
        self.push_log("info", "app", &format!("导入完成: 新增 {}，跳过重复 {}，失败 {}", result.imported, result.skipped, result.errors.len()));
        result
    }

    pub fn export_profiles(&self, ids: Option<Vec<String>>) -> Vec<String> {
        let db = self.db.read();
        db.profiles
            .iter()
            .filter(|p| ids.as_ref().map(|list| list.contains(&p.id)).unwrap_or(true))
            .map(export_uri)
            .collect()
    }

    /// Direct access can be poisoned by DNS or reset on TLS SNI. In that case only, fetch through
    /// public read-only HTTPS relays as a last resort. Node credentials stay local; the subscription
    /// URL (including its token) is necessarily seen by the relay selected here.
    fn fetch_subscription_via_relays(url: &str) -> Result<FetchedSubscription, String> {
        let encoded: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
        let client = Client::builder()
            .timeout(Duration::from_secs(14))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Veyro/0.1")
            .build()
            .map_err(|e| format!("初始化中继客户端失败: {e}"))?;
        let mut last_error = String::new();
        for attempt in 0..3u64 {
            let relay_url = format!("https://api.allorigins.win/raw?url={encoded}&cb={}", now_ms() + attempt as i64);
            match client.get(&relay_url).header("Accept", "*/*").send() {
                Ok(response) if response.status().is_success() => {
                    if let Ok(body) = response.text() {
                        let outcome = parse_shares(&body);
                        if !outcome.profiles.is_empty() {
                            return Ok(FetchedSubscription { title: String::new(), profiles: outcome.profiles, userinfo: None });
                        }
                        last_error = format!("allorigins 内容无法解析: {}", outcome.errors.first().cloned().unwrap_or_default());
                    }
                }
                Ok(response) => last_error = format!("allorigins HTTP {}", response.status()),
                Err(err) => last_error = format!("allorigins: {err}"),
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let relay_url = format!("https://api.microlink.io/?meta=false&data.text.selector=body&data.text.type=text&url={encoded}");
        for attempt in 0..2u64 {
            match client.get(&relay_url).header("Accept", "application/json").send() {
                Ok(response) if response.status().is_success() => {
                    if let Ok(value) = response.json::<Value>() {
                        if let Some(text) = value.pointer("/data/text").and_then(Value::as_str) {
                            let outcome = parse_shares(text);
                            if !outcome.profiles.is_empty() {
                                return Ok(FetchedSubscription { title: String::new(), profiles: outcome.profiles, userinfo: None });
                            }
                        }
                        last_error = format!("microlink 响应缺少可用节点");
                    }
                }
                Ok(response) => last_error = format!("microlink HTTP {}", response.status()),
                Err(err) => last_error = format!("microlink: {err}"),
            }
            if attempt == 0 {
                std::thread::sleep(Duration::from_millis(700));
            }
        }
        Err(format!("HTTPS 中继回退失败: {last_error}"))
    }

    fn fetch_subscription(url: &str) -> Result<FetchedSubscription, String> {
        let url = url.trim();
        if url.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("订阅地址必须是 http/https URL".into());
        }
        let parsed = url::Url::parse(url).map_err(|e| format!("订阅地址格式无效: {e}"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("订阅地址必须是 http/https URL".into());
        }
        let host = parsed.host_str().ok_or_else(|| "订阅地址缺少主机名".to_string())?;
        let port = parsed.port_or_known_default().unwrap_or(if parsed.scheme() == "https" { 443 } else { 80 });
        let candidates = subscription_pinned_candidates(host, port);
        let attempts: Vec<Option<IpAddr>> = if candidates.is_empty() {
            vec![None]
        } else {
            candidates.iter().copied().map(Some).collect()
        };
        let mut response: Option<reqwest::blocking::Response> = None;
        for pinned in attempts {
            let pinned_client = pinned.is_some();
            let client = subscription_client(host, port, pinned, if pinned_client { 5 } else { 25 }, if pinned_client { 3 } else { 10 })?;
            if let Ok(resp) = client.get(url).header("Accept", "*/*").send() {
                if resp.status().is_success() {
                    response = Some(resp);
                    break;
                }
            }
        }
        let Some(response) = response else {
            return match Self::fetch_subscription_via_relays(url) {
                Ok(fetched) => Ok(fetched),
                Err(relay_error) => Err(format!("直连线路不可达；{relay_error}")),
            };
        };
        let status = response.status();
        if !status.is_success() {
            return Err(format!("订阅服务器返回 HTTP {status}"));
        }
        let headers = response.headers().clone();
        let userinfo = headers.get("subscription-userinfo").and_then(|v| v.to_str().ok()).map(SubscriptionUserInfo::parse_header);
        let title = parse_header_title(&headers).unwrap_or_default();
        let body = response.text().map_err(|e| format!("读取订阅内容失败: {e}"))?;
        let outcome = parse_shares(&body);
        if outcome.profiles.is_empty() {
            if let Ok(fetched) = Self::fetch_subscription_via_relays(url) {
                return Ok(fetched);
            }
            let detail = if outcome.errors.is_empty() { "响应内容不是受支持的节点格式".to_string() } else { outcome.errors.into_iter().take(3).collect::<Vec<_>>().join("; ") };
            return Err(format!("订阅中没有可用节点: {detail}"));
        }
        Ok(FetchedSubscription { title, profiles: outcome.profiles, userinfo })
    }


    fn fetch_subscription_via_proxy(url: &str, proxy_port: u16) -> Result<FetchedSubscription, String> {
        let url = url.trim();
        if url.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("订阅地址必须是 http/https URL".into());
        }
        let proxy = reqwest::Proxy::all(format!("http://127.0.0.1:{proxy_port}")).map_err(|e| format!("本地代理地址无效: {e}"))?;
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(8))
            .proxy(proxy)
            .user_agent("v2rayN/7.10 Veyro/0.1")
            .build()
            .map_err(|e| format!("初始化代理订阅客户端失败: {e}"))?;
        let response = client.get(url).header("Accept", "*/*").send().map_err(|e| format!("经代理更新订阅失败: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("订阅服务器返回 HTTP {status}"));
        }
        let headers = response.headers().clone();
        let userinfo = headers.get("subscription-userinfo").and_then(|v| v.to_str().ok()).map(SubscriptionUserInfo::parse_header);
        let title = parse_header_title(&headers).unwrap_or_default();
        let body = response.text().map_err(|e| format!("读取订阅内容失败: {e}"))?;
        let outcome = parse_shares(&body);
        if outcome.profiles.is_empty() {
            let detail = if outcome.errors.is_empty() { "响应内容不是受支持的节点格式".to_string() } else { outcome.errors.into_iter().take(3).collect::<Vec<_>>().join("; ") };
            return Err(format!("订阅中没有可用节点: {detail}"));
        }
        Ok(FetchedSubscription { title, profiles: outcome.profiles, userinfo })
    }

    pub fn add_subscription(&self, name: Option<String>, url: &str) -> Result<Group, String> {
        let fetched = Self::fetch_subscription(url)?;
        let timestamp = now_ms();
        let host_name = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| "订阅".to_string());
        let group_name = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).or_else(|| if fetched.title.is_empty() { None } else { Some(fetched.title.clone()) }).unwrap_or(host_name);
        let group = Group {
            id: uuid::Uuid::new_v4().to_string(),
            name: group_name,
            kind: "subscription".to_string(),
            url: url.trim().to_string(),
            update_interval_hours: 24,
            last_update: timestamp,
            userinfo: fetched.userinfo,
            last_error: String::new(),
        };
        let mut next_sort = self.db.read().profiles.iter().map(|p| p.sort).max().unwrap_or(0) + 1;
        let mut profiles = Vec::new();
        for mut profile in fetched.profiles {
            profile.id = uuid::Uuid::new_v4().to_string();
            profile.group_id = group.id.clone();
            profile.sort = next_sort;
            next_sort += 1;
            profile.created_at = timestamp;
            profile.updated_at = timestamp;
            profiles.push(profile);
        }
        let count = profiles.len();
        {
            let mut db = self.db.write();
            let mut seen: HashSet<String> = db.profiles.iter().map(fingerprint).collect();
            let mut added = Vec::new();
            for profile in profiles {
                if seen.insert(fingerprint(&profile)) {
                    added.push(profile);
                }
            }
            if db.settings.selected_profile.is_none() {
                db.settings.selected_profile = added.first().map(|p| p.id.clone());
            }
            db.profiles.extend(added);
            db.groups.push(group.clone());
            self.store.save(&db)?;
        }
        self.push_log("info", "app", &format!("已添加订阅「{}」，共 {} 个节点", group.name, count));
        Ok(group)
    }

    pub fn refresh_subscription(&self, group_id: &str) -> Result<RefreshSubscriptionResult, String> {
        self.refresh_subscription_inner(group_id, false)
    }

    pub fn refresh_subscription_via_proxy(&self, group_id: &str) -> Result<RefreshSubscriptionResult, String> {
        self.refresh_subscription_inner(group_id, true)
    }

    fn refresh_subscription_inner(&self, group_id: &str, via_proxy: bool) -> Result<RefreshSubscriptionResult, String> {
        let group = self.db.read().groups.iter().find(|g| g.id == group_id).cloned().ok_or_else(|| "订阅分组不存在".to_string())?;
        if group.is_default() || group.url.trim().is_empty() {
            return Err("默认分组没有订阅地址".into());
        }
        let fetched_result = if via_proxy {
            if !self.status().running {
                Err("请先启动内核后再尝试经代理更新订阅".to_string())
            } else {
                let port = self.db.read().settings.client_port;
                Self::fetch_subscription_via_proxy(&group.url, port)
            }
        } else {
            Self::fetch_subscription(&group.url)
        };
        let fetched = match fetched_result {
            Ok(f) => f,
            Err(err) => {
                let mut db = self.db.write();
                if let Some(g) = db.groups.iter_mut().find(|g| g.id == group_id) {
                    g.last_error = err.clone();
                }
                let _ = self.store.save(&db);
                drop(db);
                self.push_log("error", "app", &format!("更新订阅「{}」失败: {err}", group.name));
                return Err(err);
            }
        };
        let timestamp = now_ms();
        let mut added = 0usize;
        let mut updated_count = 0usize;
        let removed;
        let mut active_changed = false;
        let mut active_removed = false;
        {
            let mut db = self.db.write();
            let old: Vec<Profile> = db.profiles.iter().filter(|p| p.group_id == group_id).cloned().collect();
            let old_ids: HashSet<String> = old.iter().map(|p| p.id.clone()).collect();
            let mut by_fp: HashMap<String, Profile> = old.iter().map(|p| (fingerprint(p), p.clone())).collect();
            let mut next_sort = db.profiles.iter().map(|p| p.sort).max().unwrap_or(0) + 1;
            let mut replacements = Vec::new();
            for fetched_profile in &fetched.profiles {
                let fp = fingerprint(fetched_profile);
                if let Some(previous) = by_fp.remove(&fp) {
                    let mut merged = fetched_profile.clone();
                    merged.id = previous.id.clone();
                    merged.group_id = group_id.to_string();
                    merged.delay_ms = previous.delay_ms;
                    merged.delay_error = previous.delay_error.clone();
                    merged.speed_mbps = previous.speed_mbps;
                    merged.delay_updated_at = previous.delay_updated_at;
                    merged.created_at = previous.created_at;
                    merged.sort = previous.sort;
                    merged.updated_at = timestamp;
                    if db.settings.selected_profile.as_ref() == Some(&merged.id) && merged != previous {
                        active_changed = true;
                    }
                    replacements.push(merged);
                    updated_count += 1;
                } else {
                    let mut fresh = fetched_profile.clone();
                    fresh.id = uuid::Uuid::new_v4().to_string();
                    fresh.group_id = group_id.to_string();
                    fresh.created_at = timestamp;
                    fresh.updated_at = timestamp;
                    fresh.sort = next_sort;
                    fresh.delay_ms = None;
                    fresh.speed_mbps = None;
                    fresh.delay_updated_at = 0;
                    next_sort += 1;
                    replacements.push(fresh);
                    added += 1;
                }
            }
            removed = by_fp.len();
            if let Some(selected) = db.settings.selected_profile.clone() {
                if old_ids.contains(&selected) && !replacements.iter().any(|p| p.id == selected) {
                    db.settings.selected_profile = None;
                    active_removed = true;
                }
            }
            db.profiles.retain(|p| p.group_id != group_id);
            db.profiles.extend(replacements);
            if let Some(g) = db.groups.iter_mut().find(|g| g.id == group_id) {
                g.last_update = timestamp;
                g.userinfo = fetched.userinfo;
                g.last_error.clear();
            }
            if db.settings.selected_profile.is_none() && old.is_empty() {
                db.settings.selected_profile = db.profiles.iter().filter(|p| p.group_id == group_id).min_by_key(|p| p.sort).map(|p| p.id.clone());
            }
            self.store.save(&db)?;
        }
        self.push_log("info", "app", &format!("订阅「{}」更新完成: 新增 {}，更新 {}，移除 {}", group.name, added, updated_count, removed));
        let was_running = self.status().running;
        if active_removed && was_running {
            self.stop_core()?;
        } else if active_changed && was_running {
            if let Err(err) = self.restart_core() {
                self.push_log("error", "app", &format!("订阅节点更新后内核重启失败: {err}"));
            }
        }
        let total = self.db.read().profiles.iter().filter(|p| p.group_id == group_id).count();
        Ok(RefreshSubscriptionResult {
            group_id: group_id.to_string(),
            added,
            updated: updated_count,
            removed,
            total,
        })
    }

    pub fn update_all_subscriptions(&self) -> Vec<RefreshSubscriptionResult> {
        let ids: Vec<String> = self.db.read().groups.iter().filter(|g| !g.is_default() && !g.url.trim().is_empty()).map(|g| g.id.clone()).collect();
        let mut out = Vec::new();
        for id in ids {
            if let Ok(result) = self.refresh_subscription(&id) {
                out.push(result);
            }
        }
        out
    }

    pub fn update_all_subscriptions_via_proxy(&self) -> Vec<RefreshSubscriptionResult> {
        let ids: Vec<String> = self.db.read().groups.iter().filter(|g| !g.is_default() && !g.url.trim().is_empty()).map(|g| g.id.clone()).collect();
        let mut out = Vec::new();
        for id in ids {
            if let Ok(result) = self.refresh_subscription_via_proxy(&id) {
                out.push(result);
            }
        }
        out
    }

    pub fn clear_server_statistics(&self) -> Result<Database, String> {
        let mut db = self.db.write();
        for profile in &mut db.profiles {
            profile.delay_ms = None;
            profile.delay_error = None;
            profile.speed_mbps = None;
            profile.delay_updated_at = 0;
        }
        self.store.save(&db)?;
        let snapshot = db.clone();
        drop(db);
        self.push_log("info", "app", "已清除全部服务器统计（延迟与测速）");
        Ok(snapshot)
    }

    pub fn open_program_dir(&self) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败: {e}"))?;
        let dir = exe.parent().ok_or_else(|| "无法确定程序目录".to_string())?;
        system::open_folder(dir)
    }

    pub fn rename_group(&self, id: &str, name: &str) -> Result<Group, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("分组名称不能为空".into());
        }
        let mut db = self.db.write();
        let group = db.groups.iter_mut().find(|g| g.id == id).ok_or_else(|| "分组不存在".to_string())?;
        group.name = name.to_string();
        let out = group.clone();
        self.store.save(&db)?;
        Ok(out)
    }

    pub fn delete_group(&self, id: &str) -> Result<RuntimeStatus, String> {
        if id == DEFAULT_GROUP_ID {
            return Err("默认分组不能删除".into());
        }
        let active_removed;
        {
            let mut db = self.db.write();
            let Some(index) = db.groups.iter().position(|g| g.id == id) else { return Err("分组不存在".into()) };
            if db.groups[index].is_default() {
                return Err("默认分组不能删除".into());
            }
            db.groups.remove(index);
            let removed_ids: HashSet<String> = db.profiles.iter().filter(|p| p.group_id == id).map(|p| p.id.clone()).collect();
            db.profiles.retain(|p| p.group_id != id);
            active_removed = db.settings.selected_profile.as_ref().map(|s| removed_ids.contains(s)).unwrap_or(false);
            if active_removed {
                db.settings.selected_profile = None;
            }
            self.store.save(&db)?;
        }
        self.push_log("info", "app", "已删除订阅分组及其节点");
        if active_removed && self.running.lock().is_some() {
            self.stop_core()?;
        }
        Ok(self.status())
    }

    pub fn start_core(&self) -> Result<RuntimeStatus, String> {
        let mut guard = self.running.lock();
        if guard.is_some() {
            drop(guard);
            return Ok(self.status());
        }
        match self.start_core_locked(&mut guard) {
            Ok(()) => {
                drop(guard);
                Ok(self.status())
            }
            Err(err) => {
                // Any failed or aborted start must fail open: the core is not serving the
                // local port, so undo WinINet/TUN interception while retaining remembered switches.
                let cleanup = self.restore_direct("内核未运行");
                drop(guard);
                match cleanup {
                    Ok(()) => Err(err),
                    Err(cleanup_err) => Err(format!("{err}；恢复直连网络失败: {cleanup_err}")),
                }
            }
        }
    }

    /// Start the child while the caller holds the running-core lock. On success, ensure the
    /// requested OS integration is actually applied to the live process; errors bubble up to
    /// start_core, which kills any half-started child and restores direct networking.
    fn start_core_locked(&self, guard: &mut Option<RunningCore>) -> Result<(), String> {
        let db = self.db.read().clone();
        let settings = db.settings.clone();
        let selected = settings.selected_profile.clone().ok_or_else(|| "请先从代理节点页选择一个节点".to_string())?;
        let profile = db.profiles.iter().find(|p| p.id == selected).cloned().ok_or_else(|| "当前选中的节点不存在".to_string())?;
        profile.validate()?;
        let engine = if settings.engine == "xray" {
            if !profile.protocol.supports_xray() {
                return Err(format!("Xray 内核不支持 {} 协议，请切换 sing-box", profile.protocol));
            }
            "xray".to_string()
        } else {
            "sing-box".to_string()
        };
        if settings.tun_mode && engine == "sing-box" && !system::is_elevated() {
            return Err("TUN 虚拟网卡需要管理员权限：请退出 Veyro，右键以管理员身份重新启动后再开启 TUN".into());
        }
        let (exe, config_path) = if engine == "xray" {
            (self.runtime_dir.join("bin").join("xray").join("xray.exe"), self.store.data_dir().join("config").join("xray.json"))
        } else {
            (self.runtime_dir.join("bin").join("sing_box").join("sing-box.exe"), self.store.data_dir().join("config").join("sing-box.json"))
        };
        if !exe.exists() {
            return Err(format!("未找到 {engine} 内核文件: {}", exe.display()));
        }
        if !port_available(settings.client_port) {
            return Err(format!("本地端口 {} 已被占用，请在设置中更换端口", settings.client_port));
        }
        if engine == "sing-box" && !port_available(settings.api_port) {
            return Err(format!("流量统计端口 {} 已被占用，请在设置中更换端口", settings.api_port));
        }
        let runtime_bin = self.runtime_dir.join("bin");
        let config = if engine == "xray" {
            build_xray_config(&profile, &settings, &runtime_bin)?
        } else {
            build_sing_box_config(&profile, &settings, &runtime_bin)?
        };
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        fs::write(&config_path, &config).map_err(|e| format!("写入内核配置失败: {e}"))?;
        let mut command = command_no_window(&exe);
        command.arg("run").arg("-c").arg(&config_path).current_dir(&runtime_bin);
        if engine == "xray" {
            command.env("XRAY_LOCATION_ASSET", &runtime_bin);
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        self.push_log("info", "app", &format!("正在启动 {} 内核，节点: {}", engine, profile.name));
        let mut child = command.spawn().map_err(|e| format!("启动 {engine} 失败: {e}"))?;
        let pid = child.id();
        let source_name: &'static str = if engine == "xray" { "xray" } else { "sing-box" };
        if let Some(stdout) = child.stdout.take() {
            spawn_log_reader(stdout, source_name, self.logs.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_reader(stderr, source_name, self.logs.clone());
        }
        *guard = Some(RunningCore {
            child,
            pid,
            started_at: Instant::now(),
            engine: engine.clone(),
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
        });
        *self.last_exit_error.lock() = None;
        std::thread::sleep(Duration::from_millis(450));
        if let Some(proc) = guard.as_mut() {
            if let Ok(Some(exit)) = proc.child.try_wait() {
                guard.take();
                let detail = {
                    let logs = self.logs.lock();
                    let lines: Vec<String> = logs.iter().rev().filter(|l| l.source == source_name).take(5).map(|l| l.message.clone()).collect();
                    lines.into_iter().rev().collect::<Vec<_>>().join(" | ")
                };
                let msg = if detail.is_empty() { format!("{engine} 内核提前退出 ({exit})") } else { format!("{engine} 内核提前退出 ({exit}): {detail}") };
                *self.last_exit_error.lock() = Some(msg.clone());
                self.push_log("error", "app", &msg);
                return Err(msg);
            }
        }
        if settings.system_proxy {
            if let Err(err) = self.apply_system_proxy(true, settings.client_port) {
                if let Some(mut proc) = guard.take() {
                    let _ = proc.child.kill();
                    let _ = proc.child.wait();
                }
                return Err(format!("内核已启动，但应用系统代理失败: {err}"));
            }
        }
        self.push_log("info", "app", &format!("{engine} 内核已启动 (PID {pid})，本地混合代理 127.0.0.1:{}", settings.client_port));
        Ok(())
    }

    /// User-visible stop: terminate the child and restore direct networking. The saved
    /// proxy/TUN switch preferences remain for the next start_core.
    pub fn stop_core(&self) -> Result<RuntimeStatus, String> {
        let mut guard = self.running.lock();
        if let Some(mut proc) = guard.take() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
            self.push_log("info", "app", &format!("已停止 {} 内核 (PID {})", proc.engine, proc.pid));
        }
        let cleanup = self.restore_direct("内核已停止");
        drop(guard);
        match cleanup {
            Ok(()) => Ok(self.status()),
            Err(err) => Err(format!("内核已停止，但恢复直连网络失败: {err}")),
        }
    }

    /// Hot reload: replace only the core process. Requested proxy/TUN modes survive a
    /// successful restart; if the replacement cannot start, start_core fails open.
    pub fn restart_core(&self) -> Result<RuntimeStatus, String> {
        let mut guard = self.running.lock();
        if let Some(mut proc) = guard.take() {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
            self.push_log("info", "app", &format!("正在重启 {} 内核 (PID {})", proc.engine, proc.pid));
        }
        drop(guard);
        self.start_core()
    }

    pub fn measure_tcp(profile: &Profile) -> Result<u64, String> {
        let start = Instant::now();
        let mut addrs = (profile.address.as_str(), profile.port).to_socket_addrs().map_err(|e| format!("域名解析失败: {e}"))?;
        let addr = addrs.next().ok_or_else(|| "没有可用地址".to_string())?;
        TcpStream::connect_timeout(&addr, Duration::from_millis(3500)).map_err(|e| format!("连接失败: {e}"))?;
        Ok((start.elapsed().as_millis() as u64).max(1))
    }

    pub fn test_profile_delay(&self, id: &str) -> Result<u64, String> {
        let profile = self.db.read().profiles.iter().find(|p| p.id == id).cloned().ok_or_else(|| "节点不存在".to_string())?;
        let settings = self.db.read().settings.clone();
        let result = spawn_probe_core(&profile, &settings, &self.runtime_dir, self.store.data_dir())
            .and_then(|probe| measure_proxy_ping(probe.client_port));
        let timestamp = now_ms();
        {
            let mut db = self.db.write();
            if let Some(p) = db.profiles.iter_mut().find(|p| p.id == id) {
                p.delay_updated_at = timestamp;
                match &result {
                    Ok(ms) => { p.delay_ms = Some(*ms); p.delay_error = None; }
                    Err(err) => { p.delay_ms = None; p.delay_error = Some(err.clone()); }
                }
            }
            let _ = self.store.save(&db);
        }
        match &result {
            Ok(ms) => self.push_log("info", "app", &format!("真连接延迟测试成功: {} · {} ms", profile.name, ms)),
            Err(err) => self.push_log("warn", "app", &format!("真连接延迟测试失败: {} · {}", profile.name, err)),
        }
        result
    }

    pub fn test_delays(&self, ids: Vec<String>) -> Vec<DelayOutcome> {
        let targets: Vec<(String, Profile)> = {
            let db = self.db.read();
            ids.iter().filter_map(|id| db.profiles.iter().find(|p| &p.id == id).map(|p| (p.id.clone(), p.clone()))).collect()
        };
        let settings = self.db.read().settings.clone();
        let runtime_dir = self.runtime_dir.clone();
        let data_dir = self.store.data_dir().to_path_buf();
        let mut outcomes = Vec::new();
        for chunk in targets.chunks(8) {
            let measured: Vec<(String, Result<u64, String>)> = std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|(id, profile)| {
                        let id = id.clone();
                        let profile = profile.clone();
                        let settings = settings.clone();
                        let runtime_dir = runtime_dir.clone();
                        let data_dir = data_dir.clone();
                        scope.spawn(move || {
                            let result = spawn_probe_core(&profile, &settings, &runtime_dir, &data_dir)
                                .and_then(|probe| measure_proxy_ping(probe.client_port));
                            (id, result)
                        })
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            let timestamp = now_ms();
            let mut db = self.db.write();
            for (id, result) in measured {
                if let Some(p) = db.profiles.iter_mut().find(|p| p.id == id) {
                    p.delay_updated_at = timestamp;
                    match &result {
                        Ok(ms) => { p.delay_ms = Some(*ms); p.delay_error = None; }
                        Err(err) => { p.delay_ms = None; p.delay_error = Some(err.clone()); }
                    }
                }
                outcomes.push(DelayOutcome {
                    id,
                    delay_ms: result.as_ref().ok().copied(),
                    error: result.err(),
                });
            }
            let _ = self.store.save(&db);
        }
        let reachable = outcomes.iter().filter(|o| o.delay_ms.is_some()).count();
        self.push_log("info", "app", &format!("真连接延迟测试完成: 可达 {reachable}，共 {} 个节点", outcomes.len()));
        outcomes
    }

    pub fn test_download_speed(&self, id: &str) -> Result<f64, String> {
        let profile = self.db.read().profiles.iter().find(|p| p.id == id).cloned().ok_or_else(|| "节点不存在".to_string())?;
        let settings = self.db.read().settings.clone();
        let running = self.status();
        let mut _probe_guard: Option<EphemeralCore> = None;
        let port = if running.running && running.profile_id.as_deref() == Some(id) {
            settings.client_port
        } else {
            let probe = spawn_probe_core(&profile, &settings, &self.runtime_dir, self.store.data_dir())?;
            let port = probe.client_port;
            _probe_guard = Some(probe);
            port
        };
        // Mixed test semantics: a node only proceeds to download speed when its real connection works.
        let ping = measure_proxy_ping(port);
        let timestamp = now_ms();
        {
            let mut db = self.db.write();
            if let Some(p) = db.profiles.iter_mut().find(|p| p.id == id) {
                p.delay_updated_at = timestamp;
                match &ping {
                    Ok(ms) => { p.delay_ms = Some(*ms); p.delay_error = None; }
                    Err(err) => { p.delay_ms = None; p.delay_error = Some(err.clone()); }
                }
            }
            let _ = self.store.save(&db);
        }
        if let Err(err) = ping {
            return Err(format!("节点未建立可用连接，已取消测速: {err}"));
        }
        let client = http_client(35, Some(port))?;
        let url = std::env::var("VEYRO_SPEED_URL").unwrap_or_else(|_| "https://speed.cloudflare.com/__down?bytes=10000000".to_string());
        let start = Instant::now();
        let response = client.get(&url).send().map_err(|e| format!("测速请求失败: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("测速服务器返回 HTTP {}", response.status()));
        }
        let bytes = response.bytes().map_err(|e| format!("读取测速数据失败: {e}"))?;
        let seconds = start.elapsed().as_secs_f64().max(0.001);
        let mbps = (bytes.len() as f64 * 8.0) / seconds / 1_000_000.0;
        {
            let mut db = self.db.write();
            if let Some(p) = db.profiles.iter_mut().find(|p| p.id == id) {
                p.speed_mbps = Some(mbps);
            }
            let _ = self.store.save(&db);
        }
        drop(_probe_guard);
        self.push_log("info", "app", &format!("真连接测速完成: {} · {:.2} Mbps ({} bytes)", profile.name, mbps, bytes.len()));
        Ok(mbps)
    }

    pub fn fetch_exit_info(&self, prefer_proxy: bool) -> Result<ExitInfo, String> {
        let status = self.status();
        let port = self.db.read().settings.client_port;
        if prefer_proxy && status.running {
            if let Ok(info) = fetch_exit_once(Some(port), true) {
                return Ok(info);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        fetch_exit_once(None, false)
    }

    /// Exit as seen by ordinary applications on this computer. Unlike the explicit
    /// probe used by the IP lookup page, this follows the route that is actually active:
    /// the local proxy only when the core is running and system proxy or TUN is enabled.
    pub fn fetch_effective_exit_info(&self) -> Result<ExitInfo, String> {
        let status = self.status();
        let port = self.db.read().settings.client_port;
        let proxied = effective_route_is_proxied(
            status.running,
            status.system_proxy,
            status.tun_mode,
            &status.route_mode,
        );
        if proxied {
            let mut attempt = fetch_exit_once(Some(port), true);
            if attempt.is_err() {
                std::thread::sleep(Duration::from_millis(250));
                attempt = fetch_exit_once(Some(port), true);
            }
            // Never fall back to a direct request here: that would show a domestic IP
            // while the machine's traffic is still leaving through the proxy.
            return attempt;
        }
        fetch_exit_once(None, false)
    }

    pub fn export_backup(&self) -> Result<String, String> {
        let db = self.database();
        self.store.export_backup(&db)
    }

    pub fn import_backup(&self, raw: &str) -> Result<Database, String> {
        let old = self.db.read().settings.clone();
        let _ = self.stop_core();
        let mut imported: Database = serde_json::from_str(raw).map_err(|e| format!("备份文件格式无效: {e}"))?;
        imported.normalize();
        // Importing stops the core, so no interception is active yet. Keep this machine's
        // remembered proxy/TUN preferences; start_core will honor them on the next start.
        imported.settings.system_proxy = old.system_proxy;
        imported.settings.tun_mode = old.tun_mode;
        imported.settings.start_with_windows = old.start_with_windows;
        self.store.save(&imported)?;
        *self.db.write() = imported.clone();
        self.push_log("info", "app", &format!("已导入备份: {} 个节点，{} 个分组", imported.profiles.len(), imported.groups.len()));
        Ok(imported)
    }

    pub fn open_data_dir(&self) -> Result<(), String> {
        system::open_folder(self.store.data_dir())
    }

    pub fn open_url(&self, url: &str) -> Result<(), String> {
        system::open_url(url)
    }
}

impl Drop for VeyroService {
    fn drop(&mut self) {
        let _ = self.stop_core();
    }
}

fn effective_route_is_proxied(running: bool, system_proxy: bool, tun_mode: bool, route_mode: &str) -> bool {
    running && (system_proxy || tun_mode) && route_mode != "direct"
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn effective_exit_only_uses_proxy_when_traffic_is_actually_intercepted() {
        // Core running alone does not intercept the desktop: the dashboard must show the direct ISP exit.
        assert!(!effective_route_is_proxied(true, false, false, "rule"));
        assert!(!effective_route_is_proxied(false, true, true, "rule"));
        assert!(!effective_route_is_proxied(true, true, false, "direct"));
        assert!(!effective_route_is_proxied(true, false, true, "direct"));
        // System proxy and TUN both intercept traffic; rule/global decide which outbound handles it.
        assert!(effective_route_is_proxied(true, true, false, "rule"));
        assert!(effective_route_is_proxied(true, false, true, "rule"));
        assert!(effective_route_is_proxied(true, true, false, "global"));
        assert!(effective_route_is_proxied(true, false, true, "global"));
    }

    fn synthetic_vless(name: &str) -> String {
        let uri = format!("vless://11111111-1111-4111-8111-111111111111@example.invalid:443?security=tls&type=ws&host=cdn.example.invalid&path=/ws-{name}&sni=cdn.example.invalid#{name}");
        uri
    }

    #[test]
    #[ignore]
    fn diagnostic_live_subscription_fetch() {
        let Some(url) = std::env::var("VEYRO_LIVE_SUB_URL").ok().filter(|s| !s.trim().is_empty()) else {
            eprintln!("VEYRO_LIVE_SUB_URL not set; skipping live probe");
            return;
        };
        match VeyroService::fetch_subscription(&url) {
            Ok(fetched) => {
                let mut protocols = std::collections::BTreeMap::new();
                for profile in &fetched.profiles {
                    *protocols.entry(profile.protocol.as_str()).or_insert(0usize) += 1;
                }
                eprintln!("[live-sub] profiles={} protocols={protocols:?} title_present={} userinfo_present={}", fetched.profiles.len(), !fetched.title.is_empty(), fetched.userinfo.is_some());
            }
            Err(err) => panic!("live subscription fetch failed: {err}"),
        }
    }

    #[test]
    fn service_import_select_export_and_cleanup() {
        let dir = tempdir().unwrap();
        let service = VeyroService::new(Some(dir.path().join("data")), None).unwrap();
        let result = service.import_profiles(&format!("{}\n{}", synthetic_vless("Alpha"), synthetic_vless("Beta")), None);
        assert_eq!(result.imported, 2);
        assert_eq!(result.skipped, 0);
        let db = service.database();
        assert_eq!(db.profiles.len(), 2);
        assert!(db.settings.selected_profile.is_some());
        let selected = db.settings.selected_profile.unwrap();
        service.select_profile(&selected).unwrap();
        let exported = service.export_profiles(Some(vec![selected.clone()]));
        assert_eq!(exported.len(), 1);
        assert!(exported[0].starts_with("vless://"));
        let copy = service.duplicate_profile(&selected).unwrap();
        assert_eq!(service.database().profiles.len(), 3);
        service.delete_profile(&copy.id).unwrap();
        assert_eq!(service.database().profiles.len(), 2);
        let again = service.import_profiles(&synthetic_vless("Alpha"), None);
        assert_eq!(again.imported, 0);
        assert_eq!(again.skipped, 1);
        let backup = service.export_backup().unwrap();
        let restored = service.import_backup(&backup).unwrap();
        assert_eq!(restored.profiles.len(), 2);
    }

    #[test]
    fn reports_missing_node_and_occupies_no_ports_until_start() {
        let dir = tempdir().unwrap();
        let service = VeyroService::new(Some(dir.path().join("data")), None).unwrap();
        assert!(service.start_core().is_err());
        assert!(!service.status().running);
        let mut db = Database::new();
        let mut p = Profile::default();
        p.id = "p1".into();
        p.protocol = Protocol::Hysteria2;
        p.address = "127.0.0.1".into();
        p.password = "x".into();
        db.profiles.push(p);
        db.settings.selected_profile = Some("p1".into());
        db.settings.engine = "xray".into();
        std::fs::write(service.store.store_path(), serde_json::to_string_pretty(&db).unwrap()).unwrap();
        drop(service);
        let service2 = VeyroService::new(Some(dir.path().join("data")), None).unwrap();
        let err = service2.start_core().unwrap_err();
        assert!(err.contains("Xray") || err.contains("内核"), "{err}");
    }

    #[test]
    fn stopped_core_keeps_remembered_tun_but_reports_it_inactive_on_startup() {
        let dir = tempdir().unwrap();
        let data = dir.path().join("data");
        let store = Store::new(data.clone());
        let mut db = Database::new();
        db.settings.tun_mode = true;
        db.settings.auto_start_core = false;
        store.save(&db).unwrap();
        let service = VeyroService::new(Some(data), None).unwrap();
        assert!(service.database().settings.tun_mode, "remembered preference must survive startup");
        let status = service.status();
        assert!(!status.running);
        assert!(!status.tun_mode, "stopped core must report effective TUN as off");
        assert!(!status.system_proxy);
    }

    #[test]
    fn stopped_core_remembers_proxy_switch_without_touching_os_settings() {
        let dir = tempdir().unwrap();
        let service = VeyroService::new(Some(dir.path().join("data")), None).unwrap();
        assert!(!service.status().running);

        let mut proxy = service.database().settings.clone();
        proxy.system_proxy = true;
        let saved = service.update_settings(proxy).expect("stopped core should remember proxy preference");
        assert!(saved.settings.system_proxy);
        let status = service.status();
        assert!(!status.running);
        assert!(!status.system_proxy, "remembered proxy must not be reported as active");
        assert!(!service.proxy_backup_path.exists(), "stopped core must not create a WinINet backup");

        let mut off = service.database().settings.clone();
        off.system_proxy = false;
        let saved = service.update_settings(off).unwrap();
        assert!(!saved.settings.system_proxy);
    }
}
