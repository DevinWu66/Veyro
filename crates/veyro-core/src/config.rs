use crate::model::{Profile, Protocol, Settings};
use serde_json::{json, Map, Value};
use std::net::IpAddr;
use std::path::Path;

fn optional_str(value: &str) -> Option<&str> {
    let v = value.trim();
    if v.is_empty() { None } else { Some(v) }
}

fn resolved_sni(profile: &Profile) -> String {
    if let Some(sni) = optional_str(&profile.sni) {
        return sni.to_string();
    }
    if let Some(host) = optional_str(&profile.host) {
        if !host.contains(':') && host.parse::<IpAddr>().is_err() {
            return host.to_string();
        }
    }
    profile.address.clone()
}

fn sing_box_tls(profile: &Profile) -> Option<Value> {
    let mode = profile.tls_mode()?;
    let mut tls = Map::new();
    tls.insert("enabled".into(), Value::Bool(true));
    tls.insert("server_name".into(), Value::String(resolved_sni(profile)));
    tls.insert("insecure".into(), Value::Bool(profile.allow_insecure));
    if !profile.alpn.is_empty() && profile.protocol != Protocol::Hysteria2 {
        tls.insert("alpn".into(), json!(profile.alpn));
    }
    if profile.protocol == Protocol::Tuic && profile.alpn.is_empty() {
        tls.insert("alpn".into(), json!(["h3"]));
    }
    let want_utls = mode == "reality"
        || matches!(profile.protocol, Protocol::Vless | Protocol::Vmess | Protocol::Trojan)
            && (!profile.fingerprint.trim().is_empty() || profile.allow_insecure);
    if want_utls && !matches!(profile.protocol, Protocol::Hysteria2 | Protocol::Tuic) {
        let fp = if profile.fingerprint.trim().is_empty() { "chrome" } else { profile.fingerprint.trim() };
        tls.insert("utls".into(), json!({"enabled": true, "fingerprint": fp}));
    }
    if mode == "reality" {
        tls.insert("reality".into(), json!({
            "enabled": true,
            "public_key": profile.public_key.trim(),
            "short_id": profile.short_id.trim()
        }));
    }
    Some(Value::Object(tls))
}

fn sing_box_transport(profile: &Profile) -> Result<Option<Value>, String> {
    match profile.network.as_str() {
        "" | "tcp" | "raw" => Ok(None),
        "ws" | "websocket" => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("ws"));
            let path = optional_str(&profile.path).unwrap_or("/");
            transport.insert("path".into(), json!(path));
            if let Some(host) = optional_str(&profile.host) {
                transport.insert("headers".into(), json!({"Host": host}));
            }
            transport.insert("max_early_data".into(), json!(2048));
            if profile.protocol == Protocol::Vless || profile.protocol == Protocol::Vmess {
                transport.insert("early_data_header_name".into(), json!("Sec-WebSocket-Protocol"));
            }
            Ok(Some(Value::Object(transport)))
        }
        "grpc" | "gun" => {
            let service = optional_str(&profile.service_name).or_else(|| optional_str(&profile.path)).unwrap_or("");
            Ok(Some(json!({"type": "grpc", "service_name": service})))
        }
        "http" | "h2" => {
            let mut transport = Map::new();
            transport.insert("type".into(), json!("http"));
            if let Some(host) = optional_str(&profile.host) {
                transport.insert("host".into(), json!([host]));
            }
            let path = optional_str(&profile.path).unwrap_or("/");
            transport.insert("path".into(), json!(path));
            Ok(Some(Value::Object(transport)))
        }
        other => Err(format!("sing-box 暂不支持传输方式: {other}")),
    }
}

fn build_sing_box_outbound(profile: &Profile) -> Result<Value, String> {
    let mut out = Map::new();
    out.insert("tag".into(), json!("proxy"));
    let server = profile.address.trim();
    let port = profile.port;
    match profile.protocol {
        Protocol::Vmess => {
            out.insert("type".into(), json!("vmess"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("uuid".into(), json!(profile.uuid.trim()));
            out.insert("security".into(), json!(if profile.security.trim().is_empty() { "auto" } else { profile.security.trim() }));
            out.insert("alter_id".into(), json!(profile.alter_id));
        }
        Protocol::Vless => {
            out.insert("type".into(), json!("vless"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("uuid".into(), json!(profile.uuid.trim()));
            if let Some(flow) = optional_str(&profile.flow) {
                out.insert("flow".into(), json!(flow));
            }
        }
        Protocol::Trojan => {
            out.insert("type".into(), json!("trojan"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("password".into(), json!(profile.password));
        }
        Protocol::Shadowsocks => {
            let method = optional_str(&profile.security).ok_or_else(|| "Shadowsocks 缺少加密方式".to_string())?;
            out.insert("type".into(), json!("shadowsocks"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("method".into(), json!(method));
            out.insert("password".into(), json!(profile.password));
        }
        Protocol::Socks => {
            out.insert("type".into(), json!("socks"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("version".into(), json!("5"));
            if let Some(user) = optional_str(&profile.username) {
                out.insert("username".into(), json!(user));
            }
            if !profile.password.is_empty() {
                out.insert("password".into(), json!(profile.password));
            }
        }
        Protocol::Http => {
            out.insert("type".into(), json!("http"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            if let Some(user) = optional_str(&profile.username) {
                out.insert("username".into(), json!(user));
            }
            if !profile.password.is_empty() {
                out.insert("password".into(), json!(profile.password));
            }
        }
        Protocol::Hysteria2 => {
            out.insert("type".into(), json!("hysteria2"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("password".into(), json!(profile.password));
        }
        Protocol::Tuic => {
            out.insert("type".into(), json!("tuic"));
            out.insert("server".into(), json!(server));
            out.insert("server_port".into(), json!(port));
            out.insert("uuid".into(), json!(profile.uuid.trim()));
            out.insert("password".into(), json!(profile.password));
            out.insert("congestion_control".into(), json!("bbr"));
            out.insert("udp_relay_mode".into(), json!("native"));
        }
    }
    if let Some(tls) = sing_box_tls(profile) {
        out.insert("tls".into(), tls);
    }
    if let Some(transport) = sing_box_transport(profile)? {
        out.insert("transport".into(), transport);
    }
    Ok(Value::Object(out))
}

fn is_ip_rule(token: &str) -> bool {
    let candidate = token.trim();
    candidate.parse::<IpAddr>().is_ok()
        || candidate.split_once('/').map(|(ip, _)| ip.parse::<IpAddr>().is_ok()).unwrap_or(false)
}

fn partition_rules(tokens: &[String]) -> (Vec<String>, Vec<String>) {
    let mut domains = Vec::new();
    let mut ips = Vec::new();
    for raw in tokens {
        let token = raw.trim().trim_start_matches("full:").trim_start_matches("domain:");
        if token.is_empty() {
            continue;
        }
        if is_ip_rule(token) {
            ips.push(token.to_string());
        } else {
            domains.push(token.trim_start_matches("*.").trim_start_matches('.').to_string());
        }
    }
    (domains, ips)
}

fn push_sing_box_user_rule(rules: &mut Vec<Value>, tokens: &[String], outbound: &str) {
    let (domains, ips) = partition_rules(tokens);
    if !domains.is_empty() {
        rules.push(json!({"domain_suffix": domains, "outbound": outbound}));
    }
    if !ips.is_empty() {
        rules.push(json!({"ip_cidr": ips, "outbound": outbound}));
    }
}

pub fn build_sing_box_config(profile: &Profile, settings: &Settings, runtime_bin: &Path) -> Result<String, String> {
    profile.validate()?;
    let proxy = build_sing_box_outbound(profile)?;
    let mut inbounds = vec![json!({
        "type": "mixed",
        "tag": "mixed-in",
        "listen": "127.0.0.1",
        "listen_port": settings.client_port,
        "udp_timeout": "5m"
    })];
    if settings.tun_mode {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "Veyro",
            "address": ["172.19.0.1/30"],
            "mtu": 1500,
            "auto_route": true,
            "strict_route": true,
            "stack": "system"
        }));
    }
    let mut rules: Vec<Value> = vec![json!({"action": "sniff"})];
    let mut rule_sets: Vec<Value> = Vec::new();
    let rule_mode = settings.route_mode == "rule";
    if rule_mode {
        if settings.block_ads {
            let path = runtime_bin.join("srss").join("geosite-category-ads-all.srs");
            if path.exists() {
                rules.push(json!({"rule_set": ["geosite-category-ads-all"], "action": "reject"}));
                rule_sets.push(json!({"tag": "geosite-category-ads-all", "type": "local", "format": "binary", "path": path_fragment(&path)}));
            }
        }
        if !settings.custom_block.is_empty() {
            let (domains, ips) = partition_rules(&settings.custom_block);
            if !domains.is_empty() {
                rules.push(json!({"domain_suffix": domains, "action": "reject"}));
            }
            if !ips.is_empty() {
                rules.push(json!({"ip_cidr": ips, "action": "reject"}));
            }
        }
        push_sing_box_user_rule(&mut rules, &settings.custom_proxy, "proxy");
        if settings.bypass_lan {
            rules.push(json!({"ip_is_private": true, "outbound": "direct"}));
            let private_site = runtime_bin.join("srss").join("geosite-private.srs");
            if private_site.exists() {
                rules.push(json!({"rule_set": ["geosite-private"], "outbound": "direct"}));
                rule_sets.push(json!({"tag": "geosite-private", "type": "local", "format": "binary", "path": path_fragment(&private_site)}));
            }
        }
        if settings.bypass_cn {
            let site = runtime_bin.join("srss").join("geosite-cn.srs");
            if site.exists() {
                rules.push(json!({"rule_set": ["geosite-cn"], "outbound": "direct"}));
                rule_sets.push(json!({"tag": "geosite-cn", "type": "local", "format": "binary", "path": path_fragment(&site)}));
            }
            let geo = runtime_bin.join("srss").join("geoip-cn.srs");
            if geo.exists() {
                rules.push(json!({"rule_set": ["geoip-cn"], "outbound": "direct"}));
                rule_sets.push(json!({"tag": "geoip-cn", "type": "local", "format": "binary", "path": path_fragment(&geo)}));
            }
        }
        push_sing_box_user_rule(&mut rules, &settings.custom_direct, "direct");
    }
    let final_outbound = if settings.route_mode == "direct" { "direct" } else { "proxy" };
    let mut route = Map::new();
    route.insert("auto_detect_interface".into(), json!(true));
    route.insert("final".into(), json!(final_outbound));
    route.insert("rules".into(), Value::Array(rules));
    if !rule_sets.is_empty() {
        route.insert("rule_set".into(), Value::Array(rule_sets));
    }
    let log_level = match settings.log_level.as_str() {
        "debug" => "debug",
        "warn" => "warn",
        "error" => "error",
        _ => "info",
    };
    let config = json!({
        "log": {"level": log_level, "timestamp": true},
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", settings.api_port)
            }
        },
        "inbounds": inbounds,
        "outbounds": [proxy, {"type": "direct", "tag": "direct"}],
        "route": Value::Object(route)
    });
    serde_json::to_string_pretty(&config).map_err(|e| format!("生成 sing-box 配置失败: {e}"))
}

fn path_fragment(path: &Path) -> String {
    // sing-box runs with runtime/bin as CWD, keep rule-set paths portable and relative.
    if path.ends_with("srss/geosite-cn.srs") || path.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("geo")).unwrap_or(false) {
        format!("srss/{}", path.file_name().and_then(|n| n.to_str()).unwrap_or_default())
    } else {
        path.to_string_lossy().replace('\\', "/")
    }
}

fn xray_stream_settings(profile: &Profile) -> Result<Value, String> {
    let network = match profile.network.as_str() {
        "" | "tcp" | "raw" => "tcp",
        "ws" | "websocket" => "ws",
        "grpc" | "gun" => "grpc",
        "http" | "h2" => "http",
        other => return Err(format!("Xray 暂不支持传输方式: {other}")),
    };
    let mut stream = Map::new();
    stream.insert("network".into(), json!(network));
    let tls_mode = profile.tls_mode();
    let security = match tls_mode {
        Some("reality") => "reality",
        Some("tls") => "tls",
        _ => "none",
    };
    stream.insert("security".into(), json!(security));
    if security == "reality" {
        let fp = if profile.fingerprint.trim().is_empty() { "chrome" } else { profile.fingerprint.trim() };
        stream.insert("realitySettings".into(), json!({
            "show": false,
            "serverName": resolved_sni(profile),
            "fingerprint": fp,
            "publicKey": profile.public_key.trim(),
            "shortId": profile.short_id.trim(),
            "spiderX": "/"
        }));
    } else if security == "tls" {
        let mut tls = Map::new();
        tls.insert("serverName".into(), json!(resolved_sni(profile)));
        tls.insert("allowInsecure".into(), json!(profile.allow_insecure));
        if !profile.alpn.is_empty() {
            tls.insert("alpn".into(), json!(profile.alpn));
        }
        if !profile.fingerprint.trim().is_empty() && profile.protocol != Protocol::Hysteria2 && profile.protocol != Protocol::Tuic {
            tls.insert("fingerprints".into(), json!([{"fingerprint": profile.fingerprint.trim()}]));
        }
        stream.insert("tlsSettings".into(), Value::Object(tls));
    }
    match network {
        "ws" => {
            let mut ws = Map::new();
            ws.insert("path".into(), json!(optional_str(&profile.path).unwrap_or("/")));
            if let Some(host) = optional_str(&profile.host) {
                ws.insert("headers".into(), json!({"Host": host}));
            }
            ws.insert("maxEarlyData".into(), json!(2048));
            ws.insert("useBrowserForwarding".into(), json!(true));
            stream.insert("wsSettings".into(), Value::Object(ws));
        }
        "grpc" => {
            let service = optional_str(&profile.service_name).or_else(|| optional_str(&profile.path)).unwrap_or("");
            stream.insert("grpcSettings".into(), json!({"serviceName": service, "multiMode": false}));
        }
        "http" => {
            let mut h = Map::new();
            if let Some(host) = optional_str(&profile.host) {
                h.insert("host".into(), json!([host]));
            }
            h.insert("path".into(), json!(optional_str(&profile.path).unwrap_or("/")));
            stream.insert("httpSettings".into(), Value::Object(h));
        }
        "tcp" => {
            if profile.header_type.eq_ignore_ascii_case("http") && matches!(profile.protocol, Protocol::Vmess | Protocol::Vless) {
                let path = optional_str(&profile.path).unwrap_or("/");
                let mut headers = Map::new();
                if let Some(host) = optional_str(&profile.host) {
                    headers.insert("Host".into(), json!([host]));
                }
                stream.insert("tcpSettings".into(), json!({
                    "header": {
                        "type": "http",
                        "request": {"path": [path], "headers": headers}
                    }
                }));
            }
        }
        _ => {}
    }
    Ok(Value::Object(stream))
}

fn build_xray_outbound(profile: &Profile) -> Result<Value, String> {
    let address = profile.address.trim();
    let port = profile.port;
    let mut out = Map::new();
    out.insert("tag".into(), json!("proxy"));
    match profile.protocol {
        Protocol::Vmess => {
            out.insert("protocol".into(), json!("vmess"));
            out.insert("settings".into(), json!({"vnext": [{
                "address": address,
                "port": port,
                "users": [{
                    "id": profile.uuid.trim(),
                    "alterId": profile.alter_id,
                    "security": if profile.security.trim().is_empty() { "auto" } else { profile.security.trim() },
                    "level": 0
                }]
            }]}));
        }
        Protocol::Vless => {
            let mut user = Map::new();
            user.insert("id".into(), json!(profile.uuid.trim()));
            user.insert("encryption".into(), json!("none"));
            if let Some(flow) = optional_str(&profile.flow) {
                user.insert("flow".into(), json!(flow));
            }
            out.insert("protocol".into(), json!("vless"));
            out.insert("settings".into(), json!({"vnext": [{"address": address, "port": port, "users": [Value::Object(user)]}]}));
        }
        Protocol::Trojan => {
            out.insert("protocol".into(), json!("trojan"));
            out.insert("settings".into(), json!({"servers": [{"address": address, "port": port, "password": profile.password}]}));
        }
        Protocol::Shadowsocks => {
            let method = optional_str(&profile.security).ok_or_else(|| "Shadowsocks 缺少加密方式".to_string())?;
            out.insert("protocol".into(), json!("shadowsocks"));
            out.insert("settings".into(), json!({"servers": [{"address": address, "port": port, "method": method, "password": profile.password}]}));
        }
        Protocol::Socks => {
            let mut server = Map::new();
            server.insert("address".into(), json!(address));
            server.insert("port".into(), json!(port));
            if let Some(user) = optional_str(&profile.username) {
                server.insert("users".into(), json!([{"user": user, "pass": profile.password}]));
            }
            out.insert("protocol".into(), json!("socks"));
            out.insert("settings".into(), json!({"servers": [Value::Object(server)]}));
        }
        Protocol::Http => {
            let mut server = Map::new();
            server.insert("address".into(), json!(address));
            server.insert("port".into(), json!(port));
            if let Some(user) = optional_str(&profile.username) {
                server.insert("users".into(), json!([{"user": user, "pass": profile.password}]));
            }
            out.insert("protocol".into(), json!("http"));
            out.insert("settings".into(), json!({"servers": [Value::Object(server)]}));
        }
        other => return Err(format!("Xray 内核不支持协议 {other}，请切换到 sing-box 或更换节点")),
    }
    out.insert("streamSettings".into(), xray_stream_settings(profile)?);
    Ok(Value::Object(out))
}

pub fn build_xray_config(profile: &Profile, settings: &Settings, _runtime_bin: &Path) -> Result<String, String> {
    profile.validate()?;
    if !profile.protocol.supports_xray() {
        return Err(format!("Xray 内核不支持 {} 协议，请切换到 sing-box", profile.protocol));
    }
    let proxy = build_xray_outbound(profile)?;
    let direct = json!({"tag": "direct", "protocol": "freedom", "settings": {}});
    let block = json!({"tag": "block", "protocol": "blackhole", "settings": {}});
    let outbounds = if settings.route_mode == "direct" {
        vec![direct, proxy, block]
    } else {
        vec![proxy, direct, block]
    };
    let mut rules: Vec<Value> = Vec::new();
    if settings.route_mode == "rule" {
        if !settings.custom_block.is_empty() {
            let (domains, ips) = partition_rules(&settings.custom_block);
            let mut rule = Map::new();
            rule.insert("type".into(), json!("field"));
            rule.insert("outboundTag".into(), json!("block"));
            if !domains.is_empty() {
                rule.insert("domain".into(), json!(domains.iter().map(|d| format!("domain:{d}")).collect::<Vec<_>>()));
            }
            if !ips.is_empty() {
                rule.insert("ip".into(), json!(ips));
            }
            rules.push(Value::Object(rule));
        }
        if !settings.custom_proxy.is_empty() {
            let (domains, ips) = partition_rules(&settings.custom_proxy);
            let mut rule = Map::new();
            rule.insert("type".into(), json!("field"));
            rule.insert("outboundTag".into(), json!("proxy"));
            if !domains.is_empty() {
                rule.insert("domain".into(), json!(domains.iter().map(|d| format!("domain:{d}")).collect::<Vec<_>>()));
            }
            if !ips.is_empty() {
                rule.insert("ip".into(), json!(ips));
            }
            rules.push(Value::Object(rule));
        }
        if settings.block_ads {
            rules.push(json!({"type": "field", "domain": ["geosite:category-ads-all"], "outboundTag": "block"}));
        }
        if settings.bypass_lan {
            rules.push(json!({"type": "field", "ip": ["geoip:private"], "outboundTag": "direct"}));
        }
        if settings.bypass_cn {
            rules.push(json!({"type": "field", "domain": ["geosite:cn"], "outboundTag": "direct"}));
            rules.push(json!({"type": "field", "ip": ["geoip:cn"], "outboundTag": "direct"}));
        }
        if !settings.custom_direct.is_empty() {
            let (domains, ips) = partition_rules(&settings.custom_direct);
            let mut rule = Map::new();
            rule.insert("type".into(), json!("field"));
            rule.insert("outboundTag".into(), json!("direct"));
            if !domains.is_empty() {
                rule.insert("domain".into(), json!(domains.iter().map(|d| format!("domain:{d}")).collect::<Vec<_>>()));
            }
            if !ips.is_empty() {
                rule.insert("ip".into(), json!(ips));
            }
            rules.push(Value::Object(rule));
        }
    }
    let log_level = match settings.log_level.as_str() {
        "debug" => "debug",
        "warn" => "warning",
        "error" => "error",
        _ => "info",
    };
    let inbounds = json!([{
        "tag": "mixed-in",
        "listen": "127.0.0.1",
        "port": settings.client_port,
        "protocol": "mixed",
        "settings": {"auth": "noauth", "udp": true, "userLevel": 0},
        "sniffing": {"enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true}
    }]);
    let config = json!({
        "log": {"loglevel": log_level},
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {"domainMatcher": "hybrid", "domainStrategy": "IPIfNonMatch", "rules": rules}
    });
    serde_json::to_string_pretty(&config).map_err(|e| format!("生成 Xray 配置失败: {e}"))
}

pub fn engine_for_profile(settings: &Settings, profile: &Profile) -> String {
    if profile.protocol.supports_xray() && settings.engine == "xray" {
        "xray".to_string()
    } else {
        "sing-box".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_vless() -> Profile {
        Profile {
            name: "Synthetic VLESS".into(),
            protocol: Protocol::Vless,
            address: "example.invalid".into(),
            port: 443,
            uuid: "11111111-1111-4111-8111-111111111111".into(),
            security: "tls".into(),
            network: "ws".into(),
            host: "cdn.example.invalid".into(),
            path: "/ws".into(),
            sni: "cdn.example.invalid".into(),
            fingerprint: "chrome".into(),
            ..Profile::default()
        }
    }

    #[test]
    fn sing_box_emits_expected_structure() {
        let profile = sample_vless();
        let mut settings = Settings::default();
        settings.block_ads = true;
        let out = build_sing_box_config(&profile, &settings, Path::new("runtime/bin")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["outbounds"][0]["type"], "vless");
        assert_eq!(v["outbounds"][0]["tls"]["enabled"], true);
        assert_eq!(v["inbounds"][0]["type"], "mixed");
        assert_eq!(v["route"]["final"], "proxy");
        assert!(v["route"]["rules"].as_array().unwrap().len() >= 2);
        assert_eq!(v["route"]["rules"][0]["action"], "sniff");
    }

    #[test]
    fn xray_emits_expected_structure() {
        let profile = sample_vless();
        let settings = Settings::default();
        let out = build_xray_config(&profile, &settings, Path::new("runtime/bin")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["outbounds"][0]["protocol"], "vless");
        assert_eq!(v["outbounds"][0]["streamSettings"]["wsSettings"]["path"], "/ws");
        assert_eq!(v["inbounds"][0]["port"], 10808);
        assert_eq!(v["routing"]["rules"][0]["outboundTag"], "direct");
    }

    #[test]
    fn rejects_xray_only_unsupported() {
        let mut p = Profile::default();
        p.protocol = Protocol::Hysteria2;
        p.address = "example.invalid".into();
        p.password = "x".into();
        assert!(build_xray_config(&p, &Settings::default(), Path::new("runtime/bin")).is_err());
    }
}
