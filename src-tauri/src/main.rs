#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State};
use veyro_core::model::*;
use veyro_core::window_policy::should_minimize_to_tray;
use veyro_core::VeyroService;

struct AppState(Arc<VeyroService>);
struct IpWebviewState(parking_lot::Mutex<Option<tauri::Webview>>);

#[cfg(windows)]
mod clipboard {
    use std::ffi::c_void;
    use std::ptr::{copy_nonoverlapping, null_mut};

    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 2;
    type Handle = *mut c_void;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn SetClipboardData(format: u32, mem: Handle) -> Handle;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
        fn GlobalLock(mem: Handle) -> *mut c_void;
        fn GlobalUnlock(mem: Handle) -> i32;
        fn GlobalSize(mem: Handle) -> usize;
        fn GlobalFree(mem: Handle) -> Handle;
    }

    pub fn read_text() -> Result<String, String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 { return Ok(String::new()); }
            if OpenClipboard(null_mut()) == 0 { return Err("打开系统剪贴板失败".into()); }
            let result = (|| {
                let handle = GetClipboardData(CF_UNICODETEXT);
                if handle.is_null() { return Err("剪贴板中没有可读取的文本".into()); }
                let ptr = GlobalLock(handle) as *const u16;
                if ptr.is_null() { return Err("读取剪贴板文本失败".into()); }
                let len = GlobalSize(handle) / 2;
                let slice = std::slice::from_raw_parts(ptr, len);
                let end = slice.iter().position(|&c| c == 0).unwrap_or(len);
                let text = String::from_utf16_lossy(&slice[..end]);
                GlobalUnlock(handle);
                Ok(text)
            })();
            CloseClipboard();
            result
        }
    }

    pub fn write_text(text: &str) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if OpenClipboard(null_mut()) == 0 { return Err("打开系统剪贴板失败".into()); }
            let result = (|| {
                if EmptyClipboard() == 0 { return Err("清空系统剪贴板失败".into()); }
                let handle = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
                if handle.is_null() { return Err("分配剪贴板内存失败".into()); }
                let ptr = GlobalLock(handle) as *mut u16;
                if ptr.is_null() { GlobalFree(handle); return Err("写入剪贴板内存失败".into()); }
                copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(handle);
                if SetClipboardData(CF_UNICODETEXT, handle).is_null() {
                    GlobalFree(handle);
                    return Err("写入系统剪贴板失败".into());
                }
                Ok(())
            })();
            CloseClipboard();
            result
        }
    }
}

#[cfg(not(windows))]
mod clipboard {
    pub fn read_text() -> Result<String, String> { Err("剪贴板当前仅支持 Windows".into()) }
    pub fn write_text(_text: &str) -> Result<(), String> { Err("剪贴板当前仅支持 Windows".into()) }
}


#[cfg(windows)]
mod single_instance {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
        fn ShowWindow(hwnd: Handle, command: i32) -> i32;
        fn IsIconic(hwnd: Handle) -> i32;
        fn SetForegroundWindow(hwnd: Handle) -> i32;
    }

    pub struct InstanceGuard(Handle);

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0); }
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn focus_existing_window() {
        let class = wide("Tauri Window");
        let title = wide("Veyro");
        let hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        if hwnd.is_null() {
            return;
        }
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }

    /// Returns `None` when another Veyro process already owns the session mutex.
    /// The second launch restores the existing main window instead of creating another tray icon.
    pub fn acquire() -> Option<InstanceGuard> {
        let name = wide("Local\\Veyro.RustProxyDesktop.SingleInstance");
        let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Some(InstanceGuard(handle));
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe { CloseHandle(handle); }
            focus_existing_window();
            return None;
        }
        Some(InstanceGuard(handle))
    }
}

const IP_PAGE_ENHANCER_SCRIPT: &str = r###"
(function () {
  try {
    var t = localStorage.getItem('veyro_theme') || 'dark';
    localStorage.setItem('theme', t);
    if (t === 'dark' || t === 'light') document.documentElement.setAttribute('data-theme', t);
  } catch (e) {}
})();
(function () {
  'use strict';
  var host = (location.hostname || '').toLowerCase();
  if (host !== 'ip.net.coffee' && !host.endsWith('.ip.net.coffee')) return;
  var STYLE_ID = 'veyro-ip-refresh-style';
  var BUTTON_ID = 'veyro-ip-refresh';
  var css = `
    #veyro-ip-refresh {
      position: absolute; top: 0; right: 36px; width: 28px; height: 28px; margin: 0; padding: 0;
      border: 1px solid var(--border-strong, #444c56); border-radius: 50%;
      background: var(--bg-card, #0b1937); color: var(--text, #e6edf3);
      display: flex; align-items: center; justify-content: center; cursor: pointer;
      box-sizing: border-box; z-index: 101; transition: background 0.15s, transform 0.15s;
      -webkit-tap-highlight-color: transparent;
    }
    #veyro-ip-refresh:hover { background: var(--bg-hover, #15305c); }
    #veyro-ip-refresh:active { transform: scale(0.96); }
    #veyro-ip-refresh svg { display: block; width: 14px; height: 14px; flex: none; stroke: currentColor; transform-origin: 50% 50%; }
    #veyro-ip-refresh.is-refreshing svg { animation: veyro-ip-refresh-spin 0.65s linear infinite; }
    @keyframes veyro-ip-refresh-spin { to { transform: rotate(360deg); } }
    @media (prefers-reduced-motion: reduce) { #veyro-ip-refresh { transition: none; } #veyro-ip-refresh.is-refreshing svg { animation: none; } }
  `;
  function install() {
    if (document.getElementById(BUTTON_ID)) return;
    var paletteWrap = document.getElementById('ts-wrap');
    if (!paletteWrap) return;
    if (!document.getElementById(STYLE_ID)) {
      var style = document.createElement('style');
      style.id = STYLE_ID;
      style.textContent = css;
      (document.head || document.documentElement).appendChild(style);
    }
    var button = document.createElement('button');
    button.id = BUTTON_ID;
    button.type = 'button';
    button.title = '刷新页面';
    button.setAttribute('aria-label', '刷新页面');
    button.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M21 2v6h-6"></path><path d="M3 12a9 9 0 0 1 15-6.7L21 8"></path><path d="M3 22v-6h6"></path><path d="M21 12a9 9 0 0 1-15 6.7L3 16"></path></svg>';
    button.addEventListener('click', function (event) {
      event.preventDefault();
      event.stopPropagation();
      if (button.classList.contains('is-refreshing')) return;
      button.classList.add('is-refreshing');
      button.setAttribute('aria-label', '正在刷新页面');
      window.setTimeout(function () { window.location.reload(); }, 120);
    });
    paletteWrap.appendChild(button);
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', install, { once: true });
  else install();
})();
"###;
fn create_ip_webview(app: &mut tauri::App) -> Result<tauri::Webview, Box<dyn std::error::Error>> {
    let main_window = app.get_window("main").ok_or("缺少 main 主窗口")?;
    let target: tauri::Url = "https://ip.net.coffee/".parse()?;
    let builder = tauri::webview::WebviewBuilder::new("ip-lookup", tauri::WebviewUrl::External(target))
        .initialization_script(IP_PAGE_ENHANCER_SCRIPT)
        .on_navigation(|url| matches!(url.scheme(), "http" | "https"));
    let view = main_window.add_child(builder, tauri::LogicalPosition::new(-12000.0, -12000.0), tauri::LogicalSize::new(24.0, 24.0))?;
    let _ = view.hide();
    Ok(view)
}


async fn background<T, F>(state: &State<'_, AppState>, job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(Arc<VeyroService>) -> Result<T, String> + Send + 'static,
{
    let service = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || job(service))
        .await
        .map_err(|err| format!("后台任务执行失败: {err}"))?
}

#[tauri::command]
async fn get_bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    background(&state, |svc| Ok(svc.bootstrap())).await
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    background(&state, |svc| Ok(svc.status())).await
}

#[tauri::command]
fn get_logs(state: State<'_, AppState>, limit: Option<usize>) -> Vec<LogEntry> {
    state.0.get_logs(limit)
}

#[tauri::command]
fn clear_logs(state: State<'_, AppState>) {
    state.0.clear_logs();
}

#[tauri::command]
async fn start_core(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    background(&state, |svc| svc.start_core()).await
}

#[tauri::command]
async fn stop_core(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    background(&state, |svc| svc.stop_core()).await
}

#[tauri::command]
async fn restart_core(state: State<'_, AppState>) -> Result<RuntimeStatus, String> {
    background(&state, |svc| svc.restart_core()).await
}

#[tauri::command]
async fn select_profile(state: State<'_, AppState>, id: String) -> Result<RuntimeStatus, String> {
    background(&state, move |svc| svc.select_profile(&id)).await
}

#[tauri::command]
async fn save_profile(state: State<'_, AppState>, profile: Profile) -> Result<Profile, String> {
    background(&state, move |svc| svc.upsert_profile(profile)).await
}

#[tauri::command]
async fn delete_profile(state: State<'_, AppState>, id: String) -> Result<RuntimeStatus, String> {
    background(&state, move |svc| svc.delete_profile(&id)).await
}

#[tauri::command]
async fn duplicate_profile(state: State<'_, AppState>, id: String) -> Result<Profile, String> {
    background(&state, move |svc| svc.duplicate_profile(&id)).await
}

#[tauri::command]
async fn import_profiles(state: State<'_, AppState>, text: String, group_id: Option<String>) -> Result<ImportResult, String> {
    background(&state, move |svc| Ok(svc.import_profiles(&text, group_id))).await
}

#[tauri::command]
async fn export_profiles(state: State<'_, AppState>, ids: Option<Vec<String>>) -> Result<Vec<String>, String> {
    background(&state, move |svc| Ok(svc.export_profiles(ids))).await
}

#[tauri::command]
async fn test_profile_delay(state: State<'_, AppState>, id: String) -> Result<u64, String> {
    background(&state, move |svc| svc.test_profile_delay(&id)).await
}

#[tauri::command]
async fn test_delays(state: State<'_, AppState>, ids: Vec<String>) -> Result<Vec<DelayOutcome>, String> {
    background(&state, move |svc| Ok(svc.test_delays(ids))).await
}

#[tauri::command]
async fn test_download_speed(state: State<'_, AppState>, id: String) -> Result<f64, String> {
    background(&state, move |svc| svc.test_download_speed(&id)).await
}

#[tauri::command]
async fn add_subscription(state: State<'_, AppState>, name: Option<String>, url: String) -> Result<Group, String> {
    background(&state, move |svc| svc.add_subscription(name, &url)).await
}

#[tauri::command]
async fn refresh_subscription(state: State<'_, AppState>, group_id: String) -> Result<RefreshSubscriptionResult, String> {
    background(&state, move |svc| svc.refresh_subscription(&group_id)).await
}

#[tauri::command]
async fn refresh_all_subscriptions(state: State<'_, AppState>) -> Result<Vec<RefreshSubscriptionResult>, String> {
    background(&state, |svc| Ok(svc.update_all_subscriptions())).await
}

#[tauri::command]
async fn refresh_subscription_via_proxy(state: State<'_, AppState>, group_id: String) -> Result<RefreshSubscriptionResult, String> {
    background(&state, move |svc| svc.refresh_subscription_via_proxy(&group_id)).await
}

#[tauri::command]
async fn refresh_all_subscriptions_via_proxy(state: State<'_, AppState>) -> Result<Vec<RefreshSubscriptionResult>, String> {
    background(&state, |svc| Ok(svc.update_all_subscriptions_via_proxy())).await
}

#[tauri::command]
async fn clear_server_statistics(state: State<'_, AppState>) -> Result<Database, String> {
    background(&state, |svc| svc.clear_server_statistics()).await
}

#[tauri::command]
async fn open_program_dir(state: State<'_, AppState>) -> Result<(), String> {
    background(&state, |svc| svc.open_program_dir()).await
}

#[tauri::command]
async fn rename_group(state: State<'_, AppState>, id: String, name: String) -> Result<Group, String> {
    background(&state, move |svc| svc.rename_group(&id, &name)).await
}

#[tauri::command]
async fn delete_group(state: State<'_, AppState>, id: String) -> Result<RuntimeStatus, String> {
    background(&state, move |svc| svc.delete_group(&id)).await
}

#[tauri::command]
async fn update_settings(state: State<'_, AppState>, settings: Settings) -> Result<Database, String> {
    background(&state, move |svc| svc.update_settings(settings)).await
}

#[tauri::command]
async fn set_system_proxy(state: State<'_, AppState>, enabled: bool) -> Result<RuntimeStatus, String> {
    background(&state, move |svc| svc.set_system_proxy(enabled)).await
}

#[tauri::command]
async fn sync_tray(app: tauri::AppHandle) -> Result<(), String> {
    let service = app.state::<AppState>().0.clone();
    tauri::async_runtime::spawn_blocking(move || refresh_tray(&app, &service))
        .await
        .map_err(|err| format!("同步托盘菜单失败: {err}"))
}

#[tauri::command]
async fn set_startup(state: State<'_, AppState>, enabled: bool) -> Result<Database, String> {
    background(&state, move |svc| svc.set_startup(enabled)).await
}

#[tauri::command]
async fn fetch_exit_info(state: State<'_, AppState>, prefer_proxy: bool) -> Result<ExitInfo, String> {
    background(&state, move |svc| svc.fetch_exit_info(prefer_proxy)).await
}

#[tauri::command]
async fn fetch_effective_exit_info(state: State<'_, AppState>) -> Result<ExitInfo, String> {
    background(&state, |svc| svc.fetch_effective_exit_info()).await
}

#[tauri::command]
async fn export_backup(state: State<'_, AppState>) -> Result<String, String> {
    background(&state, |svc| svc.export_backup()).await
}

#[tauri::command]
async fn import_backup(state: State<'_, AppState>, raw: String) -> Result<Database, String> {
    background(&state, move |svc| svc.import_backup(&raw)).await
}

#[tauri::command]
async fn open_data_dir(state: State<'_, AppState>) -> Result<(), String> {
    background(&state, |svc| svc.open_data_dir()).await
}

#[tauri::command]
async fn open_url(state: State<'_, AppState>, url: String) -> Result<(), String> {
    background(&state, move |svc| svc.open_url(&url)).await
}

#[tauri::command]
async fn ip_webview_show(state: State<'_, IpWebviewState>, x: f64, y: f64, width: f64, height: f64, theme: String) -> Result<(), String> {
    let guard = state.0.lock();
    let view = guard.as_ref().ok_or_else(|| "内嵌 IP 查询网页尚未就绪".to_string())?;
    view.set_position(tauri::LogicalPosition::new(x.max(0.0), y.max(0.0))).map_err(|e| format!("设置 IP 网页位置失败: {e}"))?;
    view.set_size(tauri::LogicalSize::new(width.max(16.0), height.max(16.0))).map_err(|e| format!("设置 IP 网页尺寸失败: {e}"))?;
    let palette = if theme == "light" { "light" } else { "dark" };
    let script = format!("try{{localStorage.setItem('veyro_theme','{palette}');localStorage.setItem('theme','{palette}');document.documentElement.setAttribute('data-theme','{palette}');}}catch(e){{}}");
    let _ = view.eval(script);
    view.show().map_err(|e| format!("显示 IP 网页失败: {e}"))
}

#[tauri::command]
async fn ip_webview_hide(state: State<'_, IpWebviewState>) -> Result<(), String> {
    if let Some(view) = state.0.lock().as_ref() {
        view.hide().map_err(|e| format!("隐藏 IP 网页失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn ip_webview_refresh(state: State<'_, IpWebviewState>) -> Result<(), String> {
    let guard = state.0.lock();
    let view = guard.as_ref().ok_or_else(|| "内嵌 IP 查询网页尚未就绪".to_string())?;
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let target: tauri::Url = format!("https://ip.net.coffee/?t={millis}").parse().map_err(|e| format!("IP 查询地址无效: {e}"))?;
    view.navigate(target).map_err(|e| format!("刷新 IP 网页失败: {e}"))
}

fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // The hidden IP-lookup child webview makes the main window a multi-webview window.
    // Tauri then omits it from get_webview_window(), while get_window() still resolves it.
    if let Some(window) = app.get_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn tray_label(text: &str) -> String {
    let mut label: String = text.chars().take(46).collect();
    if text.chars().count() > 46 { label.push('…'); }
    // A single & is a Windows menu mnemonic prefix; double it to display node names literally.
    label.replace('&', "&&")
}

const STATE_CHANGED_EVENT: &str = "veyro-state-changed";

/// Live handles to the tray menu items so check marks can follow state changes made from the main UI.
struct TrayHandles {
    proxy: CheckMenuItem<tauri::Wry>,
    route_rule: CheckMenuItem<tauri::Wry>,
    route_global: CheckMenuItem<tauri::Wry>,
    route_direct: CheckMenuItem<tauri::Wry>,
    tun: CheckMenuItem<tauri::Wry>,
    nodes: Vec<(String, CheckMenuItem<tauri::Wry>)>,
    node_signature: Vec<String>,
}

struct TrayState(parking_lot::Mutex<Option<TrayHandles>>);


fn tray_node_signature(db: &Database) -> Vec<String> {
    db.profiles.iter().map(|p| format!("{}\u{1f}{}\u{1f}{}", p.id, p.name, p.protocol)).collect()
}

/// Build a complete tray menu snapshot from the current database.
fn build_tray_menu(app: &tauri::AppHandle, db: &Database) -> tauri::Result<(Menu<tauri::Wry>, TrayHandles)> {
    let settings = &db.settings;
    let show_i = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;

    let proxy_check = CheckMenuItem::with_id(app, "proxy:enable", "启用系统代理", true, settings.system_proxy, None::<&str>)?;
    let proxy_restore = MenuItem::with_id(app, "proxy:restore", "关闭并恢复原始系统代理", true, None::<&str>)?;
    let proxy_menu = Submenu::with_items(app, "系统代理", true, &[&proxy_check, &proxy_restore])?;

    let route_rule = CheckMenuItem::with_id(app, "route:rule", "规则分流", true, settings.route_mode == "rule", None::<&str>)?;
    let route_global = CheckMenuItem::with_id(app, "route:global", "全局代理", true, settings.route_mode == "global", None::<&str>)?;
    let route_direct = CheckMenuItem::with_id(app, "route:direct", "直连", true, settings.route_mode == "direct", None::<&str>)?;
    let route_menu = Submenu::with_items(app, "路由模式", true, &[&route_rule, &route_global, &route_direct])?;

    let tun_check = CheckMenuItem::with_id(app, "tun:toggle", "TUN 虚拟网卡（全局接管）", true, settings.tun_mode, None::<&str>)?;

    let mut node_items: Vec<(String, CheckMenuItem<tauri::Wry>)> = Vec::new();
    for profile in &db.profiles {
        let checked = settings.selected_profile.as_deref() == Some(profile.id.as_str());
        let label = tray_label(&format!("{}  ·  {}", profile.name, profile.protocol));
        let item = CheckMenuItem::with_id(app, format!("profile:{}", profile.id), label, true, checked, None::<&str>)?;
        node_items.push((profile.id.clone(), item));
    }
    let nodes_menu = if node_items.is_empty() {
        let empty = MenuItem::with_id(app, "profile:none", "暂无节点", false, None::<&str>)?;
        let menu = Submenu::new(app, "切换节点", true)?;
        menu.append(&empty)?;
        menu
    } else {
        let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = node_items.iter().map(|(_, item)| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
        Submenu::with_items(app, "切换节点", true, &refs)?
    };

    let sep2 = PredefinedMenuItem::separator(app)?;
    let core_toggle = MenuItem::with_id(app, "core:toggle", "启动 / 停止内核", true, None::<&str>)?;
    let reload_i = MenuItem::with_id(app, "core:reload", "重载配置 / 重启核心", true, None::<&str>)?;
    let update_i = MenuItem::with_id(app, "subs:update", "经代理更新全部订阅", true, None::<&str>)?;
    let import_i = MenuItem::with_id(app, "nodes:import", "从剪贴板导入节点", true, None::<&str>)?;
    let copy_i = MenuItem::with_id(app, "proxy:copy", "复制代理命令", true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItem::with_id(app, "quit", "退出 Veyro", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[
        &show_i, &sep1, &proxy_menu, &route_menu, &tun_check, &nodes_menu, &sep2,
        &core_toggle, &reload_i, &update_i, &import_i, &copy_i, &sep3, &quit_i,
    ])?;
    let handles = TrayHandles {
        proxy: proxy_check,
        route_rule,
        route_global,
        route_direct,
        tun: tun_check,
        nodes: node_items,
        node_signature: tray_node_signature(db),
    };
    Ok((menu, handles))
}

/// Tell every webview that backend state changed outside the UI (tray click, tray-triggered core restart).
fn notify_state_changed(app: &tauri::AppHandle, source: &str, error: Option<&str>) {
    let _ = app.emit(STATE_CHANGED_EVENT, serde_json::json!({ "source": source, "error": error }));
}

/// Re-sync the tray check marks with the service database. Rebuilds the menu only when node rows changed.
fn refresh_tray(app: &tauri::AppHandle, service: &VeyroService) {
    let db = service.database();
    let signature = tray_node_signature(&db);
    let needs_rebuild = {
        let state = app.state::<TrayState>();
        let guard = state.0.lock();
        match guard.as_ref() {
            Some(handles) => handles.node_signature != signature,
            None => true,
        }
    };
    if needs_rebuild {
        match build_tray_menu(app, &db) {
            Ok((menu, handles)) => {
                if let Some(tray) = app.tray_by_id("veyro-tray") {
                    match tray.set_menu(Some(menu)) {
                        Ok(()) => {
                            *app.state::<TrayState>().0.lock() = Some(handles);
                            return;
                        }
                        Err(err) => service.push_log("error", "tray", &format!("重建托盘菜单失败: {err}")),
                    }
                }
            }
            Err(err) => service.push_log("error", "tray", &format!("构建托盘菜单失败: {err}")),
        }
    }
    let state = app.state::<TrayState>();
    let guard = state.0.lock();
    if let Some(handles) = guard.as_ref() {
        let settings = &db.settings;
        let _ = handles.proxy.set_checked(settings.system_proxy);
        let _ = handles.route_rule.set_checked(settings.route_mode == "rule");
        let _ = handles.route_global.set_checked(settings.route_mode == "global");
        let _ = handles.route_direct.set_checked(settings.route_mode == "direct");
        let _ = handles.tun.set_checked(settings.tun_mode);
        for (id, item) in &handles.nodes {
            let _ = item.set_checked(settings.selected_profile.as_deref() == Some(id.as_str()));
        }
    }
}

/// Common completion path for tray actions: sync menu state, log failures, wake the UI and push a snapshot event.
fn finish_tray_action(app: &tauri::AppHandle, service: &VeyroService, source: &str, result: Result<(), String>) {
    refresh_tray(app, service);
    let error = result.err();
    if let Some(err) = &error {
        service.push_log("error", "tray", &format!("{source}: {err}"));
        show_main_window(app);
    }
    notify_state_changed(app, source, error.as_deref());
}

fn handle_tray_menu_event(app: &tauri::AppHandle, id: &str, service: &Arc<VeyroService>) {
    match id {
        "show" => {
            show_main_window(app);
            notify_state_changed(app, "show", None);
        }
        "quit" => {
            let _ = service.stop_core();
            app.exit(0);
        }
        "proxy:enable" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let next = !svc.database().settings.system_proxy;
                let result = svc.set_system_proxy(next).map(|_| ());
                finish_tray_action(&handle, &svc, "切换系统代理", result);
            });
        }
        "proxy:restore" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let result = if svc.database().settings.system_proxy { svc.set_system_proxy(false).map(|_| ()) } else { Ok(()) };
                finish_tray_action(&handle, &svc, "恢复系统代理", result);
            });
        }
        "route:rule" | "route:global" | "route:direct" => {
            let mode = id.split(':').nth(1).unwrap_or("rule").to_string();
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let mut next = svc.database().settings.clone();
                next.route_mode = mode;
                let result = svc.update_settings(next).map(|_| ());
                finish_tray_action(&handle, &svc, "切换路由模式", result);
            });
        }
        "tun:toggle" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let mut next = svc.database().settings.clone();
                next.tun_mode = !next.tun_mode;
                let result = svc.update_settings(next).map(|_| ());
                finish_tray_action(&handle, &svc, "切换 TUN 模式", result);
            });
        }
        "core:toggle" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let result = if svc.status().running { svc.stop_core().map(|_| ()) } else { svc.start_core().map(|_| ()) };
                finish_tray_action(&handle, &svc, "启停内核", result);
            });
        }
        "core:reload" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let result = svc.restart_core().map(|_| ());
                finish_tray_action(&handle, &svc, "重载配置", result);
            });
        }
        "subs:update" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                let _ = svc.update_all_subscriptions_via_proxy();
                let failures: Vec<String> = svc.database().groups.iter()
                    .filter(|g| g.kind != "default" && g.id != "default" && !g.last_error.is_empty())
                    .map(|g| format!("{}: {}", g.name, g.last_error))
                    .collect();
                refresh_tray(&handle, &svc);
                if !failures.is_empty() {
                    svc.push_log("warn", "tray", &format!("经代理更新全部订阅部分失败: {}", failures.join("；")));
                }
                notify_state_changed(&handle, "更新全部订阅", failures.first().map(String::as_str));
            });
        }
        "nodes:import" => {
            let svc = service.clone();
            let handle = app.clone();
            std::thread::spawn(move || {
                match clipboard::read_text() {
                    Ok(text) if !text.trim().is_empty() => {
                        let result = svc.import_profiles(&text, None);
                        refresh_tray(&handle, &svc);
                        let first_error = result.errors.first().cloned();
                        if !result.errors.is_empty() {
                            svc.push_log("error", "tray", &format!("从剪贴板导入节点: {}", result.errors.join(" | ")));
                        }
                        if result.imported > 0 || !result.errors.is_empty() {
                            show_main_window(&handle);
                        }
                        notify_state_changed(&handle, "从剪贴板导入节点", first_error.as_deref());
                    }
                    Ok(_) => {
                        svc.push_log("warn", "tray", "从剪贴板导入节点: 剪贴板为空");
                        notify_state_changed(&handle, "从剪贴板导入节点", Some("剪贴板中没有可导入的节点文本"));
                    }
                    Err(err) => {
                        svc.push_log("error", "tray", &format!("从剪贴板导入节点: {err}"));
                        show_main_window(&handle);
                        notify_state_changed(&handle, "从剪贴板导入节点", Some(err.as_str()));
                    }
                }
            });
        }
        "proxy:copy" => {
            let port = service.database().settings.client_port;
            let command = format!("$env:HTTP_PROXY='http://127.0.0.1:{port}'; $env:HTTPS_PROXY='http://127.0.0.1:{port}'; $env:ALL_PROXY='socks5h://127.0.0.1:{port}'");
            if let Err(err) = clipboard::write_text(&command) {
                service.push_log("error", "tray", &format!("复制代理命令: {err}"));
                notify_state_changed(app, "复制代理命令", Some(err.as_str()));
            }
        }
        _ => {
            if let Some(profile_id) = id.strip_prefix("profile:") {
                let exists = service.database().profiles.iter().any(|p| p.id == profile_id);
                if exists {
                    let pid = profile_id.to_string();
                    let svc = service.clone();
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        let result = svc.select_profile(&pid).map(|_| ());
                        finish_tray_action(&handle, &svc, "切换节点", result);
                    });
                }
            }
        }
    }
}

fn setup_tray(app: &mut tauri::App, service: Arc<VeyroService>) -> Result<(), Box<dyn std::error::Error>> {
    let db = service.database();
    let (menu, handles) = build_tray_menu(app.handle(), &db)?;
    let _ = app.manage(TrayState(parking_lot::Mutex::new(Some(handles))));
    let icon = app.default_window_icon().cloned().ok_or("缺少应用图标")?;
    TrayIconBuilder::with_id("veyro-tray")
        .icon(icon)
        .tooltip("Veyro · Rust Proxy Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            handle_tray_menu_event(app, event.id().as_ref(), &service);
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main_window(tray.app_handle());
                notify_state_changed(tray.app_handle(), "show", None);
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    #[cfg(windows)]
    let _instance_guard = match single_instance::acquire() {
        Some(guard) => guard,
        None => return,
    };
    let service = Arc::new(VeyroService::new(None, None).expect("Veyro service initialization failed"));
    let setup_service = service.clone();
    let exit_service = service.clone();
    let close_service = service.clone();
    let app = tauri::Builder::default()
        .manage(AppState(service))
        .on_window_event(move |window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let minimize = close_service.database().settings.minimize_to_tray;
                if should_minimize_to_tray(window.label(), minimize) {
                    api.prevent_close();
                    if let Err(err) = window.hide() {
                        eprintln!("Veyro hide to tray error: {err}");
                    }
                }
            }
        })
        .setup(move |app| {
            setup_tray(app, setup_service.clone())?;
            match create_ip_webview(app) {
                Ok(view) => { app.manage(IpWebviewState(parking_lot::Mutex::new(Some(view)))); }
                Err(err) => {
                    eprintln!("Veyro embedded IP lookup initialization failed: {err}");
                    app.manage(IpWebviewState(parking_lot::Mutex::new(None)));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            get_status,
            get_logs,
            clear_logs,
            ip_webview_show,
            ip_webview_hide,
            ip_webview_refresh,
            start_core,
            stop_core,
            restart_core,
            select_profile,
            save_profile,
            delete_profile,
            duplicate_profile,
            import_profiles,
            export_profiles,
            test_profile_delay,
            test_delays,
            test_download_speed,
            add_subscription,
            refresh_subscription,
            refresh_all_subscriptions,
            refresh_subscription_via_proxy,
            refresh_all_subscriptions_via_proxy,
            clear_server_statistics,
            open_program_dir,
            rename_group,
            delete_group,
            update_settings,
            sync_tray,
            set_system_proxy,
            set_startup,
            fetch_exit_info,
            fetch_effective_exit_info,
            export_backup,
            import_backup,
            open_data_dir,
            open_url
        ])
        .build(tauri::generate_context!())
        .expect("error while building Veyro");
    app.run(move |_app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            let _ = exit_service.stop_core();
        }
    });
}
