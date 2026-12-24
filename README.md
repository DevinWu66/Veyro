# Veyro

**Veyro** 是一款面向 Windows 的桌面代理客户端，使用 **Rust + Tauri 2** 构建。它把 sing-box / Xray 内核管理、系统代理、TUN 虚拟网卡、订阅与节点管理、实时流量监测，整合进一个克制、精致的石墨深色与雾白清蓝桌面界面。

[![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D4?logo=windows11&logoColor=white)](#系统要求)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-orange?logo=rust&logoColor=white)](#从源码构建)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri&logoColor=white)](#技术栈)
[![License](https://img.shields.io/badge/license-GPL--3.0--only-blue)](LICENSE)

简体中文 | [English](README_EN.md)

![Veyro Dashboard 石墨主题](docs/screenshots/dashboard-dark.png)

![Veyro Dashboard 雾白主题](docs/screenshots/dashboard-light.png)

> 截图来自 Veyro v0.2.0 的真实渲染界面：上图为石墨，下图为雾白。为保护隐私，代理服务器地址与端口、当前 IP 与当前出口的展示值（包括旗帜、归属地与出口 IP）、订阅服务名称，以及当前节点名称、协议/传输/安全标签与延迟信息均已打码；IP 评分保留展示。

## 下载发行版

前往 **[GitHub Releases](https://github.com/DevinWu66/Veyro/releases/latest)** 下载最新 Windows 发行包：

```text
Veyro-v0.2.1-windows-x64.zip
```

### v0.2.1 更新

- **托盘操作与主界面实时同步**：在托盘切换系统代理、路由模式（规则 / 全局 / 直连）、TUN、节点或内核状态后，主窗口会重新读取后端持久化状态并立即刷新对应的按钮、开关、节点与状态文案，不再停留在旧界面。
- **托盘勾选反映真实状态**：托盘菜单的勾选项与后端设置保持一致；托盘操作完成后刷新菜单，订阅或节点列表变化时重建节点菜单；从主界面修改设置、重新聚焦或打开窗口时也会同步托盘。
- **TUN 实际生效且状态可见**：开启 TUN 后 sing-box 配置加入 tun 入站并创建 Veyro 虚拟网卡，关闭后移除，界面开关与运行状态同步变化；非管理员环境尝试开启时会得到明确提示。
- **失败不再静默**：托盘操作失败时恢复并显示主窗口，弹出错误提示并写入运行日志。
- **界面与网络功能沿用 v0.2.0**：石墨 / 雾白主题、Dark Titanium Metallic 电源按钮、Dashboard 布局与既有网络能力保持不变。

### v0.2.0 界面精修（上一版）

- **三套外观完整保留**：石墨深色延续低饱和石墨、板岩与雾霾蓝；雾白升级为 Premium Clear Blue 1.0 的明亮冷蓝白表面与钢蓝交互；跟随系统继续实时响应 Windows 浅色 / 深色变化。
- **外观选择即时持久化**：在设置中点击石墨、雾白或跟随系统后立即保存，切回仪表盘或重启应用仍保持所选主题，同时不提交其他未保存的设置草稿。
- **Dark Titanium Metallic 电源按钮**：两种主题共用深钛金属材质语言，顶部柔和高光、细腻倒角与中性投影，白色电源图标；Hover 轻微提亮、Pressed 自然下沉、键盘焦点清晰克制，连接态仍由原有状态指示表达。
- **纯白与纯绿专项校正**：深色按钮上的文字、选中分段、激活勾选与电源按钮图标统一为纯白 `#FFFFFF`；运行中 / 已连接 / 经代理出口、连接指示灯、健康延迟与成功提示统一为纯绿 `#00C853`，不再用灰调或低饱和绿代替。实时下载曲线主体直接使用 `#00C853`，面积填充为同色低透明度渐变；实时上传曲线保持 `#789BB5`。布局、钛金属电源材质与其他 UI 未改动。
- **全新金属 V 品牌图标**：采用蓝银金属 V 标志，统一应用到 Sidebar、窗口、系统托盘与可执行文件图标。
- **布局与功能保持不变**：保留 Dashboard 卡片比例、4:3:3 底部布局、数字字阶、Sidebar 结构、纵向滚动与全部网络功能；Rust 后端、sing-box / Xray、系统代理、TUN、路由及数据逻辑未改动。

发行包内已包含 `Veyro/Veyro.exe` 主程序本体、运行所需的内核与 Geo 数据，无需另行编译或下载可执行文件，完整解压后即可使用：

1. 将压缩包完整解压到一个普通目录，例如 `D:\Apps\Veyro`。
2. 运行 `Veyro.exe`。首次启动会请求管理员权限，用于创建 TUN 虚拟网卡。
3. 在「订阅管理」或「代理节点」中添加自己的订阅或节点，选择节点后点击电源按钮连接。
4. 按需开启「系统代理」或「TUN 虚拟网卡」。

发行包**不包含任何节点、订阅、用户配置或登录凭据**。首次启动会在 `%APPDATA%\Veyro` 创建本地数据目录。每个 Release 同时提供 `.sha256` 校验文件。

## 功能亮点

### 精致的桌面界面
- 石墨深色与 Premium Clear Blue 雾白双主题，支持跟随 Windows 系统模式；所有页面共享同一套语义色、卡片材质与交互反馈。
- Dashboard 采用清晰的卡片层级：连接 Hero、实时上下行曲线、快捷操作、底部出口 / 节点 / 配置三卡 **4:3:3** 布局。
- 统一的数字字阶、等宽数字、图标槽、圆角与内边距；减少多余发光，保留蓝色科技感。
- 侧栏选中态、按钮、分段控件、Toggle、滚动区域与紧凑窗口响应式布局均经过实机打磨。

### 连接与核心管理
- 支持 **sing-box** 与 **Xray** 内核，自动处理配置生成、启动、停止、重载与异常退出清理。
- 协议覆盖 VMess、VLESS（TLS / Reality / Vision）、Trojan、Shadowsocks、SOCKS5 / HTTP(S)、Hysteria2、TUIC v5，具体取决于所选内核能力。
- 分享链接解析：`vmess://`、`vless://`、`trojan://`、`ss://`、`socks5://`、`http(s)://`、`hysteria2://`、`hy2://`、`tuic://`。
- 支持规则分流、全局代理、直连三种路由模式，以及绕过局域网、大陆直连、广告拦截和自定义规则。

### 系统集成
- **系统代理**：通过 WinINet 设置并刷新，关闭时恢复原始系统代理配置。
- **TUN 虚拟网卡**：自动创建 `Veyro` 适配器并接管系统流量；主程序以管理员权限运行以满足 Wintun 要求。
- **全机实时流量**：采样 Windows 物理网卡收发计数，核心停止时仍持续显示整机上下行速度与本机累计流量。
- **系统托盘**：显示主窗口、系统代理、路由模式、TUN、节点切换、内核启停/重载、经代理更新订阅、从剪贴板导入、复制代理命令、退出；托盘操作、勾选状态与主窗口界面实时同步。
- **关闭到托盘与单实例**：默认开启「关闭按钮最小化到托盘」，关闭窗口不中断代理；再次启动自动恢复已有窗口，不重复创建托盘图标。

### 节点、订阅与诊断
- 节点搜索、排序、分组、复制、批量导入、编辑与延迟/测速展示。
- 订阅更新、用量与到期信息、失败原因提示；支持经代理更新。
- 当前出口按实际生效路径显示：核心运行且系统代理或 TUN 接管流量时查询代理出口，否则查询本机直连出口。
- 原生 IP 信息页支持经代理 / 直连诊断查询、IP 评分、运营商、时区与坐标展示；同时保留内嵌第三方 IP 查询页面。
- 运行日志实时采集、级别过滤与清空。

## 系统要求

- Windows 10 / 11 x64（推荐 Windows 11）。
- Microsoft Edge WebView2 Runtime（Windows 11 通常已内置）。
- 管理员权限：用于 TUN 虚拟网卡创建、系统代理配置及内核进程管理。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面壳 | Tauri 2 |
| 核心控制面 | Rust workspace：`veyro-core` |
| 界面 | 原生 HTML / CSS / JavaScript，静态资源内嵌进可执行文件 |
| 上游内核 | sing-box 1.14.10、Xray 26.11.9、Wintun、Geo 数据 |
| 持久化 | `%APPDATA%\Veyro` 下的本地 JSON 配置，带原子写入与损坏备份 |

## 从源码构建

环境要求：Windows x64、Rust 1.82+（stable）、MSVC Build Tools、WebView2 Runtime。界面不需要 npm 或 Node 构建步骤。

```powershell
git clone https://github.com/DevinWu66/Veyro.git
cd Veyro
powershell -ExecutionPolicy Bypass -File scripts/build.ps1
```

脚本会运行 `veyro-core` 测试、构建 release 可执行文件，并将程序、runtime、图标、许可证与 README 组装到 `dist\Veyro`。仓库的 `runtime/bin` 已包含上游内核与规则数据；如需单独运行测试：

```powershell
cargo test -p veyro-core
```

首次构建需要从 Cargo 源下载依赖，耗时取决于网络与机器性能。前端资源在编译时嵌入，修改 `ui/` 后需要重新执行构建。

## 目录结构

```text
Veyro/
├─ Cargo.toml / Cargo.lock          Rust workspace 与依赖锁定
├─ crates/veyro-core/               配置生成、链接解析、存储、系统集成、服务状态机
├─ src-tauri/                       Tauri 壳、命令、托盘、窗口清单与图标
├─ ui/                              原生前端界面与视觉资源
├─ runtime/bin/                     sing-box、Xray、Geo 数据与 Wintun
├─ docs/brand/                      品牌图标源文件
├─ docs/screenshots/                README 展示截图（敏感信息已打码）
└─ scripts/                         构建、图标生成与快捷方式脚本
```

## 隐私说明

- 节点、订阅地址、内核配置与日志保存在本机数据目录，不会随源码或发行包分发。
- 应用不包含统计或遥测 SDK。
- 查询出口信息时会请求第三方 IP 服务；访问内嵌 IP 页面会加载第三方网站；更新订阅时会访问你配置的订阅地址。这些请求由对应功能触发。
- 公开仓库中的截图已对节点名称与地址、节点协议/传输/安全标签与延迟信息、公网出口 IP、订阅服务名称进行马赛克处理；源码中不包含真实订阅或节点凭据。

## 第三方组件与许可

Veyro 自身以 **GPL-3.0-only** 发布，见 [LICENSE](LICENSE)。随包提供的 sing-box、Xray、Wintun 及 Geo 数据归各自上游项目所有，并遵循其随附许可证；详见 `runtime/bin` 中的 LICENSE 文件。使用本项目及上游内核时请遵守当地适用法律法规。
