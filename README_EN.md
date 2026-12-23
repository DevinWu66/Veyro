# Veyro

**Veyro** is a desktop proxy client for Windows built with **Rust + Tauri 2**. It brings sing-box / Xray core management, system proxy, a TUN virtual adapter, subscription and node management, and live traffic monitoring into a restrained, polished deep-blue desktop interface.

[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?logo=windows11&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-orange?logo=rust&logoColor=white)](#build-from-source)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri&logoColor=white)](#tech-stack)
[![License](https://img.shields.io/badge/license-GPL--3.0--only-blue)](LICENSE)

[简体中文](README.md) | English

![Veyro Dashboard — dark theme](docs/screenshots/dashboard-dark.png)

> Captured from the real Veyro v0.2.0 interface. For privacy, the proxy server hostname and port, public exit IP, and subscription provider name are pixelated.

## Download

Get the latest Windows package from **[GitHub Releases](https://github.com/DevinWu66/Veyro/releases/latest)**:

```text
Veyro-v0.2.0-windows-x64.zip
```

### What's new in v0.2.0

- **Final Dashboard visual polish** — keeps Veyro's deep-blue technical identity, existing modules and layout direction. Only the presentation layer changes; the Rust backend, sing-box integration and networking logic stay untouched.
- **Alignment and numeric hierarchy** — 8px-based spacing rhythm for card edges, gaps, title baselines, icon tiles and padding. Current Exit / Node Overview / Current Configuration stay on one row at **4:3:3** with equal heights. Speed, IP, latency, node counts and uptime share tabular numeric roles; long node names truncate cleanly with full hover titles.
- **Restrained surfaces and consistent controls** — quieter borders and glows, unified radii, shadows, buttons and focus states. Every enabled Toggle now uses the same blue semantic; TUN no longer turns green when enabled. Live download and upload graphs use smooth, theme-matched gradient area curves.
- **Details and responsive behavior** — the backend status strip stays two lines so it cannot inflate a bottom card; sidebar navigation and connection card align consistently; wide, standard and compact layouts avoid horizontal overflow, with independent vertical scrolling to the complete bottom row in both dark and light themes.
- **Carried forward from v0.1.1** — close-to-tray keeps the core and system proxy running, and relaunching restores the existing window without duplicate processes or tray icons.

The archive contains the application, bundled proxy cores, and Geo data. Extract the whole archive and run `Veyro.exe`. The first launch requests administrator elevation for the TUN adapter. Add your own subscription or nodes, choose a node, then press the power button to connect.

The release archive contains **no nodes, subscriptions, user configuration, or credentials**. Local data is created under `%APPDATA%\Veyro`. A `.sha256` checksum is attached to every release.

## Highlights

- **Refined desktop UI** — deep-blue dark theme, light theme, unified numeric typography, aligned card system, 4:3:3 bottom information grid, polished sidebar and controls, responsive compact layout.
- **Dual cores** — sing-box 1.14.10 and Xray 26.11.9 with config generation, lifecycle management, restart, and cleanup.
- **Protocols** — VMess, VLESS (TLS / Reality / Vision), Trojan, Shadowsocks, SOCKS5 / HTTP(S), Hysteria2, TUIC v5, subject to each core's capabilities.
- **Routing** — rule, global, and direct modes; LAN / mainland China bypass, ad blocking, and custom rules.
- **Windows integration** — system proxy with original-setting restore, TUN virtual adapter, full-machine physical NIC traffic sampling, and a rich system tray menu.
- **Close to tray and single instance** — the default minimize-to-tray preference keeps the proxy running after the window closes; relaunching restores the existing window without adding duplicate tray icons.
- **Nodes and subscriptions** — search, sort, group, import, edit, latency/speed tests, subscription updates and usage information.
- **Accurate exit reporting** — the Dashboard reflects the actually effective route; the native IP page also offers manual proxy/direct diagnostic queries.

## Requirements

- Windows 10 / 11 x64 (Windows 11 recommended).
- Microsoft Edge WebView2 Runtime.
- Administrator elevation for TUN adapter creation, system proxy configuration, and core process management.

## Tech Stack

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 |
| Core control plane | Rust workspace: `veyro-core` |
| Interface | Native HTML / CSS / JavaScript embedded in the executable |
| Upstream cores | sing-box 1.14.10, Xray 26.11.9, Wintun, Geo data |
| Persistence | Local JSON under `%APPDATA%\Veyro` with atomic writes and backup recovery |

## Build From Source

Requirements: Windows x64, Rust 1.82+ stable, MSVC Build Tools, and WebView2 Runtime. The UI has no npm or Node build step.

```powershell
git clone https://github.com/DevinWu66/Veyro.git
cd Veyro
powershell -ExecutionPolicy Bypass -File scripts/build.ps1
```

The script runs `veyro-core` tests, builds the release executable, and assembles the app, runtime, icon, license, and README into `dist\Veyro`. The repository includes `runtime/bin`. To run the core tests separately:

```powershell
cargo test -p veyro-core
```

## Project Layout

```text
Veyro/
├─ Cargo.toml / Cargo.lock         Rust workspace and locked dependencies
├─ crates/veyro-core/              Config generation, parsers, store, Windows integration, service state
├─ src-tauri/                      Tauri shell, commands, tray, manifest and icons
├─ ui/                             Native frontend and visual assets
├─ runtime/bin/                    sing-box, Xray, Geo data and Wintun
├─ docs/brand/                     Brand icon sources
├─ docs/screenshots/               Redacted screenshots used in this README
└─ scripts/                        Build, icon generation and shortcut scripts
```

## Privacy

- Nodes, subscription URLs, core configuration, and logs stay in the local data directory and are not shipped with the source or release archive.
- The application contains no analytics or telemetry SDK.
- Exit lookup contacts third-party IP services; the embedded IP page loads a third-party website; subscription updates contact the URL you configure. These requests are triggered by the corresponding features.
- All screenshots in this repository are pixelated where proxy server addresses, public IPs, or subscription provider names appeared. No real subscription or node credentials are included in source.

## Third-party Components and License

Veyro itself is licensed under **GPL-3.0-only** (see [LICENSE](LICENSE)). Bundled sing-box, Xray, Wintun, and Geo data remain the property of their respective projects and are governed by the licenses distributed under `runtime/bin`.
