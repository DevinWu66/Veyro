function ensureRuleDraft() {
  if (!state.ruleDraft) {
    const s = state.db.settings;
    state.ruleDraft = { customDirect: (s.customDirect || []).join('\n'), customBlock: (s.customBlock || []).join('\n'), customProxy: (s.customProxy || []).join('\n') };
  }
  return state.ruleDraft;
}
function rulesDirty() {
  const d = ensureRuleDraft();
  const s = state.db.settings;
  return linesToList(d.customDirect).join('\n') !== (s.customDirect || []).join('\n') || linesToList(d.customBlock).join('\n') !== (s.customBlock || []).join('\n') || linesToList(d.customProxy).join('\n') !== (s.customProxy || []).join('\n');
}
function renderRoutingPage() {
  const s = state.db.settings;
  const draft = ensureRuleDraft();
  const dirty = rulesDirty();
  const modes = [
    { id: 'rule', name: '规则分流', desc: '中国大陆、私有地址与自定义规则直连，其余流量走当前节点。日常推荐。', icon: 'route' },
    { id: 'global', name: '全局代理', desc: '所有未显式阻断的流量全部经由当前代理节点访问，适合需要统一出口的场景。', icon: 'globe' },
    { id: 'direct', name: '全部直连', desc: '不使用代理节点，流量按本地网络直接发出；内核保持运行以便随时切换。', icon: 'wifi' }
  ];
  function toggleRow(ico, title, desc, field, on, disabled, extraClass) {
    return '<div class="toggle-row"><div class="toggle-ico">' + icon(ico) + '</div><div class="toggle-copy"><b>' + title + '</b><small>' + desc + '</small></div><button class="switch ' + (on ? 'on ' : '') + (extraClass || '') + '" data-action="toggle-field" data-field="' + field + '"' + (disabled ? ' disabled title="当前设置不可用"' : '') + ' aria-label="' + title + '"></button></div>';
  }
  const xrayTun = s.engine === 'xray';
  return '<div class="page page-routing">' + pageHead('分流路由', '用 Rust 生成内核路由配置，切换后自动热重载', '<span class="chip accent">' + esc(routeLabel(s.routeMode)) + '</span>') +
    '<div class="route-grid">' + modes.map((m) => '<button class="route-card ' + (s.routeMode === m.id ? 'active' : '') + '" data-action="set-route" data-mode="' + m.id + '"><div class="route-ico">' + icon(m.icon) + '</div><div class="route-check">' + icon('check', 'icon-sm') + '</div><div class="route-name">' + m.name + '</div><div class="route-desc">' + m.desc + '</div></button>').join('') + '</div>' +
    '<div class="routing-layout">' +
      '<div class="card section-card"><div class="section-head"><div><h3 class="section-title">' + icon('sliders', 'icon-sm') + '规则分流开关</h3><p class="section-desc">仅在选择「规则分流」时生效。内置 GeoSite CN 与 GeoIP CN 数据随程序提供。</p></div></div><div class="toggle-list">' +
        toggleRow('home', '绕过局域网与私有地址', '私有 IP、本机地址与常见内网域名不经过代理', 'bypassLan', s.bypassLan) +
        toggleRow('mapPin', '中国大陆地址直连', '命中 geosite-cn 与 geoip-cn 的流量直连，其余走代理', 'bypassCn', s.bypassCn) +
        toggleRow('shield', '拦截广告与追踪域名', '命中 geosite-category-ads-all 的请求由内核直接拒绝', 'blockAds', s.blockAds) +
        toggleRow('plug', 'TUN 虚拟网卡模式', xrayTun ? '当前选择 Xray 内核；TUN 仅由 sing-box 提供，切换内核后可用' : '通过虚拟网卡接管全局流量，需要管理员权限；仅内核运行时生效，停止内核会撤销实际接管并恢复直连，下次启动按此开关自动恢复', 'tunMode', s.tunMode, xrayTun, 'green') +
      '</div></div>' +
      '<div class="card section-card"><div class="section-head"><div><h3 class="section-title">' + icon('edit', 'icon-sm') + '自定义分流规则</h3><p class="section-desc">每行一个域名后缀、IP 或 CIDR。规则按「阻断 → 强制代理 → 国内直连 → 自定义直连」顺序匹配。</p></div></div>' +
        '<div class="rule-field"><label>强制走代理 <span class="hint">domain / IP / CIDR</span></label><textarea data-rule-field="customProxy" placeholder="example.com&#10;203.0.113.0/24">' + esc(draft.customProxy) + '</textarea></div>' +
        '<div class="rule-field"><label>始终直连 <span class="hint">domain / IP / CIDR</span></label><textarea data-rule-field="customDirect" placeholder="nas.internal.example&#10;10.0.0.0/8">' + esc(draft.customDirect) + '</textarea></div>' +
        '<div class="rule-field"><label>阻断访问 <span class="hint">domain / IP / CIDR</span></label><textarea data-rule-field="customBlock" placeholder="ads.example.com&#10;198.51.100.7">' + esc(draft.customBlock) + '</textarea></div>' +
        '<div class="rule-foot">' + (dirty ? '<span class="dirty-hint">有尚未保存的规则修改</span>' : '') + '<button class="btn btn-primary" data-action="save-rules">' + icon('save', 'icon-sm') + '保存并应用规则</button></div>' +
      '</div>' +
    '</div></div>';
}

function ensureSettingsDraft() {
  if (!state.settingsDraft) state.settingsDraft = clone(state.db.settings);
  return state.settingsDraft;
}
function settingsDirty() { return state.settingsDraft && JSON.stringify(state.settingsDraft) !== JSON.stringify(state.db.settings); }
function paintSettingsDirty() {
  const el = $('#settings-dirty');
  if (el) el.style.display = settingsDirty() ? 'inline-flex' : 'none';
}
function renderSettingsPage() {
  const d = ensureSettingsDraft();
  const db = state.db;
  const avail = state.boot.availability || {};
  const engines = [
    { id: 'sing-box', info: avail.singBox, desc: '推荐 · 全协议 + 实时流量统计' },
    { id: 'xray', info: avail.xray, desc: '经典内核 · VMess / VLESS / Reality' }
  ];
  const themes = [
    { id: 'dark', name: '石墨', cls: 'dark' },
    { id: 'light', name: '雾白', cls: 'light' },
    { id: 'system', name: '跟随系统', cls: 'system' }
  ];
  function draftSwitch(field, on, green) {
    return '<button class="switch ' + (on ? 'on ' : '') + (green ? 'green ' : '') + '" data-action="toggle-draft" data-field="' + field + '" aria-label="切换设置"></button>';
  }
  const themeCards = themes.map((t) => '<button class="theme-card ' + (d.theme === t.id ? 'active' : '') + '" data-action="pick-theme" data-theme="' + t.id + '"><div class="theme-swatch ' + t.cls + '"></div><div class="theme-name">' + (d.theme === t.id ? icon('check', 'icon-sm') : '') + t.name + '</div></button>').join('');
  const engineCards = engines.map((e) => '<button class="engine-card ' + (d.engine === e.id ? 'active' : '') + '" data-action="pick-engine" data-engine="' + e.id + '"><div class="eng-top"><b>' + e.id + '</b><span class="avail-dot ' + (e.info && e.info.available ? 'ok' : 'off') + '"></span></div><small title="' + esc(e.info ? e.info.version : '未找到') + '">' + esc(e.info && e.info.available ? e.info.version : '未找到内核文件') + '</small><small>' + esc(e.desc) + '</small></button>').join('');
  const actions = '<span class="dirty-banner" id="settings-dirty" style="display:' + (settingsDirty() ? 'inline-flex' : 'none') + '">' + icon('info', 'icon-sm') + '有未保存更改</span><button class="btn" data-action="reset-settings">' + icon('refresh', 'icon-sm') + '还原</button><button class="btn btn-primary" data-action="save-settings">' + icon('save', 'icon-sm') + '保存设置</button>';
  const sing = avail.singBox || {};
  const xray = avail.xray || {};
  return '<div class="page page-settings">' + pageHead('设置', '外观、内核、端口、系统集成与数据备份集中管理', actions) +
    '<div class="settings-layout">' +
      '<div class="card settings-card"><div class="section-head"><div><h3 class="section-title">' + icon('palette', 'icon-sm') + '外观与动效</h3><p class="section-desc">深色模式采用低饱和石墨、板岩与雾霾蓝；浅色模式采用明亮通透的 Premium Clear Blue 雾白与钢蓝。</p></div></div>' +
        '<div class="theme-options">' + themeCards + '</div>' +
        '<div class="toggle-list" style="margin-top:12px"><div class="toggle-row"><div class="toggle-ico">' + icon('activity') + '</div><div class="toggle-copy"><b>界面过渡与动效</b><small>页面与卡片入场、交互反馈动效；关闭后减少动画与过渡</small></div>' + draftSwitch('animations', d.animations) + '</div></div>' +
      '</div>' +
      '<div class="card settings-card"><div class="section-head"><div><h3 class="section-title">' + icon('cpu', 'icon-sm') + '内核与本地端口</h3><p class="section-desc">sing-box 默认提供实时流量统计；Xray 适合经典协议与 Reality。</p></div></div>' +
        '<div class="engine-options">' + engineCards + '</div>' +
        '<div class="field-grid"><div class="field"><label>本地混合代理端口</label><input type="number" min="1" max="65535" data-draft-field="clientPort" value="' + d.clientPort + '"><small>支持 HTTP 与 SOCKS5，监听 127.0.0.1</small></div><div class="field"><label>统计 / 控制 API 端口</label><input type="number" min="1" max="65534" data-draft-field="apiPort" value="' + d.apiPort + '"><small>Clash API，仅监听本机回环地址</small></div>' +
          '<div class="field"><label>日志级别</label><select data-draft-field="logLevel">' + ['debug', 'info', 'warn', 'error'].map((l) => '<option value="' + l + '"' + (d.logLevel === l ? ' selected' : '') + '>' + ({ debug: 'debug · 详细调试', info: 'info · 标准信息', warn: 'warn · 仅警告与错误', error: 'error · 仅错误' }[l]) + '</option>').join('') + '</select></div>' +
          '<div class="field" style="justify-content:flex-end"><div class="toggle-row" style="border:0;padding:0"><div class="toggle-copy"><b>启动时自动连接</b><small style="display:block;font-size:10.5px;color:var(--muted)">打开 Veyro 后自动启动内核</small></div>' + draftSwitch('autoStartCore', d.autoStartCore, true) + '</div></div>' +
        '</div>' + (d.engine === 'xray' && d.tunMode ? '<div class="engine-notice">当前草稿开启了 TUN；切回 sing-box 或关闭 TUN 后才能保存。</div>' : '') +
      '</div>' +
      '<div class="card settings-card"><div class="section-head"><div><h3 class="section-title">' + icon('shield', 'icon-sm') + '系统集成</h3><p class="section-desc">系统代理修改 Windows 当前用户设置，关闭时自动恢复原配置。</p></div></div>' +
        '<div class="toggle-list">' +
          '<div class="toggle-row"><div class="toggle-ico">' + icon('globe') + '</div><div class="toggle-copy"><b>Windows 系统代理</b><small>将 WinINet 代理指向 127.0.0.1:' + d.clientPort + '；仅内核运行时生效，停止内核会还原系统代理并恢复直连，下次启动按此开关自动恢复</small></div>' + draftSwitch('systemProxy', d.systemProxy, true) + '</div>' +
          '<div class="toggle-row"><div class="toggle-ico">' + icon('power') + '</div><div class="toggle-copy"><b>开机自动启动</b><small>写入当前用户启动项，登录 Windows 后自动运行 Veyro</small></div>' + draftSwitch('startWithWindows', d.startWithWindows) + '</div>' +
          '<div class="toggle-row"><div class="toggle-ico">' + icon('inbox') + '</div><div class="toggle-copy"><b>关闭按钮最小化到托盘</b><small>保留后台内核运行；点击窗口关闭按钮时隐藏到托盘，可从托盘重新打开或退出</small></div>' + draftSwitch('minimizeToTray', d.minimizeToTray) + '</div>' +
        '</div>' +
      '</div>' +
      '<div class="card settings-card"><div class="section-head"><div><h3 class="section-title">' + icon('database', 'icon-sm') + '数据、备份与关于</h3><p class="section-desc">所有配置保存在本地 JSON 文件中，内核配置实时生成，可随时备份迁移。</p></div></div>' +
        '<div class="info-list"><div class="info-row"><span class="k">数据目录</span><span class="v">' + esc(state.boot.dataDir) + '</span></div><div class="info-row"><span class="k">运行时目录</span><span class="v">' + esc(state.boot.runtimeDir) + '</span></div><div class="info-row"><span class="k">sing-box</span><span class="v">' + esc(sing.available ? sing.version : '未检测到') + '</span></div><div class="info-row"><span class="k">Xray</span><span class="v">' + esc(xray.available ? xray.version : '未检测到') + '</span></div><div class="info-row"><span class="k">Veyro</span><span class="v">v' + esc(state.boot.appVersion) + ' · ' + esc(state.boot.os) + '</span></div></div>' +
        '<div class="data-actions"><button class="btn" data-action="open-data-dir">' + icon('folder', 'icon-sm') + '打开数据目录</button><button class="btn" data-action="open-program-dir">' + icon('external', 'icon-sm') + '打开程序目录</button><button class="btn" data-action="export-backup">' + icon('export', 'icon-sm') + '导出备份</button><label class="btn" for="backup-input" style="cursor:pointer">' + icon('import', 'icon-sm') + '导入备份</label><input type="file" id="backup-input" accept=".json,application/json" hidden></div>' +
        '<div class="data-actions"><button class="btn" data-action="restart-core-settings">' + icon('refresh', 'icon-sm') + '重载配置 / 重启内核</button><button class="btn" data-action="clear-statistics">' + icon('trash', 'icon-sm') + '清除服务器统计</button></div>' +
        '<div class="form-hint">备份包含节点、订阅、分组与设置，不包含内核缓存。导入前会停止内核；导出的文件可能含节点凭据，请妥善保管。</div>' +
      '</div>' +
    '</div></div>';
}

function renderLogsPage() {
  const actions = '<button class="btn" data-action="refresh-logs">' + icon('refresh', 'icon-sm') + '刷新</button><button class="btn btn-danger" data-action="clear-logs">' + icon('trash', 'icon-sm') + '清空日志</button>';
  const levels = [['all', '全部'], ['info', '信息'], ['warn', '警告'], ['error', '错误'], ['debug', '调试']];
  return '<div class="page page-logs">' + pageHead('运行日志', '实时采集内核标准输出、错误输出与 Veyro 操作记录', actions) +
    '<div class="log-toolbar"><div class="log-filters">' + levels.map(([id, label]) => '<button class="filter-chip ' + (state.logView.level === id ? 'active' : '') + '" data-action="set-log-level" data-level="' + id + '">' + label + '</button>').join('') + '</div><div class="search-box log-search">' + icon('search', 'icon-sm') + '<input id="log-search" type="search" placeholder="过滤日志内容…" value="' + esc(state.logView.search) + '"></div></div>' +
    '<div class="log-console" id="log-console"><div class="log-console-head"><span class="log-dots"><i></i><i></i><i></i></span><span>Veyro Runtime · 实时日志</span><span id="log-count" style="margin-left:auto"></span></div><div class="log-list" id="log-list">' + logListHtml() + '</div></div></div>';
}
function filteredLogs() {
  const f = state.logView;
  const term = f.search.trim().toLowerCase();
  return state.logs.filter((log) => (f.level === 'all' || log.level === f.level) && (!term || (log.message + ' ' + log.source).toLowerCase().indexOf(term) >= 0));
}
function logListHtml() {
  const list = filteredLogs();
  if (!state.logs.length) return '<div class="log-empty">' + icon('terminal', 'icon-lg') + '<span>暂无日志。启动内核或执行操作后，记录会实时出现在这里。</span></div>';
  if (!list.length) return '<div class="log-empty">' + icon('search', 'icon-lg') + '<span>没有符合当前筛选条件的日志条目。</span></div>';
  return list.map((log) => '<div class="log-row ' + esc(log.level) + '"><span class="log-time">' + formatTimestamp(log.ts, true) + '</span><span class="log-level ' + esc(log.level) + '">' + esc(log.level) + '</span><span class="log-source" title="' + esc(log.source) + '">' + esc(log.source) + '</span><span class="log-message">' + esc(log.message) + '</span></div>').join('');
}
function paintLogList() {
  const box = $('#log-list');
  if (!box) return;
  const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 90;
  box.innerHTML = logListHtml();
  const count = $('#log-count');
  if (count) count.textContent = filteredLogs().length + ' / ' + state.logs.length + ' 条';
  if (nearBottom) box.scrollTop = box.scrollHeight;
}

function exitIpAreaHtml() {
  const auto = state.ipExit.mode === null;
  const e = auto ? state.exit : state.ipExit;
  const status = state.status || {};
  const activeVia = auto ? (e.data ? !!e.data.viaProxy : !!(status.running && (status.systemProxy || status.tunMode) && status.routeMode !== 'direct')) : !!e.viaProxy;
  const modeButtons = '<div class="segmented ip-mode"><button class="seg-btn ' + (activeVia ? 'active' : '') + '" data-action="ip-mode" data-proxy="true">经代理查询</button><button class="seg-btn ' + (!activeVia ? 'active' : '') + '" data-action="ip-mode" data-proxy="false">直连查询</button></div>';
  if (e.loading && !e.data) {
    return '<div class="ip-layout"><div class="card ip-hero"><div class="ip-top"><span class="chip accent">正在查询出口…</span>' + modeButtons + '</div><div class="exit-skeleton" style="margin-top:28px"><div class="skeleton-line" style="width:42%;height:26px"></div><div class="skeleton-line" style="width:58%"></div><div class="skeleton-line" style="width:34%"></div><div class="skeleton-line" style="width:72%;margin-top:26px"></div></div></div><div class="ip-detail-grid">' + Array.from({length:4}).map(() => '<div class="card ip-tile"><div class="skeleton-line" style="width:40%"></div><div class="skeleton-line" style="width:64%;height:18px"></div></div>').join('') + '</div></div>';
  }
  if (!e.data) {
    return '<div class="ip-layout"><div class="card ip-hero"><div class="ip-top"><span class="chip red"><span class="dot"></span>查询失败</span>' + modeButtons + '</div><div class="exit-error" style="margin-top:24px"><div class="confirm-icon warm" style="margin-bottom:6px">' + icon('globe') + '</div><b>暂时无法获取出口信息</b><small style="max-height:72px">' + esc(e.error || '网络不可达') + '</small><div style="display:flex;gap:8px;margin-top:8px"><button class="btn btn-primary" data-action="refresh-exit">' + icon('refresh', 'icon-sm') + '重新查询</button><button class="btn" data-action="open-external" data-url="https://ip.net.coffee/">' + icon('external', 'icon-sm') + '在浏览器打开 ip.net.coffee</button></div></div></div><div class="ip-detail-grid"></div></div>';
  }
  const d = e.data;
  const loc = [d.country, d.region, d.city].filter(Boolean).join(' · ') || '未知位置';
  const sub = [d.region, d.city].filter(Boolean).join(', ');
  const viaText = d.viaProxy ? '经本地代理出口' : (auto ? '实际直连出口' : (e.viaProxy ? '内核未运行，已回退为直连查询' : '直连出口'));
  return '<div class="ip-layout"><div class="card ip-hero"><div class="ip-top"><span class="chip ' + (d.viaProxy ? 'green' : '') + '"><span class="dot"></span>' + viaText + '</span>' + modeButtons + '</div>' +
    '<div class="ip-identity"><div class="ip-flag">' + flagEmoji(d.countryCode) + '</div><div style="min-width:0"><div class="ip-address">' + esc(d.ip || '未知 IP') + '</div><div class="ip-country">' + flagEmoji(d.countryCode) + ' ' + esc(d.country || '未知国家/地区') + (sub ? ' <span class="muted" style="font-weight:450">· ' + esc(sub) + '</span>' : '') + '</div><div class="ip-sub">' + esc(d.isp || '未知运营商') + (d.timezone ? ' · ' + esc(d.timezone) : '') + '</div></div></div>' +
    '<div class="ip-actions"><button class="btn btn-primary" data-action="refresh-exit">' + icon('refresh', 'icon-sm') + '刷新出口信息</button><button class="btn" data-action="copy-ip">' + icon('copy', 'icon-sm') + '复制 IP</button><button class="btn" data-action="open-external" data-url="https://ip.net.coffee/">' + icon('external', 'icon-sm') + '打开 IP 查询网站</button></div></div>' +
    '<div><div class="ip-detail-grid"><div class="card ip-tile wide"><div class="ip-tile-label">' + icon('wifi', 'icon-sm') + '运营商 / ISP</div><div class="ip-tile-value">' + esc(d.isp || '未知') + '</div></div><div class="card ip-tile"><div class="ip-tile-label">' + icon('star', 'icon-sm') + 'IP 纯净度评分</div><div class="ip-tile-value"><div class="ip-trust"><span class="score-number">' + esc(d.trustScore != null ? formatTrustScore(d.trustScore) : '--') + '</span><span class="score-tier">' + esc(scoreTier(d.trustScore)) + '</span></div></div></div><div class="card ip-tile"><div class="ip-tile-label">' + icon('plug', 'icon-sm') + '接入类型</div><div class="ip-tile-value">' + esc(d.connectionType || '未知') + '</div></div><div class="card ip-tile"><div class="ip-tile-label">' + icon('globe', 'icon-sm') + '国家 / 地区</div><div class="ip-tile-value">' + esc(d.country || '未知') + ' <span class="muted">(' + esc(d.countryCode || '—') + ')</span></div></div><div class="card ip-tile"><div class="ip-tile-label">' + icon('clock', 'icon-sm') + '时区</div><div class="ip-tile-value mono">' + esc(d.timezone || '未知') + '</div></div><div class="card ip-tile"><div class="ip-tile-label">' + icon('mapPin', 'icon-sm') + '坐标</div><div class="ip-tile-value mono">' + Number(d.latitude || 0).toFixed(3) + ', ' + Number(d.longitude || 0).toFixed(3) + '</div></div></div><div class="ip-source-note">数据由 ' + esc(d.source || 'ipwho.is') + ' 提供 · 最近刷新 ' + esc(formatRelative(e.lastAt || Date.now())) + ' · ' + (auto ? '当前显示本机实际生效的出口路径。' : '手动诊断查询会从指定的代理或直连路径发出。') + '</div></div></div>';
}
function renderIpPage() {
  const web = state.ipView !== 'native';
  const tabs = '<div class="segmented ip-view-tabs"><button class="seg-btn ' + (web ? 'active' : '') + '" data-action="ip-view" data-view="web">ip.net.coffee</button><button class="seg-btn ' + (!web ? 'active' : '') + '" data-action="ip-view" data-view="native">原生信息</button></div>';
  const actions = tabs + (web ? '<button class="btn" data-action="ip-web-refresh">' + icon('refresh', 'icon-sm') + '刷新网页</button><button class="btn" data-action="open-external" data-url="https://ip.net.coffee/">' + icon('external', 'icon-sm') + '在浏览器打开</button>' : '');
  let body = '';
  if (web) {
    const err = state.ipOverlayError;
    const stateHtml = err
      ? '<div class="ip-embed-state"><div class="confirm-icon warm">' + icon('info') + '</div><b>内嵌 IP 查询网页初始化失败</b><span>' + esc(err) + '</span><button class="btn btn-primary" data-action="ip-view-web">' + icon('refresh', 'icon-sm') + '重试</button></div>'
      : '<div class="ip-embed-state"><div class="ip-embed-orb"></div><b>正在接入 ip.net.coffee</b><span>内嵌查询页正在当前卡片中加载…</span></div>';
    body = '<div class="card ip-embed-card"><div id="ip-webview-slot" class="ip-embed-slot"><div class="ip-embed-placeholder" id="ip-web-placeholder">' + stateHtml + '</div></div></div>';
  } else {
    body = '<div data-exit-area="ip">' + exitIpAreaHtml() + '</div>';
  }
  return '<div class="page page-ip ' + (web ? 'page-ip-web' : 'page-ip-native') + '">' + pageHead('IP 查询', '', actions) + body + '</div>';
}

function modalShell(title, subtitle, body, footer, narrow) {
  return '<div class="modal-backdrop" data-action="close-modal"><div class="modal ' + (narrow ? 'narrow' : '') + '" role="dialog" aria-modal="true"><div class="modal-head"><div><h2 class="modal-title">' + title + '</h2>' + (subtitle ? '<p class="modal-sub">' + subtitle + '</p>' : '') + '</div><button type="button" class="modal-close" data-action="close-modal" aria-label="关闭">' + icon('x') + '</button></div>' + body + (footer ? '<div class="modal-foot">' + footer + '</div>' : '') + '</div></div>';
}
function modalHtml(m) {
  if (m.type === 'profile') return profileModalHtml(m);
  if (m.type === 'import') return importModalHtml(m);
  if (m.type === 'sub') return subscriptionModalHtml(m);
  if (m.type === 'rename') return renameModalHtml(m);
  if (m.type === 'confirm') {
    return modalShell(m.title, '', '<div class="modal-body"><div class="confirm-icon ' + (m.danger ? '' : 'warm') + '">' + icon(m.iconName || 'info') + '</div><p class="confirm-text">' + m.message + '</p></div>', '<button type="button" class="btn" data-action="close-modal">取消</button><button type="button" class="btn ' + (m.danger ? 'btn-danger' : 'btn-primary') + '" data-action="' + m.action + '">' + esc(m.confirmLabel || '确定') + '</button>', true);
  }
  return modalShell('操作', '', '<div class="modal-body"><p class="confirm-text">未知对话框类型</p></div>', '<button type="button" class="btn" data-action="close-modal">关闭</button>', true);
}
function textField(label, field, value, opts) {
  const o = opts || {};
  const attrs = (o.type ? ' type="' + o.type + '"' : '') + (o.min != null ? ' min="' + o.min + '"' : '') + (o.max != null ? ' max="' + o.max + '"' : '') + (o.placeholder ? ' placeholder="' + esc(o.placeholder) + '"' : '') + (o.autofocus ? ' autofocus' : '');
  return '<div class="field ' + (o.span ? 'span-2' : '') + '"><label>' + label + '</label><input data-field="' + field + '"' + attrs + ' value="' + esc(value == null ? '' : value) + '">' + (o.small ? '<small>' + o.small + '</small>' : '') + '</div>';
}
function selectField(label, field, value, options, opts) {
  const o = opts || {};
  return '<div class="field ' + (o.span ? 'span-2' : '') + '"><label>' + label + '</label><select data-field="' + field + '">' + options.map((opt) => { const val = Array.isArray(opt) ? opt[0] : opt; const text = Array.isArray(opt) ? opt[1] : opt; return '<option value="' + esc(val) + '"' + (String(value) === String(val) ? ' selected' : '') + '>' + esc(text) + '</option>'; }).join('') + '</select>' + (o.small ? '<small>' + o.small + '</small>' : '') + '</div>';
}
function checkField(label, field, checked, span) {
  return '<label class="check-line ' + (span ? 'span-2' : '') + '"><input type="checkbox" data-field="' + field + '"' + (checked ? ' checked' : '') + '>' + label + '</label>';
}
function profileModalHtml(m) {
  const p = m.data;
  const isEdit = m.mode === 'edit';
  const protocols = Object.keys(PROTO_META).map((id) => [id, protocolLabel(id)]);
  let auth = '';
  if (p.protocol === 'vmess') {
    auth = textField('UUID', 'uuid', p.uuid, { span: true, placeholder: '例如 11111111-1111-4111-8111-111111111111' }) +
      '<div class="field"><label>加密方式 (security)</label><select data-field="security">' + ['auto', 'aes-128-gcm', 'chacha20-poly1305', 'none', 'zero'].map((s) => '<option value="' + s + '"' + (p.security === s ? ' selected' : '') + '>' + s + '</option>').join('') + '</select></div>' +
      textField('Alter ID', 'alterId', p.alterId, { type: 'number', min: 0, max: 65535 });
  } else if (p.protocol === 'vless') {
    auth = textField('UUID', 'uuid', p.uuid, { placeholder: '用户标识 UUID' }) + textField('流控 Flow', 'flow', p.flow, { placeholder: 'xtls-rprx-vision（可留空）' });
  } else if (p.protocol === 'trojan' || p.protocol === 'hysteria2') {
    auth = textField(p.protocol === 'hysteria2' ? '认证密码' : 'Trojan 密码', 'password', p.password, { span: true, type: 'password', placeholder: '节点认证密码' });
  } else if (p.protocol === 'shadowsocks') {
    auth = '<div class="field"><label>加密方式 (method)</label><select data-field="security">' + ['aes-256-gcm', 'aes-128-gcm', 'chacha20-ietf-poly1305', 'chacha20-poly1305', '2022-blake3-aes-128-gcm', '2022-blake3-aes-256-gcm', 'none'].map((s) => '<option value="' + s + '"' + (p.security === s ? ' selected' : '') + '>' + s + '</option>').join('') + '</select></div>' + textField('密码', 'password', p.password, { type: 'password', placeholder: 'Shadowsocks 密码' });
  } else if (p.protocol === 'socks' || p.protocol === 'http') {
    auth = textField('用户名', 'username', p.username, { placeholder: '可留空' }) + textField('密码', 'password', p.password, { type: 'password', placeholder: '可留空' });
  } else if (p.protocol === 'tuic') {
    auth = textField('UUID', 'uuid', p.uuid, { placeholder: 'TUIC UUID' }) + textField('密码', 'password', p.password, { type: 'password', placeholder: 'TUIC 密码' });
  }
  const transportProtocol = ['vmess', 'vless', 'trojan'].indexOf(p.protocol) >= 0;
  const network = transportProtocol ? (p.network || 'tcp') : 'tcp';
  let tlsFields = '';
  if (p.protocol === 'vmess') {
    tlsFields += '<div class="field"><label>TLS 加密</label><label class="check-line" style="min-height:36px"><input type="checkbox" data-field="tls"' + (p.tls ? ' checked' : '') + '> 启用传输层 TLS</label></div>';
  } else if (p.protocol === 'vless') {
    tlsFields += selectField('传输层安全', 'security', p.security, [['none', '无 TLS'], ['tls', 'TLS'], ['reality', 'Reality']]);
  } else if (p.protocol === 'trojan') {
    tlsFields += selectField('传输层安全', 'security', p.security, [['tls', 'TLS'], ['reality', 'Reality'], ['none', '无 TLS（不推荐）']]);
  } else if (p.protocol === 'hysteria2' || p.protocol === 'tuic') {
    tlsFields += '<div class="field"><label>传输层安全</label><input value="TLS（协议强制）" disabled></div>';
  }
  const showSni = ['vmess', 'vless', 'trojan', 'hysteria2', 'tuic'].indexOf(p.protocol) >= 0;
  const tlsActive = p.protocol === 'vmess' ? !!p.tls : (p.protocol === 'vless' || p.protocol === 'trojan') ? p.security !== 'none' : (p.protocol === 'hysteria2' || p.protocol === 'tuic');
  if (showSni) {
    tlsFields += textField('SNI（服务器名称）', 'sni', p.sni, { placeholder: '可留空，默认使用主机名' });
    if (tlsActive) tlsFields += textField('uTLS 指纹', 'fingerprint', p.fingerprint, { placeholder: 'chrome / firefox / safari / random' });
    if (p.security === 'reality') tlsFields += textField('Reality 公钥 (pbk)', 'publicKey', p.publicKey, { span: true, placeholder: 'Reality public key' }) + textField('Reality Short ID', 'shortId', p.shortId, { placeholder: '可留空' });
    tlsFields += '<div class="field"><label>证书校验</label><label class="check-line" style="min-height:36px"><input type="checkbox" data-field="allowInsecure"' + (p.allowInsecure ? ' checked' : '') + '> 允许不安全证书</label></div>';
  }
  let transportFields = '';
  if (transportProtocol) {
    transportFields += '<div class="field"><label>传输方式</label><select data-field="network">' + [['tcp', 'TCP / Raw'], ['ws', 'WebSocket'], ['grpc', 'gRPC'], ['h2', 'HTTP / 2']].map((o) => '<option value="' + o[0] + '"' + (network === o[0] ? ' selected' : '') + '>' + o[1] + '</option>').join('') + '</select></div>';
    if (network === 'ws' || network === 'h2') {
      transportFields += textField('Host 请求头', 'host', p.host, { placeholder: network === 'ws' ? 'cdn.example.com（可留空）' : 'example.com' });
      transportFields += textField('路径 Path', 'path', p.path || (network === 'ws' ? '/' : '/'), { placeholder: '/ws' });
    } else if (network === 'grpc') {
      transportFields += textField('gRPC Service Name', 'serviceName', p.serviceName, { placeholder: '例如 grpc-svc' });
    }
  }
  const groupOpts = state.db.groups.map((g) => [g.id, g.name]);
  const body = '<form id="profile-form"><div class="modal-body"><div class="form-grid">' +
    '<div class="form-section-title">基础信息</div>' +
    textField('节点名称', 'name', p.name, { placeholder: '例如 东京 · 主力线路' }) +
    selectField('协议', 'protocol', p.protocol, protocols) +
    textField('服务器地址', 'address', p.address, { placeholder: 'example.com 或 IP 地址' }) +
    textField('端口', 'port', p.port, { type: 'number', min: 1, max: 65535 }) +
    '<div class="form-section-title">认证与凭据</div>' + auth +
    '<div class="form-section-title">TLS 与传输</div>' + (tlsFields || '<div class="field span-2"><small style="color:var(--muted)">该协议使用明文传输或由协议本身管理安全层，无需额外 TLS 参数。</small></div>') + transportFields +
    '<div class="form-section-title">分组</div>' + selectField('所属分组', 'groupId', p.groupId, groupOpts, { span: true, small: '订阅更新时会按服务器、端口与凭据重新匹配节点，保留当前分组内的独立配置。' }) +
    '<div class="form-hint span-2">保存后节点仅在本机配置中生效，不会自动连接。白名单协议由 Rust 内核适配器实时生成配置。</div>' +
  '</div></div><div class="modal-foot"><button type="button" class="btn" data-action="close-modal">取消</button><button type="submit" class="btn btn-primary">' + icon('save', 'icon-sm') + (isEdit ? '保存修改' : '添加节点') + '</button></div></form>';
  return modalShell(isEdit ? '编辑节点' : '添加代理节点', '手动配置协议、认证与传输参数；所有平台适配均在本地完成。', body, '', false);
}
function importModalHtml(m) {
  const groupOpts = state.db.groups.map((g) => [g.id, g.name]);
  const body = '<form id="import-form"><div class="modal-body"><div class="field"><label>分享链接 / Base64 订阅文本</label><textarea id="import-text" class="textarea" style="min-height:190px" data-field="text" placeholder="vmess://...&#10;vless://...&#10;trojan://...&#10;或整段 Base64 编码内容" autofocus>' + esc(m.text || '') + '</textarea><small>每行一个链接，也支持整段 Base64 编码的订阅内容。重复节点会自动跳过。</small></div><div class="field" style="margin-top:13px"><label>导入到分组</label><select data-field="groupId">' + groupOpts.map((g) => '<option value="' + esc(g[0]) + '"' + (m.groupId === g[0] ? ' selected' : '') + '>' + esc(g[1]) + '</option>').join('') + '</select></div><div class="form-hint">支持 vmess://、vless://（含 Reality）、trojan://、ss://、socks5://、http://、hysteria2:// 与 tuic://。导入过程中会校验凭据并按协议与端点去重。</div></div><div class="modal-foot"><button type="button" class="btn" data-action="import-paste">' + icon('copy', 'icon-sm') + '从剪贴板粘贴</button><button type="button" class="btn" data-action="close-modal">取消</button><button type="submit" class="btn btn-primary">' + icon('import', 'icon-sm') + '开始导入</button></div></form>';
  return modalShell('批量导入节点', '粘贴分享链接或订阅原文，Rust 解析器会逐个识别并去重。', body, '', false);
}
function subscriptionModalHtml(m) {
  const body = '<form id="sub-form"><div class="modal-body"><div class="form-grid">' + textField('订阅名称（可选）', 'name', m.name || '', { span: true, placeholder: '留空则使用订阅标题或域名' }) + textField('订阅地址', 'url', m.url || '', { span: true, type: 'url', placeholder: 'https://example.com/api/v1/client/subscribe?token=...', autofocus: true }) + '<div class="form-hint span-2">Veyro 使用兼容 v2rayN 的 User-Agent 拉取订阅，并解析 subscription-userinfo 响应头中的上传、下载、总量与到期时间。订阅地址只保存在本机，界面中仅展示域名与路径。</div></div></div><div class="modal-foot"><button type="button" class="btn" data-action="close-modal">取消</button><button type="submit" class="btn btn-primary">' + icon('layers', 'icon-sm') + '添加并拉取</button></div></form>';
  return modalShell('添加订阅', '输入订阅 URL，Veyro 会立即拉取、解析节点并保存分组。', body, '', false);
}
function renameModalHtml(m) {
  const body = '<form id="rename-form"><div class="modal-body"><div class="field"><label>分组名称</label><input data-field="name" value="' + esc(m.name || '') + '" maxlength="48" autofocus></div></div><div class="modal-foot"><button type="button" class="btn" data-action="close-modal">取消</button><button type="submit" class="btn btn-primary">保存名称</button></div></form>';
  return modalShell('重命名分组', '仅修改显示名称，不影响节点与订阅内容。', body, '', true);
}
