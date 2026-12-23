use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use veyro_core::VeyroService;

fn runtime_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime")
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

struct UpstreamGuard {
    child: Child,
    _dir: tempfile::TempDir,
}
impl Drop for UpstreamGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Independent SOCKS5 relay built from the bundled sing-box, used only as a synthetic upstream node.
fn spawn_socks_upstream() -> (u16, UpstreamGuard) {
    let bin = runtime_root().join("bin/sing_box");
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("upstream.json");
    let config = format!("{{\"log\":{{\"level\":\"error\"}},\"inbounds\":[{{\"type\":\"socks\",\"tag\":\"socks-in\",\"listen\":\"127.0.0.1\",\"listen_port\":{port}}}],\"outbounds\":[{{\"type\":\"direct\",\"tag\":\"direct\"}}],\"route\":{{\"final\":\"direct\"}}}}");
    fs::write(&config_path, config).unwrap();
    let child = Command::new(bin.join("sing-box.exe"))
        .args(["run", "-c", config_path.to_str().unwrap()])
        .current_dir(&bin)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn upstream sing-box relay");
    // Wait until the relay accepts TCP connections.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        if Instant::now() > deadline {
            panic!("upstream relay did not start on port {port}");
        }
        thread::sleep(Duration::from_millis(40));
    }
    (port, UpstreamGuard { child, _dir: dir })
}

/// Minimal local HTTP origin. The unique body proves the request reached this fixture through Veyro's outbound.
fn spawn_http_target() -> (u16, Arc<AtomicBool>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !stop_flag.load(Ordering::SeqCst) && Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let body = "VEYRO_E2E_OK";
                    let response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\nX-Veyro-Fixture: yes\r\n\r\n{}", body.len(), body);
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(15)),
                Err(_) => break,
            }
        }
    });
    (port, stop, handle)
}

fn run_engine_case(engine: &str) {
    let data = tempfile::tempdir().unwrap();
    let service = VeyroService::new(Some(data.path().join("data")), Some(runtime_root())).unwrap();
    let (target_port, stop_target, target_handle) = spawn_http_target();
    let (upstream_port, _upstream_guard) = spawn_socks_upstream();
    let link = format!("socks5://127.0.0.1:{upstream_port}#Synthetic Local Relay");
    let import = service.import_profiles(&link, None);
    assert_eq!(import.imported, 1, "{:?}", import.errors);
    let client_port = free_port();
    let api_port = free_port();
    let mut settings = service.database().settings.clone();
    settings.engine = engine.to_string();
    settings.client_port = client_port;
    settings.api_port = api_port;
    settings.route_mode = "global".to_string();
    settings.log_level = "warn".to_string();
    service.update_settings(settings).unwrap();
    let status = service.start_core().unwrap_or_else(|err| panic!("{engine} failed to start: {err}\nlogs: {:?}", service.get_logs(Some(20))));
    assert!(status.running, "{engine} should be running");
    assert_eq!(status.engine, engine);
    let mut stream = TcpStream::connect(("127.0.0.1", client_port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let request = format!("GET http://127.0.0.1:{target_port}/health HTTP/1.1\r\nHost: 127.0.0.1:{target_port}\r\nUser-Agent: VeyroTest/1.0\r\nProxy-Connection: close\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut response = Vec::new();
    let mut buf = [0u8; 1024];
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                response.extend_from_slice(&buf[..n]);
                if response.windows(12).any(|w| w == b"VEYRO_E2E_OK") { break; }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&response).to_string();
    if engine == "sing-box" {
        // Give the controller a moment to publish cumulative totals, then verify live traffic sampling.
        std::thread::sleep(Duration::from_millis(180));
        let live = service.status();
        assert!(live.download_total > 0 || live.upload_total > 0, "sing-box traffic totals were not detected: {live:?}; logs={:?}", service.get_logs(Some(20)));
    }
    let stopped = service.stop_core().unwrap();
    assert!(!stopped.running);
    stop_target.store(true, Ordering::SeqCst);
    let _ = target_handle.join();
    assert!(text.contains("200 OK") && text.contains("VEYRO_E2E_OK"), "{engine} forwarding failed; response={text:?}; logs={:?}", service.get_logs(Some(30)));
    assert!(!service.status().running);
}

#[test]
fn end_to_end_sing_box_local_proxy_forwards_via_outbound() {
    if !runtime_root().join("bin/sing_box/sing-box.exe").exists() {
        eprintln!("skip: bundled sing-box unavailable");
        return;
    }
    run_engine_case("sing-box");
}

#[test]
fn end_to_end_xray_local_proxy_forwards_via_outbound() {
    if !runtime_root().join("bin/xray/xray.exe").exists() {
        eprintln!("skip: bundled xray unavailable");
        return;
    }
    run_engine_case("xray");
}

#[test]
fn real_ping_and_speed_probe_use_isolated_core() {
    if !runtime_root().join("bin/sing_box/sing-box.exe").exists() {
        eprintln!("skip: bundled sing-box unavailable");
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let service = VeyroService::new(Some(data.path().join("data")), Some(runtime_root())).unwrap();
    let (target_port, stop_target, target_handle) = spawn_http_target();
    let (upstream_port, _upstream_guard) = spawn_socks_upstream();
    let link = format!("socks5://127.0.0.1:{upstream_port}#Probe Fixture");
    let import = service.import_profiles(&link, None);
    assert_eq!(import.imported, 1, "{:?}", import.errors);
    let id = service.database().settings.selected_profile.expect("selected fixture profile");
    let probe_url = format!("http://127.0.0.1:{target_port}/health");
    std::env::set_var("VEYRO_PING_URL", &probe_url);
    std::env::set_var("VEYRO_SPEED_URL", &probe_url);
    let delay_result = service.test_profile_delay(&id);
    std::env::remove_var("VEYRO_PING_URL");
    std::env::remove_var("VEYRO_SPEED_URL");
    let delay = delay_result.unwrap_or_else(|err| panic!("real ping probe failed: {err}; logs={:?}", service.get_logs(Some(30))));
    assert!(delay > 0);
    assert!(!service.status().running);
    let profile = service.database().profiles.into_iter().find(|p| p.id == id).unwrap();
    assert_eq!(profile.delay_ms, Some(delay));
    assert!(profile.delay_error.is_none());

    // Speed test launches its own isolated core and performs a real ping before downloading.
    std::env::set_var("VEYRO_PING_URL", &probe_url);
    std::env::set_var("VEYRO_SPEED_URL", &probe_url);
    let speed_result = service.test_download_speed(&id);
    std::env::remove_var("VEYRO_PING_URL");
    std::env::remove_var("VEYRO_SPEED_URL");
    stop_target.store(true, Ordering::SeqCst);
    let _ = target_handle.join();
    let mbps = speed_result.unwrap_or_else(|err| panic!("isolated speed probe failed: {err}; logs={:?}", service.get_logs(Some(40))));
    assert!(mbps > 0.0);
    let after = service.database().profiles.into_iter().find(|p| p.id == id).unwrap();
    assert!(after.speed_mbps.unwrap_or(0.0) > 0.0);
    assert!(after.delay_error.is_none());
}
