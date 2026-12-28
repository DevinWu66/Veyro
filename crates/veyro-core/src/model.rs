use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

pub const DEFAULT_GROUP_ID: &str = "default";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Vmess,
    Vless,
    Trojan,
    Shadowsocks,
    Socks,
    Http,
    Hysteria2,
    Tuic,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Protocol::Vmess => "vmess",
            Protocol::Vless => "vless",
            Protocol::Trojan => "trojan",
            Protocol::Shadowsocks => "shadowsocks",
            Protocol::Socks => "socks",
            Protocol::Http => "http",
            Protocol::Hysteria2 => "hysteria2",
            Protocol::Tuic => "tuic",
        }
    }

    pub fn supports_xray(self) -> bool {
        matches!(
            self,
            Protocol::Vmess | Protocol::Vless | Protocol::Trojan | Protocol::Shadowsocks | Protocol::Socks | Protocol::Http
        )
    }

    pub fn default_port(self) -> u16 {
        match self {
            Protocol::Shadowsocks => 8388,
            Protocol::Socks => 1080,
            Protocol::Http => 8080,
            Protocol::Hysteria2 | Protocol::Tuic => 443,
            _ => 443,
        }
    }
}

impl fmt::Display for Protocol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Protocol {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "vmess" => Ok(Protocol::Vmess),
            "vless" => Ok(Protocol::Vless),
            "trojan" => Ok(Protocol::Trojan),
            "ss" | "shadowsocks" => Ok(Protocol::Shadowsocks),
            "socks" | "socks5" | "socks5h" => Ok(Protocol::Socks),
            "http" | "https" => Ok(Protocol::Http),
            "hysteria2" | "hy2" => Ok(Protocol::Hysteria2),
            "tuic" => Ok(Protocol::Tuic),
            other => Err(format!("unsupported protocol: {other}")),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_group")]
    pub group_id: String,
    #[serde(default = "default_protocol")]
    pub protocol: Protocol,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub tls: bool,
    #[serde(default)]
    pub alter_id: u32,
    #[serde(default = "default_security")]
    pub security: String,
    #[serde(default = "default_network")]
    pub network: String,
    #[serde(default)]
    pub header_type: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub service_name: String,
    #[serde(default)]
    pub sni: String,
    #[serde(default)]
    pub alpn: Vec<String>,
    #[serde(default)]
    pub flow: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub public_key: String,
    #[serde(default)]
    pub short_id: String,
    #[serde(default)]
    pub allow_insecure: bool,
    #[serde(default)]
    pub delay_ms: Option<u64>,
    #[serde(default)]
    pub delay_error: Option<String>,
    #[serde(default)]
    pub speed_mbps: Option<f64>,
    #[serde(default)]
    pub delay_updated_at: i64,
    #[serde(default)]
    pub sort: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

fn default_group() -> String {
    DEFAULT_GROUP_ID.to_string()
}
fn default_protocol() -> Protocol {
    Protocol::Vmess
}
fn default_security() -> String {
    "auto".to_string()
}
fn default_network() -> String {
    "tcp".to_string()
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "新节点".to_string(),
            group_id: default_group(),
            protocol: Protocol::Vmess,
            address: String::new(),
            port: 443,
            uuid: String::new(),
            password: String::new(),
            username: String::new(),
            tls: false,
            alter_id: 0,
            security: "auto".to_string(),
            network: "tcp".to_string(),
            header_type: String::new(),
            host: String::new(),
            path: String::new(),
            service_name: String::new(),
            sni: String::new(),
            alpn: Vec::new(),
            flow: String::new(),
            fingerprint: String::new(),
            public_key: String::new(),
            short_id: String::new(),
            allow_insecure: false,
            delay_ms: None,
            delay_error: None,
            speed_mbps: None,
            delay_updated_at: 0,
            sort: 0,
            created_at: 0,
            updated_at: 0,
        }
    }
}

impl Profile {
    pub fn endpoint(&self) -> String {
        if self.address.contains(':') && !self.address.starts_with('[') {
            format!("[{}]:{}", self.address, self.port)
        } else {
            format!("{}:{}", self.address, self.port)
        }
    }

    /// Returns the effective TLS mode for protocols whose model carries TLS metadata.
    /// VMess keeps its cipher in security, so its TLS flag is stored separately.
    pub fn tls_mode(&self) -> Option<&'static str> {
        match self.protocol {
            Protocol::Vmess => if self.tls { Some("tls") } else { None },
            Protocol::Vless => match self.security.as_str() {
                "tls" => Some("tls"),
                "reality" => Some("reality"),
                _ => None,
            },
            Protocol::Trojan => match self.security.as_str() {
                "reality" => Some("reality"),
                "none" => None,
                _ => Some("tls"),
            },
            Protocol::Hysteria2 | Protocol::Tuic => Some("tls"),
            Protocol::Http if self.security == "tls" => Some("tls"),
            _ => None,
        }
    }

    pub fn tls_enabled(&self) -> bool {
        self.tls_mode().is_some()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.address.trim().is_empty() {
            return Err("节点地址不能为空".to_string());
        }
        if self.port == 0 {
            return Err("节点端口必须在 1-65535 之间".to_string());
        }
        if self.address.contains(char::is_whitespace) {
            return Err("节点地址不能包含空白字符".to_string());
        }
        match self.protocol {
            Protocol::Vmess | Protocol::Vless | Protocol::Tuic if self.uuid.trim().is_empty() => {
                return Err("该协议需要 UUID".to_string());
            }
            Protocol::Trojan | Protocol::Shadowsocks | Protocol::Hysteria2 if self.password.is_empty() => {
                return Err("该协议需要密码".to_string());
            }
            _ => {}
        }
        if self.protocol == Protocol::Tuic && self.password.is_empty() {
            return Err("TUIC 需要密码".to_string());
        }
        if self.protocol == Protocol::Vless
            && self.security == "reality"
            && self.public_key.trim().is_empty()
        {
            return Err("VLESS Reality 需要公钥 (pbk)".to_string());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUserInfo {
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub expire: i64,
}

impl SubscriptionUserInfo {
    pub fn used(&self) -> u64 {
        self.upload.saturating_add(self.download)
    }

    pub fn parse_header(value: &str) -> Self {
        let mut info = Self::default();
        for part in value.split(';') {
            let Some((key, raw)) = part.split_once('=') else { continue };
            let val = raw.trim().parse::<u64>().unwrap_or(0);
            match key.trim().to_ascii_lowercase().as_str() {
                "upload" => info.upload = val,
                "download" => info.download = val,
                "total" => info.total = val,
                "expire" => info.expire = val as i64,
                _ => {}
            }
        }
        info
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub name: String,
    #[serde(default = "default_group_kind")]
    pub kind: String,
    #[serde(default)]
    pub url: String,
    #[serde(default = "default_update_interval")]
    pub update_interval_hours: u32,
    #[serde(default)]
    pub last_update: i64,
    #[serde(default)]
    pub userinfo: Option<SubscriptionUserInfo>,
    #[serde(default)]
    pub last_error: String,
}

fn default_group_kind() -> String {
    "subscription".to_string()
}
fn default_update_interval() -> u32 {
    24
}

impl Group {
    pub fn default_group() -> Self {
        Self {
            id: DEFAULT_GROUP_ID.to_string(),
            name: "默认分组".to_string(),
            kind: "default".to_string(),
            url: String::new(),
            update_interval_hours: 0,
            last_update: 0,
            userinfo: None,
            last_error: String::new(),
        }
    }

    pub fn is_default(&self) -> bool {
        self.id == DEFAULT_GROUP_ID || self.kind == "default"
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    #[serde(default = "default_client_port")]
    pub client_port: u16,
    #[serde(default = "default_api_port")]
    pub api_port: u16,
    #[serde(default = "default_route_mode")]
    pub route_mode: String,
    #[serde(default = "default_true")]
    pub bypass_lan: bool,
    #[serde(default = "default_true")]
    pub bypass_cn: bool,
    #[serde(default)]
    pub block_ads: bool,
    #[serde(default)]
    pub custom_direct: Vec<String>,
    #[serde(default)]
    pub custom_block: Vec<String>,
    #[serde(default)]
    pub custom_proxy: Vec<String>,
    #[serde(default)]
    pub tun_mode: bool,
    #[serde(default)]
    pub system_proxy: bool,
    #[serde(default)]
    pub auto_start_core: bool,
    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub animations: bool,
    #[serde(default)]
    pub selected_profile: Option<String>,
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

fn default_theme() -> String {
    "system".to_string()
}
fn default_engine() -> String {
    "sing-box".to_string()
}
fn default_client_port() -> u16 {
    10808
}
fn default_api_port() -> u16 {
    10809
}
fn default_route_mode() -> String {
    "rule".to_string()
}
fn default_true() -> bool {
    true
}
fn default_log_level() -> String {
    "info".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: default_theme(),
            engine: default_engine(),
            client_port: default_client_port(),
            api_port: default_api_port(),
            route_mode: default_route_mode(),
            bypass_lan: true,
            bypass_cn: true,
            block_ads: false,
            custom_direct: Vec::new(),
            custom_block: Vec::new(),
            custom_proxy: Vec::new(),
            tun_mode: false,
            system_proxy: false,
            auto_start_core: false,
            start_with_windows: false,
            minimize_to_tray: true,
            animations: true,
            selected_profile: None,
            log_level: default_log_level(),
        }
    }
}

impl Settings {
    pub fn normalize(&mut self) {
        if !matches!(self.theme.as_str(), "system" | "dark" | "light") {
            self.theme = "system".to_string();
        }
        if !matches!(self.engine.as_str(), "sing-box" | "xray") {
            self.engine = "sing-box".to_string();
        }
        if !matches!(self.route_mode.as_str(), "rule" | "global" | "direct") {
            self.route_mode = "rule".to_string();
        }
        if !matches!(self.log_level.as_str(), "debug" | "info" | "warn" | "error") {
            self.log_level = "info".to_string();
        }
        if self.client_port == 0 {
            self.client_port = default_client_port();
        }
        if self.api_port == 0 {
            self.api_port = default_api_port();
        }
        if self.client_port == self.api_port {
            self.api_port = self.client_port.saturating_add(1);
        }
        self.custom_direct = clean_rules(&self.custom_direct);
        self.custom_block = clean_rules(&self.custom_block);
        self.custom_proxy = clean_rules(&self.custom_proxy);
    }
}

fn clean_rules(items: &[String]) -> Vec<String> {
    let mut result: Vec<String> = items
        .iter()
        .map(|s| s.trim().trim_start_matches("domain:").trim_start_matches("full:").to_string())
        .filter(|s| !s.is_empty() && !s.contains(char::is_whitespace))
        .collect();
    result.sort();
    result.dedup();
    result
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Database {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub settings: Settings,
}

fn default_schema() -> u32 {
    1
}

impl Default for Database {
    fn default() -> Self {
        Self::new()
    }
}

impl Database {
    pub fn new() -> Self {
        Self {
            schema_version: 1,
            profiles: Vec::new(),
            groups: vec![Group::default_group()],
            settings: Settings::default(),
        }
    }

    pub fn normalize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = 1;
        }
        if !self.groups.iter().any(|g| g.id == DEFAULT_GROUP_ID) {
            self.groups.insert(0, Group::default_group());
        }
        self.groups.retain(|g| !g.id.is_empty());
        let valid_groups: std::collections::HashSet<String> = self.groups.iter().map(|g| g.id.clone()).collect();
        for profile in &mut self.profiles {
            if profile.group_id.is_empty() || !valid_groups.contains(&profile.group_id) {
                profile.group_id = DEFAULT_GROUP_ID.to_string();
            }
            if profile.id.is_empty() {
                profile.id = uuid::Uuid::new_v4().to_string();
            }
            if profile.name.trim().is_empty() {
                profile.name = profile.endpoint();
            }
            profile.security = profile.security.to_ascii_lowercase();
            profile.network = profile.network.to_ascii_lowercase();
        }
        if let Some(selected) = &self.settings.selected_profile {
            if !self.profiles.iter().any(|p| &p.id == selected) {
                self.settings.selected_profile = None;
            }
        }
        self.settings.normalize();
    }

    pub fn group_name(&self, id: &str) -> String {
        self.groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "默认分组".to_string())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BinaryInfo {
    pub name: String,
    pub path: String,
    pub version: String,
    pub available: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAvailability {
    pub sing_box: Option<BinaryInfo>,
    pub xray: Option<BinaryInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub app_version: String,
    pub data_dir: String,
    pub runtime_dir: String,
    pub availability: RuntimeAvailability,
    pub db: Database,
    pub status: RuntimeStatus,
    pub os: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub running: bool,
    pub pid: Option<u32>,
    pub uptime_secs: u64,
    pub engine: String,
    pub profile_id: Option<String>,
    pub profile_name: Option<String>,
    /// 当前选中的节点，内核停止时也保留；托盘切换节点后界面据此同步。
    pub selected_profile: Option<String>,
    pub local_port: u16,
    pub api_port: u16,
    pub route_mode: String,
    pub system_proxy: bool,
    pub tun_mode: bool,
    pub upload_speed: u64,
    pub download_speed: u64,
    pub upload_total: u64,
    pub download_total: u64,
    pub last_error: Option<String>,
}

impl RuntimeStatus {
    pub fn idle(settings: &Settings) -> Self {
        Self {
            running: false,
            pid: None,
            uptime_secs: 0,
            engine: settings.engine.clone(),
            profile_id: None,
            profile_name: None,
            selected_profile: settings.selected_profile.clone(),
            local_port: settings.client_port,
            api_port: settings.api_port,
            route_mode: settings.route_mode.clone(),
            // Settings keep the user's remembered preference; a stopped core never intercepts traffic.
            system_proxy: false,
            tun_mode: false,
            upload_speed: 0,
            download_speed: 0,
            upload_total: 0,
            download_total: 0,
            last_error: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub ts: i64,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DelayOutcome {
    pub id: String,
    pub delay_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: usize,
    pub skipped: usize,
    pub names: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExitInfo {
    pub success: bool,
    pub ip: String,
    pub country: String,
    pub country_code: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    pub connection_type: String,
    pub timezone: String,
    pub latitude: f64,
    pub longitude: f64,
    pub via_proxy: bool,
    pub source: String,
    #[serde(default)]
    pub trust_score: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RefreshSubscriptionResult {
    pub group_id: String,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
}
