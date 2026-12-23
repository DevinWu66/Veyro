use std::path::{Path, PathBuf};
use std::process::Command;
use veyro_core::config::{build_sing_box_config, build_xray_config};
use veyro_core::model::{Profile, Protocol, Settings};

fn runtime_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime/bin")
}

fn base(protocol: Protocol) -> Profile {
    let mut p = Profile::default();
    p.protocol = protocol;
    p.address = "example.invalid".to_string();
    p.port = 443;
    p.uuid = "11111111-1111-4111-8111-111111111111".to_string();
    p.password = "synthetic-password".to_string();
    p.sni = "edge.example.invalid".to_string();
    p.network = "tcp".to_string();
    match protocol {
        Protocol::Vmess => { p.security = "auto".into(); p.tls = true; }
        Protocol::Vless => { p.security = "tls".into(); }
        Protocol::Trojan => { p.security = "tls".into(); }
        Protocol::Shadowsocks => { p.security = "aes-256-gcm".into(); }
        Protocol::Socks | Protocol::Http => { p.username = "user".into(); }
        Protocol::Hysteria2 | Protocol::Tuic => {}
    }
    p
}

fn run_check(exe: &Path, args: &[&str], cwd: &Path, label: &str) -> Result<(), String> {
    let output = Command::new(exe).args(args).current_dir(cwd).env("XRAY_LOCATION_ASSET", cwd).output().map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{label} failed ({}):\nstdout: {}\nstderr: {}", output.status, String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

#[test]
fn bundled_sing_box_accepts_generated_configs() {
    let bin = runtime_bin();
    let exe = bin.join("sing_box/sing-box.exe");
    if !exe.exists() {
        eprintln!("skip: bundled sing-box is not present");
        return;
    }
    let mut settings = Settings::default();
    settings.block_ads = true;
    settings.bypass_cn = true;
    settings.custom_direct = vec!["intranet.example".into(), "10.20.0.0/16".into()];
    for protocol in [Protocol::Vmess, Protocol::Vless, Protocol::Trojan, Protocol::Shadowsocks, Protocol::Socks, Protocol::Http, Protocol::Hysteria2, Protocol::Tuic] {
        let profile = base(protocol);
        let cfg = build_sing_box_config(&profile, &settings, &bin).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, cfg).unwrap();
        run_check(&exe, &["check", "-c", path.to_str().unwrap()], &bin, &format!("sing-box {protocol}")).unwrap();
    }
    let mut reality = base(Protocol::Vless);
    reality.security = "reality".into();
    reality.port = 443;
    reality.flow = "xtls-rprx-vision".into();
    reality.fingerprint = "chrome".into();
    reality.public_key = "CgVPG2llJ1RPu4zw9EIZZ4LKb4vTNr3tdEKrgZBfTnw".into();
    reality.short_id = "a1b2".into();
    reality.network = "grpc".into();
    reality.service_name = "grpc-svc".into();
    let cfg = build_sing_box_config(&reality, &settings, &bin).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, cfg).unwrap();
    run_check(&exe, &["check", "-c", path.to_str().unwrap()], &bin, "sing-box reality").unwrap();
    settings.tun_mode = true;
    let cfg = build_sing_box_config(&base(Protocol::Vless), &settings, &bin).unwrap();
    std::fs::write(&path, cfg).unwrap();
    run_check(&exe, &["check", "-c", path.to_str().unwrap()], &bin, "sing-box tun").unwrap();
}

#[test]
fn bundled_xray_accepts_generated_configs() {
    let bin = runtime_bin();
    let exe = bin.join("xray/xray.exe");
    if !exe.exists() {
        eprintln!("skip: bundled xray is not present");
        return;
    }
    let settings = Settings::default();
    for protocol in [Protocol::Vmess, Protocol::Vless, Protocol::Trojan, Protocol::Shadowsocks, Protocol::Socks, Protocol::Http] {
        let profile = base(protocol);
        let cfg = build_xray_config(&profile, &settings, &bin).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, cfg).unwrap();
        let status = Command::new(&exe).args(["run", "-test", "-c", path.to_str().unwrap()]).current_dir(&bin).env("XRAY_LOCATION_ASSET", &bin).output().unwrap();
        if !status.status.success() {
            panic!("xray {protocol} check failed:\nstdout: {}\nstderr: {}", String::from_utf8_lossy(&status.stdout), String::from_utf8_lossy(&status.stderr));
        }
    }
    let mut reality = base(Protocol::Vless);
    reality.security = "reality".into();
    reality.flow = "xtls-rprx-vision".into();
    reality.fingerprint = "chrome".into();
    reality.public_key = "CgVPG2llJ1RPu4zw9EIZZ4LKb4vTNr3tdEKrgZBfTnw".into();
    reality.short_id = "a1b2".into();
    let cfg = build_xray_config(&reality, &settings, &bin).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    std::fs::write(&path, cfg).unwrap();
    let out = Command::new(&exe).args(["run", "-test", "-c", path.to_str().unwrap()]).current_dir(&bin).env("XRAY_LOCATION_ASSET", &bin).output().unwrap();
    assert!(out.status.success(), "xray reality check failed: {}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
