# Veyro

**Veyro** is a desktop proxy client for Windows built with **Rust + Tauri 2**. It brings sing-box / Xray core management, system proxy, a TUN virtual adapter, subscription and node management, and live traffic monitoring into a restrained, polished desktop interface with graphite dark and clear-blue light appearances.

[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?logo=windows11&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-orange?logo=rust&logoColor=white)](#build-from-source)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri&logoColor=white)](#tech-stack)
[![License](https://img.shields.io/badge/license-GPL--3.0--only-blue)](LICENSE)

[简体中文](README.md) | English

![Veyro Dashboard — graphite theme](docs/screenshots/dashboard-dark.png)

![Veyro Dashboard — light theme](docs/screenshots/dashboard-light.png)

> Captured from the real Veyro v0.2.0 interface: graphite above, Premium Clear Blue below. For privacy, the proxy server hostname and port, the displayed current-IP and current-exit values (flags, locations and exit IPs), subscription provider name, active node name, protocol/transport/security tags, and latency details are pixelated; the IP score is intentionally left visible.

## Download

Get the latest Windows package from **[GitHub Releases](https://github.com/DevinWu66/Veyro/releases/latest)**:

```text
Veyro-v0.3.0-windows-x64.zip
```

> **First-run note for Windows:** this release is not signed with a commercial code-signing certificate, so SmartScreen may show “Windows protected your PC”. Before extracting, right-click the downloaded ZIP → **Properties** → check **Unblock** → **Apply**. If already extracted, do the same for `Veyro.exe`, or choose **More info → Run anyway** in SmartScreen.

### What's new in v0.3.0

- **Fail-open direct networking when the core stops** — stopping the core manually, an unexpected core exit, or a failed start immediately restores the original WinINet settings, terminates the child process and removes the actual TUN takeover. Windows never keeps pointing at a dead local proxy, and desktop traffic returns to direct networking.
- **System proxy and TUN preferences persist** — enabled proxy/TUN states are saved as preferences for the next start. While the core is stopped the actual network stays direct, but the switches are preserved; the next core start automatically restores system proxy and TUN without another click.
- **Stopped-state changes update the next start** — toggling system proxy or TUN while stopped only updates the saved preference and leaves current Windows proxy settings and adapters untouched; the next start applies the latest preference.
- **Runtime status matches real interception** — backend runtime status reports only effective proxy/TUN interception, so exit lookups do not mistake a stopped preference for an active proxy. The dashboard keeps enabled switches labelled “已开启” while stopped and notes that they will resume after the core starts; once running it shows the actual proxy endpoint and core version again.
- **Recovery after crashes, stale startup state and full app restarts** — a force-terminated core restores direct networking while keeping preferences, and the next start restores them automatically. On app startup Veyro clears any leftover WinINet takeover first, then reapplies remembered preferences, avoiding requests to a dead proxy during launch.
- **Tray synchronization and v0.2.1 fixes remain included** — tray actions refresh the main window and checkmarks in real time, TUN really toggles, and failures are shown and logged.

### v0.2.1 update (previous release)

- **Tray actions now update the main window in real time** — toggling system proxy, routing mode (Rule / Global / Direct), TUN, node selection or core state from the tray makes the Veyro window reload the persisted backend state and immediately refresh the matching buttons, switches, active node and status text instead of showing stale state.
- **Tray checkmarks reflect the real state** — menu checks stay aligned with backend settings after tray actions, the node menu is rebuilt when the subscription or node list changes, and the tray resyncs after settings changes from the window or when the window is reopened or focused.
- **TUN really toggles the data plane and its UI** — enabling TUN adds the sing-box `tun` inbound and creates the Veyro virtual adapter; disabling removes both, while the switch and running status update together. Attempting to enable TUN without elevation now produces an explicit message.
- **Failures are visible** — failed tray actions restore and show the main window, display an error toast and write an entry to the runtime log instead of failing silently.
- **UI and networking behavior carried over from v0.2.0** — graphite / Clear Blue themes, the Dark Titanium Metallic power button, Dashboard layout and existing networking capabilities are unchanged.

### v0.2.0 UI refinement (earlier release)

- **All three appearances preserved** — graphite dark keeps its muted slate surfaces and steel-blue accents; the light appearance is refined as Premium Clear Blue 1.0 with bright cool-white cards and clear steel-blue interaction colours; System continues to follow Windows light / dark changes live.
- **Appearance choices persist immediately** — clicking Graphite, Clear Blue light or System saves the preference at once, so returning to the Dashboard or restarting keeps the selection without committing unrelated unsaved settings.
- **Dark Titanium Metallic power control** — both themes share one machined titanium material language: soft top highlight, fine inner chamfer, neutral shadow and a white power icon. Hover brightens subtly, pressed settles naturally, keyboard focus stays clear and restrained, and connection state remains expressed by the existing status indicators.
- **Exact white and green refinement** — text on dark/accent buttons, the selected segment, the active route check and the power icon now use pure white `#FFFFFF`. Running / connected / proxied-exit states, connection indicator dots, healthy latency and success notices use solid `#00C853` instead of grey-green or low-saturation substitutes. The live download trace itself is drawn in `#00C853`, with a low-opacity gradient of the same green beneath it; the live upload trace remains `#789BB5`. Layout, titanium power-control material and other UI are unchanged.
- **New metallic V brand mark** — the blue-silver V artwork now drives the Sidebar, window, system tray and executable icons.
- **Layout and functionality unchanged** — the Dashboard proportions, 4:3:3 lower row, numeric hierarchy, Sidebar structure, vertical scrolling and every networking feature stay intact. Rust backend, sing-box / Xray, system proxy, TUN, routing and data logic are untouched.

The archive already contains the application executable `Veyro/Veyro.exe`, the bundled proxy cores and Geo data; no separate build or executable download is needed. Extract the whole archive and run `Veyro.exe`. The first launch requests administrator elevation for the TUN adapter. Add your own subscription or nodes, choose a node, then press the power button to connect.

The release archive contains **no nodes, subscriptions, user configuration, or credentials**. Local data is created under `%APPDATA%\Veyro`. A `.sha256` checksum is attached to every release.

## Highlights

- **Refined desktop UI** — graphite dark and Premium Clear Blue light appearances plus System mode; consistent semantic colours, card materials and control feedback across every page, unified numeric typography, aligned 4:3:3 bottom grid and responsive compact layout.
- **Dual cores** — sing-box 1.14.10 and Xray 26.11.9 with config generation, lifecycle management, restart, and cleanup.
- **Protocols** — VMess, VLESS (TLS / Reality / Vision), Trojan, Shadowsocks, SOCKS5 / HTTP(S), Hysteria2, TUIC v5, subject to each core's capabilities.
- **Routing** — rule, global, and direct modes; LAN / mainland China bypass, ad blocking, and custom rules.
- **Windows integration** — system proxy with original-setting restore, TUN virtual adapter, full-machine physical NIC traffic sampling, and a rich system tray menu whose actions, checkmarks and main window stay in sync.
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
- All screenshots in this repository are pixelated wherever node names and addresses, protocol/transport/security tags, latency details, public exit IPs, or subscription provider names appeared. No real subscription or node credentials are included in source.

## Third-party Components and License

Veyro itself is licensed under **GPL-3.0-only** (see [LICENSE](LICENSE)). Bundled sing-box, Xray, Wintun, and Geo data remain the property of their respective projects and are governed by the licenses distributed under `runtime/bin`.
