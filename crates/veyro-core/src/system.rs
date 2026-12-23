use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;

/// Bytes transferred by all active physical network adapters on this computer.
#[derive(Clone, Copy, Debug, Default)]
pub struct NetworkTotals {
    pub received: u64,
    pub sent: u64,
}

/// Snapshot of whole-machine traffic. Speeds are bytes per second.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkSnapshot {
    pub download_speed: u64,
    pub upload_speed: u64,
    pub download_total: u64,
    pub upload_total: u64,
}

/// Whole-machine traffic sampler backed by the Windows IP Helper interface table.
/// Unlike proxy-core counters it stays active when the proxy is stopped and does not
/// depend on the Clash API. Only the adapter deltas are accumulated into this session.
pub struct SystemTraffic {
    previous: Option<(u64, u64, Instant)>,
    snapshot: NetworkSnapshot,
}

impl SystemTraffic {
    pub fn new() -> Self {
        let mut this = Self { previous: None, snapshot: NetworkSnapshot::default() };
        this.sample();
        this
    }

    fn apply_sample(&mut self, totals: NetworkTotals, now: Instant) {
        if let Some((prev_rx, prev_tx, prev_at)) = self.previous {
            let elapsed = now.saturating_duration_since(prev_at).as_secs_f64();
            if elapsed >= 0.05 {
                let rx = totals.received.saturating_sub(prev_rx);
                let tx = totals.sent.saturating_sub(prev_tx);
                self.snapshot.download_speed = (rx as f64 / elapsed).round() as u64;
                self.snapshot.upload_speed = (tx as f64 / elapsed).round() as u64;
                self.snapshot.download_total = self.snapshot.download_total.saturating_add(rx);
                self.snapshot.upload_total = self.snapshot.upload_total.saturating_add(tx);
                self.previous = Some((totals.received, totals.sent, now));
            }
        } else {
            self.previous = Some((totals.received, totals.sent, now));
        }
    }

    pub fn sample(&mut self) {
        let Ok(totals) = system_network_totals() else { return; };
        self.apply_sample(totals, Instant::now());
    }

    pub fn snapshot(&self) -> NetworkSnapshot {
        self.snapshot
    }
}

impl Default for SystemTraffic {
    fn default() -> Self { Self::new() }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProxyBackup {
    pub proxy_enable: Option<u32>,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
}

#[cfg(windows)]
mod imp {
    use super::ProxyBackup;
    use std::ffi::c_void;
    use std::path::Path;
    use winreg::enums::*;
    use winreg::RegKey;

    const INTERNET_SETTINGS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APP_NAME: &str = "Veyro";
    const BYPASS: &str = "<local>;localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*";

    #[link(name = "wininet")]
    extern "system" {
        fn InternetSetOptionW(h_internet: *mut c_void, option: u32, buffer: *mut c_void, length: u32) -> i32;
    }

    fn notify_settings_changed() {
        unsafe {
            // INTERNET_OPTION_SETTINGS_CHANGED = 39, INTERNET_OPTION_REFRESH = 37.
            InternetSetOptionW(std::ptr::null_mut(), 39, std::ptr::null_mut(), 0);
            InternetSetOptionW(std::ptr::null_mut(), 37, std::ptr::null_mut(), 0);
        }
    }

    pub fn read_proxy_state() -> Result<bool, String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(INTERNET_SETTINGS)
            .map_err(|e| format!("读取系统代理设置失败: {e}"))?;
        let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        Ok(enabled != 0)
    }

    fn capture_proxy() -> Result<ProxyBackup, String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(INTERNET_SETTINGS)
            .map_err(|e| format!("读取系统代理备份失败: {e}"))?;
        Ok(ProxyBackup {
            proxy_enable: key.get_value("ProxyEnable").ok(),
            proxy_server: key.get_value("ProxyServer").ok(),
            proxy_override: key.get_value("ProxyOverride").ok(),
            auto_config_url: key.get_value("AutoConfigURL").ok(),
        })
    }

    pub fn enable_system_proxy(port: u16, backup_path: &Path) -> Result<(), String> {
        if !backup_path.exists() {
            let backup = capture_proxy()?;
            let raw = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
            std::fs::write(backup_path, raw).map_err(|e| format!("保存系统代理备份失败: {e}"))?;
        }
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("打开系统代理设置失败: {e}"))?;
        key.set_value("ProxyEnable", &1u32).map_err(|e| format!("设置 ProxyEnable 失败: {e}"))?;
        let server = format!("127.0.0.1:{port}");
        key.set_value("ProxyServer", &server).map_err(|e| format!("设置 ProxyServer 失败: {e}"))?;
        key.set_value("ProxyOverride", &BYPASS).map_err(|e| format!("设置 ProxyOverride 失败: {e}"))?;
        // A PAC URL takes precedence over the static proxy; temporarily remove it, restore on disable.
        let _ = key.delete_value("AutoConfigURL");
        notify_settings_changed();
        Ok(())
    }

    pub fn disable_system_proxy(backup_path: &Path) -> Result<(), String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("打开系统代理设置失败: {e}"))?;
        let backup: Option<ProxyBackup> = std::fs::read_to_string(backup_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        if let Some(backup) = backup {
            match backup.proxy_enable {
                Some(value) => { let _ = key.set_value("ProxyEnable", &value); }
                None => { let _ = key.delete_value("ProxyEnable"); }
            }
            match backup.proxy_server {
                Some(value) => { let _ = key.set_value("ProxyServer", &value); }
                None => { let _ = key.delete_value("ProxyServer"); }
            }
            match backup.proxy_override {
                Some(value) => { let _ = key.set_value("ProxyOverride", &value); }
                None => { let _ = key.delete_value("ProxyOverride"); }
            }
            match backup.auto_config_url {
                Some(value) => { let _ = key.set_value("AutoConfigURL", &value); }
                None => { let _ = key.delete_value("AutoConfigURL"); }
            }
        } else {
            let _ = key.set_value("ProxyEnable", &0u32);
        }
        let _ = std::fs::remove_file(backup_path);
        notify_settings_changed();
        Ok(())
    }

    pub fn set_startup(enabled: bool, exe: &Path) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(RUN_KEY).map_err(|e| format!("打开启动项注册表失败: {e}"))?;
        if enabled {
            let quoted = format!("\"{}\"", exe.display());
            key.set_value(APP_NAME, &quoted).map_err(|e| format!("写入开机启动项失败: {e}"))?;
        } else {
            match key.delete_value(APP_NAME) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("移除开机启动项失败: {e}")),
            }
        }
        Ok(())
    }

    pub fn startup_enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .ok()
            .and_then(|key| key.get_value::<String, _>(APP_NAME).ok())
            .is_some()
    }

    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
    }

    /// Returns whether the current process has an elevated administrator token.
    /// sing-box needs it to create the Wintun adapter.
    pub fn is_elevated() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    /// Sums octet counters from active hardware adapters (WLAN / Ethernet / WWAN).
    /// Loopback, Wintun and virtual filter interfaces are skipped so proxied traffic
    /// is not counted twice. When no physical row is reported (some NDIS drivers),
    /// it falls back to all non-loopback, non-tunnel operational interfaces.
    pub fn system_network_totals() -> Result<super::NetworkTotals, String> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2, MIB_IF_TYPE_LOOPBACK};
        use windows_sys::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NdisMediumLoopback};
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        let status = unsafe { GetIfTable2(&mut table) };
        if status != 0 || table.is_null() {
            return Err(format!("读取系统网卡流量失败（错误码 {status}）"));
        }
        let result = unsafe {
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            let mut physical = (0u128, 0u128, 0usize);
            let mut fallback = (0u128, 0u128);
            for row in rows {
                if row.OperStatus != IfOperStatusUp { continue; }
                let loopback = row.Type == MIB_IF_TYPE_LOOPBACK || row.Type == 131 || row.MediaType == NdisMediumLoopback;
                if loopback { continue; }
                // Lowest bit of InterfaceAndOperStatusFlags is HardwareInterface.
                if row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 {
                    physical.0 += row.InOctets as u128;
                    physical.1 += row.OutOctets as u128;
                    physical.2 += 1;
                } else if row.Type != 131 {
                    fallback.0 += row.InOctets as u128;
                    fallback.1 += row.OutOctets as u128;
                }
            }
            let (rx, tx) = if physical.2 > 0 { (physical.0, physical.1) } else { fallback };
            super::NetworkTotals {
                received: rx.min(u64::MAX as u128) as u64,
                sent: tx.min(u64::MAX as u128) as u64,
            }
        };
        unsafe { FreeMibTable(table as *const c_void) };
        Ok(result)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::ProxyBackup;
    use std::path::Path;

    pub fn read_proxy_state() -> Result<bool, String> { Ok(false) }
    pub fn enable_system_proxy(_port: u16, _backup_path: &Path) -> Result<(), String> {
        Err("系统代理自动设置当前仅支持 Windows".into())
    }
    pub fn disable_system_proxy(_backup_path: &Path) -> Result<(), String> { Ok(()) }
    pub fn set_startup(_enabled: bool, _exe: &Path) -> Result<(), String> {
        Err("开机自启设置当前仅支持 Windows".into())
    }
    pub fn startup_enabled() -> bool { false }
    pub fn is_elevated() -> bool { false }
    pub fn system_network_totals() -> Result<super::NetworkTotals, String> {
        Err("全机网卡流量采样当前仅支持 Windows".into())
    }
}

pub use imp::{disable_system_proxy, enable_system_proxy, is_elevated, read_proxy_state, set_startup, startup_enabled, system_network_totals};

pub fn open_folder(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("打开目录失败: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("当前平台未实现目录打开".into())
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("只允许打开 http/https 链接".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("打开浏览器失败: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("当前平台未实现打开浏览器".into())
    }
}

pub fn os_name() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

pub fn default_data_dir() -> std::path::PathBuf {
    if let Ok(override_dir) = std::env::var("VEYRO_DATA_DIR") {
        if !override_dir.trim().is_empty() {
            return std::path::PathBuf::from(override_dir);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return std::path::PathBuf::from(appdata).join("Veyro");
            }
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return std::path::PathBuf::from(profile).join("AppData").join("Roaming").join("Veyro");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return std::path::PathBuf::from(home).join(".config").join("veyro");
        }
    }
    std::path::PathBuf::from(".veyro-data")
}

// Keep the export used by tests and future platform backends.
pub fn proxy_backup_is_structurally_valid(backup: &ProxyBackup) -> bool {
    backup.proxy_enable.map(|v| v <= 1).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_traffic_uses_counter_deltas_and_accumulates_totals() {
        let start = Instant::now();
        let mut traffic = SystemTraffic::new();
        traffic.previous = None;
        traffic.apply_sample(NetworkTotals { received: 10_000, sent: 5_000 }, start);
        assert_eq!(traffic.snapshot().download_speed, 0, "first sample only establishes a baseline");
        traffic.apply_sample(NetworkTotals { received: 14_096, sent: 6_024 }, start + std::time::Duration::from_secs(2));
        let snapshot = traffic.snapshot();
        assert_eq!(snapshot.download_speed, 2_048);
        assert_eq!(snapshot.upload_speed, 512);
        assert_eq!(snapshot.download_total, 4_096);
        assert_eq!(snapshot.upload_total, 1_024);
        // A counter reset must not underflow or fabricate traffic.
        traffic.apply_sample(NetworkTotals { received: 100, sent: 50 }, start + std::time::Duration::from_secs(4));
        let reset = traffic.snapshot();
        assert_eq!(reset.download_speed, 0);
        assert_eq!(reset.upload_speed, 0);
        assert_eq!(reset.download_total, 4_096);
        assert_eq!(reset.upload_total, 1_024);
    }

    #[cfg(windows)]
    #[test]
    fn windows_ip_helper_returns_machine_totals() {
        let totals = system_network_totals().expect("GetIfTable2 should succeed");
        assert!(totals.received > 0 || totals.sent > 0, "an active Windows session should have adapter traffic");
    }

    #[test]
    fn backup_shape_is_serializable() {
        let backup = ProxyBackup { proxy_enable: Some(1), proxy_server: Some("127.0.0.1:8080".into()), proxy_override: None, auto_config_url: None };
        let raw = serde_json::to_string(&backup).unwrap();
        let restored: ProxyBackup = serde_json::from_str(&raw).unwrap();
        assert_eq!(restored.proxy_server.as_deref(), Some("127.0.0.1:8080"));
        assert!(proxy_backup_is_structurally_valid(&restored));
    }
}
