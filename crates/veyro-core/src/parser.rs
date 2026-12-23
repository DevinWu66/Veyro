use crate::model::{Profile, Protocol};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use std::str::FromStr;
use url::Url;

#[derive(Debug, Default)]
pub struct ShareParseOutcome {
    pub profiles: Vec<Profile>,
    pub errors: Vec<String>,
}

pub fn decode_b64_any(value: &str) -> Option<Vec<u8>> {
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let trimmed = compact.trim_end_matches('=').trim();
    if trimmed.is_empty() {
        return None;
    }
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .or_else(|_| URL_SAFE.decode(&compact))
        .or_else(|_| STANDARD.decode(&compact))
        .ok()
}

fn decoded(value: &str) -> String {
    percent_decode_str(value).decode_utf8_lossy().into_owned()
}

fn decode_b64_text(value: &str) -> Option<String> {
    decode_b64_any(value).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_string())
}

fn clean_host(host: &str) -> String {
    host.trim().trim_start_matches('[').trim_end_matches(']').to_string()
}

fn default_name(profile: &Profile) -> String {
    profile.endpoint()
}

fn finish(mut profile: Profile) -> Profile {
    if profile.name.trim().is_empty() {
        profile.name = default_name(&profile);
    }
    profile.name = profile.name.trim().trim_start_matches('#').trim().to_string();
    profile.address = clean_host(&profile.address);
    profile.security = profile.security.trim().to_ascii_lowercase();
    profile.network = profile.network.trim().to_ascii_lowercase();
    if profile.network.is_empty() {
        profile.network = "tcp".to_string();
    }
    if profile.path.is_empty() && profile.network == "ws" {
        profile.path = "/".to_string();
    }
    profile
}

fn query_values(url: &Url) -> std::collections::HashMap<String, String> {
    url.query_pairs()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into_owned()))
        .collect()
}

fn truthy(value: Option<&String>) -> bool {
    matches!(value.map(String::as_str), Some("1" | "true" | "True" | "TRUE"))
}

pub fn parse_uri(raw: &str) -> Result<Profile, String> {
    let line = raw.trim().trim_start_matches('\u{feff}');
    if line.is_empty() {
        return Err("空链接".to_string());
    }
    let scheme_end = line.find("://").ok_or_else(|| "不是受支持的分享链接".to_string())?;
    let scheme = line[..scheme_end].to_ascii_lowercase();
    match scheme.as_str() {
        "vmess" => parse_vmess(line),
        "vless" => parse_vless(line),
        "trojan" => parse_trojan(line),
        "ss" => parse_shadowsocks(line),
        "socks" | "socks5" | "socks5h" | "socks4" => parse_socks_http(line, Protocol::Socks),
        "http" | "https" => parse_socks_http(line, Protocol::Http),
        "hysteria2" | "hy2" => parse_hysteria2(line),
        "tuic" => parse_tuic(line),
        _ => Err(format!("不支持的协议: {scheme}")),
    }
}

fn parse_vmess(line: &str) -> Result<Profile, String> {
    let body = &line["vmess://".len()..];
    let body = body.split('#').next().unwrap_or(body).trim();
    let bytes = decode_b64_any(body).ok_or_else(|| "VMess 链接的 Base64 内容无效".to_string())?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|e| format!("VMess JSON 无效: {e}"))?;
    let text = |key: &str| -> String {
        match value.get(key) {
            Some(Value::String(s)) => s.trim().to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        }
    };
    let address = text("add");
    if address.is_empty() {
        return Err("VMess 节点缺少地址".to_string());
    }
    let port_raw = text("port");
    let port: u16 = port_raw.parse().map_err(|_| format!("VMess 端口无效: {port_raw}"))?;
    let tls_mode = text("tls");
    let has_tls = matches!(tls_mode.as_str(), "tls" | "reality");
    let scy = text("scy");
    let cipher = if scy.is_empty() { "auto".to_string() } else { scy };
    let alpn = text("alpn").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let network = text("net");
    let mut profile = Profile {
        name: text("ps"),
        protocol: Protocol::Vmess,
        address,
        port,
        uuid: text("id"),
        alter_id: text("aid").parse().unwrap_or(0),
        security: cipher,
        network: if network.is_empty() { "tcp".to_string() } else { network },
        header_type: text("type"),
        host: text("host"),
        path: text("path"),
        sni: text("sni"),
        alpn,
        fingerprint: text("fp"),
        public_key: text("pbk"),
        short_id: text("sid"),
        tls: has_tls,
        allow_insecure: text("allowInsecure") == "1" || text("allowInsecure") == "true",
        ..Profile::default()
    };
    if profile.sni.is_empty() && !profile.host.is_empty() {
        profile.sni = profile.host.clone();
    }
    if let Some(Value::Bool(true)) = value.get("tls_allow_insecure") {
        profile.allow_insecure = true;
    }
    Ok(finish(profile))
}

fn parse_vless(line: &str) -> Result<Profile, String> {
    let url = Url::parse(line).map_err(|e| format!("VLESS 链接无效: {e}"))?;
    let host = url.host_str().ok_or_else(|| "VLESS 缺少主机".to_string())?.to_string();
    let port = url.port().unwrap_or(443);
    let uuid = decoded(url.username());
    if uuid.is_empty() {
        return Err("VLESS 缺少 UUID".to_string());
    }
    let q = query_values(&url);
    let network = q.get("type").cloned().unwrap_or_else(|| "tcp".to_string());
    let network = if network == "http" { "h2".to_string() } else { network };
    let security = q.get("security").cloned().unwrap_or_else(|| "none".to_string());
    let alpn = q.get("alpn").map(|s| s.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()).unwrap_or_default();
    let profile = Profile {
        name: decoded(url.fragment().unwrap_or("")),
        protocol: Protocol::Vless,
        address: host,
        port,
        uuid,
        security,
        network,
        host: q.get("host").cloned().unwrap_or_default(),
        path: q.get("path").cloned().unwrap_or_default(),
        service_name: q.get("servicename").or_else(|| q.get("serviceName")).cloned().unwrap_or_default(),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().unwrap_or_default(),
        alpn,
        flow: q.get("flow").cloned().unwrap_or_default(),
        fingerprint: q.get("fp").cloned().unwrap_or_default(),
        public_key: q.get("pbk").cloned().unwrap_or_default(),
        short_id: q.get("sid").cloned().unwrap_or_default(),
        allow_insecure: truthy(q.get("allowinsecure").or_else(|| q.get("insecure"))),
        header_type: q.get("headertype").cloned().unwrap_or_default(),
        ..Profile::default()
    };
    Ok(finish(profile))
}

fn parse_trojan(line: &str) -> Result<Profile, String> {
    let url = Url::parse(line).map_err(|e| format!("Trojan 链接无效: {e}"))?;
    let host = url.host_str().ok_or_else(|| "Trojan 缺少主机".to_string())?.to_string();
    let port = url.port().unwrap_or(443);
    let password = decoded(url.username());
    if password.is_empty() {
        return Err("Trojan 缺少密码".to_string());
    }
    let q = query_values(&url);
    let security = match q.get("security").map(String::as_str) {
        Some("reality") => "reality",
        Some("none") => "none",
        _ => "tls",
    };
    let network = q.get("type").cloned().unwrap_or_else(|| "tcp".to_string());
    let network = if network == "http" { "h2".to_string() } else { network };
    let alpn = q.get("alpn").map(|s| s.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()).unwrap_or_default();
    let profile = Profile {
        name: decoded(url.fragment().unwrap_or("")),
        protocol: Protocol::Trojan,
        address: host,
        port,
        password,
        security: security.to_string(),
        network,
        host: q.get("host").cloned().unwrap_or_default(),
        path: q.get("path").cloned().unwrap_or_default(),
        service_name: q.get("servicename").or_else(|| q.get("serviceName")).cloned().unwrap_or_default(),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().unwrap_or_default(),
        alpn,
        flow: q.get("flow").cloned().unwrap_or_default(),
        fingerprint: q.get("fp").cloned().unwrap_or_default(),
        public_key: q.get("pbk").cloned().unwrap_or_default(),
        short_id: q.get("sid").cloned().unwrap_or_default(),
        allow_insecure: truthy(q.get("allowinsecure").or_else(|| q.get("insecure"))),
        header_type: q.get("headertype").cloned().unwrap_or_default(),
        ..Profile::default()
    };
    Ok(finish(profile))
}

fn split_host_port(endpoint: &str) -> Result<(String, u16), String> {
    let endpoint = endpoint.trim().trim_end_matches('/');
    if let Some(rest) = endpoint.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').ok_or_else(|| "IPv6 地址格式无效".to_string())?;
        let port = tail.strip_prefix(':').ok_or_else(|| "缺少端口".to_string())?.parse::<u16>().map_err(|_| "端口无效".to_string())?;
        return Ok((host.to_string(), port));
    }
    let (host, port_raw) = endpoint.rsplit_once(':').ok_or_else(|| "缺少端口".to_string())?;
    let port = port_raw.parse::<u16>().map_err(|_| "端口无效".to_string())?;
    Ok((host.to_string(), port))
}

fn parse_shadowsocks(line: &str) -> Result<Profile, String> {
    let body = &line["ss://".len()..];
    let (body, fragment) = match body.split_once('#') {
        Some((b, f)) => (b, decoded(f)),
        None => (body, String::new()),
    };
    let body = body.split('?').next().unwrap_or(body).trim().trim_end_matches('/');
    let (userinfo_raw, endpoint) = match body.rsplit_once('@') {
        Some((u, e)) => (u.to_string(), e.to_string()),
        None => {
            let decoded_full = decode_b64_text(body).ok_or_else(|| "Shadowsocks 链接格式无效".to_string())?;
            let (u, e) = decoded_full.rsplit_once('@').ok_or_else(|| "Shadowsocks 链接缺少服务器".to_string())?;
            (u.to_string(), e.to_string())
        }
    };
    let (host, port) = split_host_port(endpoint.trim_start_matches("//"))?;
    let userinfo = if userinfo_raw.contains(':') {
        decoded(&userinfo_raw)
    } else {
        decode_b64_text(&userinfo_raw).unwrap_or_else(|| decoded(&userinfo_raw))
    };
    let (method, password) = userinfo.split_once(':').ok_or_else(|| "Shadowsocks 缺少加密方式或密码".to_string())?;
    if method.trim().is_empty() || password.is_empty() {
        return Err("Shadowsocks 凭据无效".to_string());
    }
    let profile = Profile {
        name: fragment,
        protocol: Protocol::Shadowsocks,
        address: host,
        port,
        security: method.trim().to_ascii_lowercase(),
        password: password.to_string(),
        network: "tcp".to_string(),
        ..Profile::default()
    };
    Ok(finish(profile))
}

fn parse_socks_http(line: &str, protocol: Protocol) -> Result<Profile, String> {
    let url = Url::parse(line).map_err(|e| format!("代理链接无效: {e}"))?;
    let host = url.host_str().ok_or_else(|| "链接缺少主机".to_string())?.to_string();
    let port = url.port().unwrap_or_else(|| protocol.default_port());
    let mut username = decoded(url.username());
    let mut password = decoded(url.password().unwrap_or(""));
    if password.is_empty() && matches!(protocol, Protocol::Socks) && !username.is_empty() && !username.contains(':') {
        if let Some(decoded_pair) = decode_b64_text(&username.replace(' ', "+")) {
            if let Some((u, p)) = decoded_pair.split_once(':') {
                username = u.to_string();
                password = p.to_string();
            }
        }
    }
    let tls = url.scheme() == "https";
    let profile = Profile {
        name: decoded(url.fragment().unwrap_or("")),
        protocol,
        address: host,
        port,
        username,
        password,
        security: if tls { "tls".to_string() } else { "none".to_string() },
        network: "tcp".to_string(),
        ..Profile::default()
    };
    Ok(finish(profile))
}

fn parse_hysteria2(line: &str) -> Result<Profile, String> {
    let url = Url::parse(line).map_err(|e| format!("Hysteria2 链接无效: {e}"))?;
    let host = url.host_str().ok_or_else(|| "Hysteria2 缺少主机".to_string())?.to_string();
    let port = url.port().unwrap_or(443);
    let mut password = decoded(url.username());
    if !url.password().unwrap_or("").is_empty() {
        password = format!("{}:{}", password, decoded(url.password().unwrap_or("")));
    }
    if password.is_empty() {
        return Err("Hysteria2 缺少认证密码".to_string());
    }
    let q = query_values(&url);
    let profile = Profile {
        name: decoded(url.fragment().unwrap_or("")),
        protocol: Protocol::Hysteria2,
        address: host,
        port,
        password,
        security: "tls".to_string(),
        network: "tcp".to_string(),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().unwrap_or_default(),
        alpn: q.get("alpn").map(|s| s.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()).unwrap_or_default(),
        allow_insecure: truthy(q.get("insecure").or_else(|| q.get("allowinsecure"))),
        ..Profile::default()
    };
    Ok(finish(profile))
}

fn parse_tuic(line: &str) -> Result<Profile, String> {
    let url = Url::parse(line).map_err(|e| format!("TUIC 链接无效: {e}"))?;
    let host = url.host_str().ok_or_else(|| "TUIC 缺少主机".to_string())?.to_string();
    let port = url.port().unwrap_or(443);
    let uuid = decoded(url.username());
    let password = decoded(url.password().unwrap_or(""));
    if uuid.is_empty() || password.is_empty() {
        return Err("TUIC 链接需要 UUID 和密码".to_string());
    }
    let q = query_values(&url);
    let profile = Profile {
        name: decoded(url.fragment().unwrap_or("")),
        protocol: Protocol::Tuic,
        address: host,
        port,
        uuid,
        password,
        security: "tls".to_string(),
        network: "tcp".to_string(),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().unwrap_or_default(),
        alpn: q.get("alpn").map(|s| s.split(',').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect()).unwrap_or_default(),
        allow_insecure: truthy(q.get("allow_insecure").or_else(|| q.get("insecure"))),
        ..Profile::default()
    };
    Ok(finish(profile))
}

pub fn parse_shares(input: &str) -> ShareParseOutcome {
    let mut outcome = ShareParseOutcome::default();
    let trimmed = input.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        outcome.errors.push("输入内容为空".to_string());
        return outcome;
    }
    let mut working = trimmed.to_string();
    if !working.contains("://") {
        if let Some(decoded_text) = decode_b64_text(&working) {
            if decoded_text.contains("://") {
                working = decoded_text;
            }
        }
    }
    for raw in working.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || !line.contains("://") {
            continue;
        }
        match parse_uri(line) {
            Ok(profile) => outcome.profiles.push(profile),
            Err(err) => outcome.errors.push(format!("{}…: {err}", line.chars().take(36).collect::<String>())),
        }
    }
    if outcome.profiles.is_empty() && outcome.errors.is_empty() {
        outcome.errors.push("未找到受支持的节点链接".to_string());
    }
    outcome
}

fn query_string(pairs: &[(&str, String)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        if !value.is_empty() {
            serializer.append_pair(key, value);
        }
    }
    serializer.finish()
}

fn encoded_name(profile: &Profile) -> String {
    utf8_percent_encode(&profile.name, NON_ALPHANUMERIC).to_string()
}

pub fn export_uri(profile: &Profile) -> String {
    let name = encoded_name(profile);
    match profile.protocol {
        Protocol::Vmess => {
            let tls = if profile.tls_mode().is_some() { "tls" } else { "" };
            let mut obj = serde_json::Map::new();
            obj.insert("v".to_string(), json!("2"));
            obj.insert("ps".to_string(), json!(profile.name));
            obj.insert("add".to_string(), json!(profile.address));
            obj.insert("port".to_string(), json!(profile.port.to_string()));
            obj.insert("id".to_string(), json!(profile.uuid));
            obj.insert("aid".to_string(), json!(profile.alter_id.to_string()));
            obj.insert("scy".to_string(), json!(profile.security));
            obj.insert("net".to_string(), json!(profile.network));
            obj.insert("type".to_string(), json!(profile.header_type));
            obj.insert("host".to_string(), json!(profile.host.clone()));
            obj.insert("path".to_string(), json!(profile.path.clone()));
            obj.insert("tls".to_string(), json!(tls));
            obj.insert("sni".to_string(), json!(profile.sni.clone()));
            obj.insert("alpn".to_string(), json!(profile.alpn.join(",")));
            obj.insert("fp".to_string(), json!(profile.fingerprint.clone()));
            let raw = serde_json::to_string(&Value::Object(obj)).unwrap_or_default();
            format!("vmess://{}", STANDARD.encode(raw.as_bytes()))
        }
        Protocol::Vless => {
            let query = query_string(&[
                ("encryption", "none".to_string()),
                ("security", profile.security.clone()),
                ("type", profile.network.clone()),
                ("host", profile.host.clone()),
                ("path", profile.path.clone()),
                ("serviceName", profile.service_name.clone()),
                ("sni", profile.sni.clone()),
                ("alpn", profile.alpn.join(",")),
                ("flow", profile.flow.clone()),
                ("fp", profile.fingerprint.clone()),
                ("pbk", profile.public_key.clone()),
                ("sid", profile.short_id.clone()),
                ("allowInsecure", if profile.allow_insecure { "1".into() } else { "".into() }),
            ]);
            format!("vless://{}@{}?{}#{}", utf8_percent_encode(&profile.uuid, NON_ALPHANUMERIC), profile.endpoint(), query, name)
        }
        Protocol::Trojan => {
            let query = query_string(&[
                ("security", profile.security.clone()),
                ("type", profile.network.clone()),
                ("host", profile.host.clone()),
                ("path", profile.path.clone()),
                ("serviceName", profile.service_name.clone()),
                ("sni", profile.sni.clone()),
                ("alpn", profile.alpn.join(",")),
                ("flow", profile.flow.clone()),
                ("fp", profile.fingerprint.clone()),
                ("pbk", profile.public_key.clone()),
                ("sid", profile.short_id.clone()),
                ("allowInsecure", if profile.allow_insecure { "1".into() } else { "".into() }),
            ]);
            format!("trojan://{}@{}?{}#{}", utf8_percent_encode(&profile.password, NON_ALPHANUMERIC), profile.endpoint(), query, name)
        }
        Protocol::Shadowsocks => {
            let userinfo = STANDARD.encode(format!("{}:{}", profile.security, profile.password).as_bytes());
            format!("ss://{}@{}#{}", userinfo, profile.endpoint(), name)
        }
        Protocol::Socks | Protocol::Http => {
            let scheme = if profile.protocol == Protocol::Socks { "socks5" } else if profile.security == "tls" { "https" } else { "http" };
            let authority = if !profile.username.is_empty() {
                let mut creds = utf8_percent_encode(&profile.username, NON_ALPHANUMERIC).to_string();
                if !profile.password.is_empty() {
                    creds.push(':');
                    creds.push_str(&utf8_percent_encode(&profile.password, NON_ALPHANUMERIC).to_string());
                }
                format!("{creds}@")
            } else { String::new() };
            format!("{scheme}://{authority}{}#{name}", profile.endpoint())
        }
        Protocol::Hysteria2 => {
            let query = query_string(&[
                ("sni", profile.sni.clone()),
                ("alpn", profile.alpn.join(",")),
                ("insecure", if profile.allow_insecure { "1".into() } else { "".into() }),
            ]);
            format!("hysteria2://{}@{}?{}#{}", utf8_percent_encode(&profile.password, NON_ALPHANUMERIC), profile.endpoint(), query, name)
        }
        Protocol::Tuic => {
            let query = query_string(&[
                ("sni", profile.sni.clone()),
                ("alpn", profile.alpn.join(",")),
                ("allow_insecure", if profile.allow_insecure { "1".into() } else { "".into() }),
            ]);
            format!("tuic://{}:{}@{}?{}#{}", utf8_percent_encode(&profile.uuid, NON_ALPHANUMERIC), utf8_percent_encode(&profile.password, NON_ALPHANUMERIC), profile.endpoint(), query, name)
        }
    }
}

pub fn fingerprint(profile: &Profile) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
        profile.protocol,
        profile.address.to_ascii_lowercase(),
        profile.port,
        profile.uuid,
        profile.password,
        profile.security,
        profile.network,
        profile.path,
        profile.sni
    )
}

pub fn parse_protocol(value: &str) -> Result<Protocol, String> {
    Protocol::from_str(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vmess_roundtrip() {
        let profile = Profile {
            name: "东京 01".to_string(),
            protocol: Protocol::Vmess,
            address: "edge.example.com".to_string(),
            port: 443,
            uuid: "11111111-1111-1111-1111-111111111111".to_string(),
            security: "auto".to_string(),
            network: "ws".to_string(),
            host: "cdn.example.com".to_string(),
            path: "/ws".to_string(),
            sni: "cdn.example.com".to_string(),
            tls: true,
            ..Profile::default()
        };
        let uri = export_uri(&profile);
        assert!(uri.starts_with("vmess://"));
        let decoded = parse_uri(&uri).unwrap();
        assert_eq!(decoded.name, "东京 01");
        assert_eq!(decoded.address, "edge.example.com");
        assert_eq!(decoded.port, 443);
        assert_eq!(decoded.uuid, profile.uuid);
        assert_eq!(decoded.network, "ws");
        assert_eq!(decoded.path, "/ws");
        assert_eq!(decoded.tls_mode(), Some("tls"));
    }

    #[test]
    fn parses_vless_reality() {
        let uri = "vless://22222222-2222-2222-2222-222222222222@example.net:443?encryption=none&security=reality&sni=www.apple.com&fp=chrome&pbk=PUBKEY&sid=ab12&type=grpc&serviceName=grpc-svc&flow=xtls-rprx-vision#Reality%20Node";
        let p = parse_uri(uri).unwrap();
        assert_eq!(p.protocol, Protocol::Vless);
        assert_eq!(p.name, "Reality Node");
        assert_eq!(p.security, "reality");
        assert_eq!(p.network, "grpc");
        assert_eq!(p.service_name, "grpc-svc");
        assert_eq!(p.public_key, "PUBKEY");
        assert_eq!(p.flow, "xtls-rprx-vision");
    }

    #[test]
    fn parses_trojan_and_ss() {
        let t = parse_uri("trojan://secret@example.com:443?sni=example.com&type=ws&path=%2Fws#Trojan").unwrap();
        assert_eq!(t.protocol, Protocol::Trojan);
        assert_eq!(t.password, "secret");
        assert_eq!(t.security, "tls");
        assert_eq!(t.path, "/ws");
        let credential = STANDARD.encode("aes-256-gcm:my-pass");
        let ss = parse_uri(&format!("ss://{credential}@1.2.3.4:8388#SS%20No1")).unwrap();
        assert_eq!(ss.protocol, Protocol::Shadowsocks);
        assert_eq!(ss.name, "SS No1");
        assert_eq!(ss.security, "aes-256-gcm");
        assert_eq!(ss.password, "my-pass");
        let restored = parse_uri(&export_uri(&ss)).unwrap();
        assert_eq!(restored.password, "my-pass");
    }

    #[test]
    fn parses_base64_subscription() {
        let raw = "trojan://pw@a.example:443#A\ntrojan://pw@b.example:443#B\n";
        let encoded = STANDARD.encode(raw.as_bytes());
        let outcome = parse_shares(&encoded);
        assert_eq!(outcome.errors.len(), 0, "{:?}", outcome.errors);
        assert_eq!(outcome.profiles.len(), 2);
        assert_eq!(outcome.profiles[1].name, "B");
    }

    #[test]
    fn parses_socks_and_hy2() {
        let s = parse_uri("socks5://user:pass@127.0.0.1:1080#Local").unwrap();
        assert_eq!(s.protocol, Protocol::Socks);
        assert_eq!(s.username, "user");
        let h = parse_uri("hysteria2://auth-pw@example.com:8443?sni=edge.example.com&insecure=1#Hy2").unwrap();
        assert_eq!(h.protocol, Protocol::Hysteria2);
        assert_eq!(h.password, "auth-pw");
        assert!(h.allow_insecure);
    }
}
