const NAV_ITEMS = [
  { id: 'dashboard', label: '仪表盘', icon: 'dashboard' },
  { id: 'profiles', label: '代理节点', icon: 'server' },
  { id: 'subscriptions', label: '订阅管理', icon: 'layers' },
  { id: 'routing', label: '分流路由', icon: 'route' },
  { id: 'logs', label: '运行日志', icon: 'terminal' },
  { id: 'ip', label: 'IP 查询', icon: 'mapPin' },
  { id: 'settings', label: '设置', icon: 'settings' }
];
const PROTO_META = {
  vmess: { label: 'VMess', short: 'VM' },
  vless: { label: 'VLESS', short: 'VL' },
  trojan: { label: 'Trojan', short: 'TR' },
  shadowsocks: { label: 'Shadowsocks', short: 'SS' },
  socks: { label: 'SOCKS5', short: 'S5' },
  http: { label: 'HTTP', short: 'HT' },
  hysteria2: { label: 'Hysteria2', short: 'HY2' },
  tuic: { label: 'TUIC', short: 'TUIC' }
};
const ROUTE_LABELS = { rule: '规则分流', global: '全局代理', direct: '全部直连' };

const state = {
  boot: null,
  db: null,
  status: null,
  page: 'dashboard',
  busy: null,
  testingIds: new Set(),
  speedTestingIds: new Set(),
  testAbort: false,
  ipView: 'native',
  ipOverlayVisible: false,
  ipOverlayError: null,
  profileSort: 'default',
  search: '',
  groupFilter: 'all',
  samplesDown: [],
  samplesUp: [],
  logs: [],
  logView: { level: 'all', search: '' },
  exit: { loading: false, data: null, error: null, lastAt: 0, requestId: 0 },
  ipExit: { loading: false, data: null, error: null, lastAt: 0, requestId: 0, mode: null, viaProxy: false },
  modal: null,
  settingsDraft: null,
  ruleDraft: null,
  polling: false,
  syncing: false,
  syncQueued: false,
  lastStatusKey: '',
  tauriWindow: null
};

const $ = (selector, root) => (root || document).querySelector(selector);
const $$ = (selector, root) => Array.from((root || document).querySelectorAll(selector));

function esc(value) {
  return String(value == null ? '' : value).replace(/[&<>"']/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch]));
}
function clone(value) { return JSON.parse(JSON.stringify(value)); }
function nowMs() { return Date.now(); }
function formatTimestamp(ts, withMs) {
  if (!ts) return '--:--:--';
  const d = new Date(ts);
  const pad = (n, l) => String(n).padStart(l || 2, '0');
  let out = pad(d.getHours()) + ':' + pad(d.getMinutes()) + ':' + pad(d.getSeconds());
  if (withMs) out += '.' + pad(d.getMilliseconds(), 3);
  return out;
}
function formatDateTime(ts) {
  if (!ts) return '—';
  const d = new Date(ts);
  if (isNaN(d.getTime())) return '—';
  const pad = (n) => String(n).padStart(2, '0');
  return d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate()) + ' ' + pad(d.getHours()) + ':' + pad(d.getMinutes());
}
function formatRelative(ts) {
  if (!ts) return '从未更新';
  const diff = Math.max(0, Date.now() - ts);
  if (diff < 60000) return '刚刚';
  if (diff < 3600000) return Math.floor(diff / 60000) + ' 分钟前';
  if (diff < 86400000) return Math.floor(diff / 3600000) + ' 小时前';
  return formatDateTime(ts);
}
function formatExpire(seconds) {
  if (!seconds || seconds <= 0) return '长期有效';
  return formatDateTime(seconds * 1000);
}
function formatBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return n + ' B';
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = n;
  let index = -1;
  while (value >= 1024 && index < units.length - 1) { value /= 1024; index++; }
  return value.toFixed(value >= 100 ? 0 : value >= 10 ? 1 : 2) + ' ' + units[index];
}
function formatSpeedParts(bytesPerSec) {
  const n = Number(bytesPerSec) || 0;
  if (n < 1024) return { value: n.toFixed(0), unit: 'B/s' };
  if (n < 1048576) return { value: (n / 1024).toFixed(1), unit: 'KB/s' };
  if (n < 1073741824) return { value: (n / 1048576).toFixed(2), unit: 'MB/s' };
  return { value: (n / 1073741824).toFixed(2), unit: 'GB/s' };
}
function formatUptime(totalSeconds) {
  const s = Math.max(0, Math.floor(Number(totalSeconds) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  return [h, m, sec].map((v) => String(v).padStart(2, '0')).join(':');
}
const LOCAL_FLAG_CODES = new Set(["ae","ar","at","au","be","br","ca","ch","cl","cn","cz","de","dk","eg","es","fi","fr","gb","gr","hk","hu","id","ie","il","in","it","jp","ke","kr","mo","mx","my","ng","nl","no","nz","ph","pl","pt","ro","ru","sa","se","sg","th","tr","tw","ua","us","vn","za"]);
function flagEmoji(code) {
  const cc = String(code || '').trim().toUpperCase();
  if (!/^[A-Z]{2}$/.test(cc)) return '<span class="flag-globe">🌐</span>';
  const file = cc.toLowerCase() === 'uk' ? 'gb' : cc.toLowerCase();
  const src = LOCAL_FLAG_CODES.has(file) ? 'flags/' + file + '.png' : ('https://ip.net.coffee/favicons/flags/' + file + '.png');
  return '<img class="flag-img" src="' + src + '" alt="" draggable="false">';
}
function latencyClass(ms) {
  if (ms == null) return 'none';
  if (ms <= 160) return 'good';
  if (ms <= 380) return 'mid';
  return 'bad';
}
function routeLabel(mode) { return ROUTE_LABELS[mode] || '规则分流'; }
function isInfoProfile(p) { return /剩余流量|套餐到期|到期时间|官网|防失联|电报群|最新网址|发布页|流量重置|下次重置/.test(p.name || ''); }
function formatTrustScore(score) { if (score == null || isNaN(Number(score))) return '--'; const n = Number(score); return Number.isInteger(n) ? String(n) : n.toFixed(2).replace(/0+$/, '').replace(/\.$/, ''); }
function scoreTier(score) { if (score == null || isNaN(Number(score))) return '暂无评分'; const n = Number(score); if (n >= 95) return '极度纯净'; if (n >= 80) return '纯净'; if (n >= 50) return '良好'; if (n >= 25) return '中性'; return '可疑'; }
function protocolLabel(protocol) { return (PROTO_META[protocol] || { label: protocol }).label; }
function protocolShort(protocol) { return (PROTO_META[protocol] || { short: 'PX' }).short; }
function groupById(id) { return state.db ? state.db.groups.find((g) => g.id === id) : null; }
function activeProfile() {
  if (!state.db || !state.db.settings.selectedProfile) return null;
  return state.db.profiles.find((p) => p.id === state.db.settings.selectedProfile) || null;
}
function linesToList(value) { return String(value || '').split(/[\r\n,]+/).map((s) => s.trim()).filter(Boolean); }
function cleanError(error) {
  if (!error) return '操作失败';
  if (typeof error === 'string') return error;
  if (error.message) return error.message;
  try { return JSON.stringify(error); } catch (_) { return String(error); }
}
function api(command, args) {
  if (!window.__TAURI__ || !window.__TAURI__.core) return Promise.reject(new Error('Tauri IPC 尚未就绪'));
  return window.__TAURI__.core.invoke(command, args || {});
}

function toast(message, type, duration) {
  const root = $('#toast-root');
  if (!root) return;
  const kind = type || 'info';
  const icons = { success: 'check', error: 'x', warn: 'info', info: 'info' };
  const el = document.createElement('div');
  el.className = 'toast ' + kind;
  el.innerHTML = '<div class="t-icon">' + icon(icons[kind] || 'info', 'icon-sm') + '</div><div class="t-msg"></div>';
  $('.t-msg', el).textContent = String(message || '');
  root.appendChild(el);
  const remove = () => { el.classList.add('leaving'); setTimeout(() => el.remove(), 240); };
  const timer = setTimeout(remove, duration || (kind === 'error' ? 5600 : 3300));
  el.addEventListener('click', () => { clearTimeout(timer); remove(); });
}

async function reloadData() {
  const boot = await api('get_bootstrap');
  state.boot = boot;
  state.db = boot.db;
  state.status = boot.status;
  if (state.groupFilter !== 'all' && !state.db.groups.some((g) => g.id === state.groupFilter)) state.groupFilter = 'all';
  applyAppearance();
  paintSidebar();
  requestTraySync();
}

function statusKey(cur) {
  cur = cur || {};
  return (cur.running ? '1' : '0') + '|' + (cur.profileId || '') + '|' + (cur.engine || '') + '|' + (cur.systemProxy ? '1' : '0') + '|' + (cur.tunMode ? '1' : '0') + '|' + (cur.routeMode || '') + '|' + (cur.selectedProfile || '');
}
function requestTraySync() {
  if (!window.__TAURI__ || !window.__TAURI__.core) return;
  api('sync_tray').catch(() => {});
}
// Pull a full backend snapshot after tray actions or other out-of-page mutations.
async function syncFromBackend(source) {
  if (!state.db) return;
  if (state.syncing) { state.syncQueued = true; return; }
  state.syncing = true;
  try {
    do {
      state.syncQueued = false;
      const settingsDraftDirty = !!state.settingsDraft && settingsDirty();
      const ruleDraftDirty = !!state.ruleDraft && rulesDirty();
      const prevKey = statusKey(state.status);
      await reloadData();
      if (state.settingsDraft && !settingsDraftDirty) state.settingsDraft = null;
      if (state.ruleDraft && !ruleDraftDirty) state.ruleDraft = null;
      const nextKey = statusKey(state.status);
      state.lastStatusKey = nextKey;
      renderCurrent();
      if (state.page === 'logs') pollLogs();
      if (nextKey !== prevKey) {
        state.exit.data = null;
        state.exit.lastAt = 0;
        state.ipExit.lastAt = 0;
        if (state.page === 'dashboard' || (state.page === 'ip' && state.ipView === 'native' && state.ipExit.mode === null)) loadExitInfo(true);
      }
    } while (state.syncQueued);
  } catch (_) {
    // Keep the previous snapshot; the next poll, focus or tray event retries the sync.
  } finally {
    state.syncing = false;
  }
}
function installBackendSync() {
  try {
    const eventApi = window.__TAURI__ && window.__TAURI__.event;
    if (eventApi && eventApi.listen) {
      Promise.resolve(eventApi.listen('veyro-state-changed', (event) => {
        const payload = (event && event.payload) || {};
        if (payload.error) toast('托盘操作未完成：' + payload.error, 'error', 5600);
        syncFromBackend('tray');
      })).catch(() => {});
    }
  } catch (_) {}
  window.addEventListener('focus', () => { if (state.db) syncFromBackend('focus'); });
  document.addEventListener('visibilitychange', () => { if (!document.hidden && state.db) syncFromBackend('visibility'); });
}

function resolvedTheme(themeOverride) {
  const pref = themeOverride || (state.db && state.db.settings.theme) || 'system';
  if (pref === 'system') return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  return pref;
}
function applyAppearance(themeOverride) {
  const theme = resolvedTheme(themeOverride);
  document.documentElement.dataset.theme = theme;
  const motionPref = state.settingsDraft ? state.settingsDraft.animations : (state.db && state.db.settings ? state.db.settings.animations : true);
  document.body.classList.toggle('no-motion', motionPref === false);
  document.body.classList.toggle('is-busy', !!state.busy);
  if (state.ipOverlayVisible) syncIpWebview();
}
function paintSidebar() {
  if (!state.db) return;
  const active = activeProfile();
  const nav = $('#nav');
  if (nav) {
    const counts = { profiles: state.db.profiles.length, subscriptions: state.db.groups.filter((g) => g.kind !== 'default' && g.id !== 'default').length };
    nav.innerHTML = NAV_ITEMS.map((item) => {
      const count = counts[item.id];
      return '<button class="nav-item ' + (state.page === item.id ? 'active' : '') + '" data-nav="' + item.id + '"><span class="nav-ico">' + icon(item.icon) + '</span><span class="nav-label">' + item.label + '</span>' + (count ? '<span class="nav-count">' + count + '</span>' : '') + '</button>';
    }).join('');
  }
  const title = NAV_ITEMS.find((x) => x.id === state.page);
  const winTitle = $('#window-title');
  if (winTitle && title) winTitle.textContent = title.label;
  const running = !!(state.status && state.status.running);
  const mini = $('#sidebar-profile');
  if (mini) {
    if (active) {
      const delay = state.testingIds.has(active.id) ? '测试中…' : (active.delayError ? '测试失败' : (active.delayMs == null ? '未测试' : active.delayMs + ' ms'));
      mini.innerHTML = '<div class="mp-label"><span class="status-dot ' + (running ? 'on' : '') + '"></span>' + (running ? '已连接 · 当前节点' : '当前节点') + '</div><div class="mp-name" title="' + esc(active.name) + '">' + esc(active.name) + '</div><div class="mp-meta"><span class="mp-proto">' + esc(active.protocol) + '</span><span>' + esc(active.network || 'tcp') + '</span><span>·</span><span>' + esc(delay) + '</span></div>';
    } else {
      mini.innerHTML = '<div class="mp-label"><span class="status-dot"></span>等待配置</div><div class="mp-name">尚未选择节点</div><div class="mp-meta">前往代理节点页导入或添加</div>';
    }
  }
  const sideEngine = $('#sidebar-engine');
  if (sideEngine) {
    const settings = state.db.settings;
    const avail = state.boot && state.boot.availability ? state.boot.availability : {};
    const info = settings.engine === 'xray' ? avail.xray : avail.singBox;
    const ok = !!(info && info.available);
    sideEngine.innerHTML = '<span class="engine-pip" style="background:' + (ok ? 'var(--green)' : 'var(--red)') + '"></span><span>内核</span><span class="engine-name">' + esc(settings.engine) + '</span><span style="margin-left:auto">' + (running ? '● 运行中' : '○ 待机') + '</span>';
  }
}

function navigate(page) {
  if (!NAV_ITEMS.some((x) => x.id === page)) return;
  if (state.page !== page) {
    const hadThemePreview = !!state.settingsDraft;
    state.settingsDraft = null;
    state.ruleDraft = null;
    if (hadThemePreview) applyAppearance();
  }
  state.page = page;
  paintSidebar();
  renderCurrent();
  if (page === 'logs') pollLogs();
  if (page === 'ip' && state.ipView === 'native') { if (state.ipExit.mode === null) loadExitInfo(false); else loadIpExit(false); }
  const view = $('#view');
  if (view) view.scrollTop = 0;
}

function renderCurrent() {
  if (!state.db) return;
  const view = $('#view');
  if (!view) return;
  let html = '';
  try {
    switch (state.page) {
      case 'dashboard': html = renderDashboard(); break;
      case 'profiles': html = renderProfilesPage(); break;
      case 'subscriptions': html = renderSubscriptionsPage(); break;
      case 'routing': html = renderRoutingPage(); break;
      case 'logs': html = renderLogsPage(); break;
      case 'ip': html = renderIpPage(); break;
      case 'settings': html = renderSettingsPage(); break;
      default: html = renderDashboard();
    }
    view.innerHTML = html;
    bindRenderedPage();
    paintLive();
    paintExitButtons();
    syncIpWebview();
  } catch (error) {
    view.innerHTML = '<div class="boot-screen boot-error"><div class="boot-title">界面渲染出错</div><div class="boot-sub">' + esc(cleanError(error)) + '</div><button class="btn btn-primary" data-action="reload-boot">重新加载</button></div>';
  }
}
function paintLive() {
  const cur = state.status || {};
  $$('[data-live="power"]').forEach((el) => {
    el.classList.toggle('running', !!cur.running);
    el.classList.toggle('starting', state.busy === 'core');
  });
  $$('[data-live="status-text"]').forEach((el) => { el.textContent = state.busy === 'core' ? '正在切换…' : (cur.running ? '内核运行中' : '内核已停止'); });
  $$('[data-live="uptime"]').forEach((el) => { el.textContent = formatUptime(cur.running ? cur.uptimeSecs : 0); });
  // Whole-computer throughput comes from the OS adapter counters, not the proxy core.
  const down = formatSpeedParts(cur.downloadSpeed || 0);
  const up = formatSpeedParts(cur.uploadSpeed || 0);
  $$('[data-live="speed-down-val"]').forEach((el) => { el.textContent = down.value; });
  $$('[data-live="speed-down-unit"]').forEach((el) => { el.textContent = down.unit; });
  $$('[data-live="speed-up-val"]').forEach((el) => { el.textContent = up.value; });
  $$('[data-live="speed-up-unit"]').forEach((el) => { el.textContent = up.unit; });
  $$('[data-live="speed-down-total"]').forEach((el) => { el.textContent = '本机累计 ' + formatBytes(cur.downloadTotal || 0); });
  $$('[data-live="speed-up-total"]').forEach((el) => { el.textContent = '本机累计 ' + formatBytes(cur.uploadTotal || 0); });
  // Fixed series inks: the download trace itself is pure green; upload stays steel blue.
  const downloadInk = '#00C853';
  const uploadInk = '#789BB5';
  drawSpark('spark-down', state.samplesDown, downloadInk);
  drawSpark('spark-up', state.samplesUp, uploadInk);
}
function drawSpark(id, values, color) {
  const linePath = document.getElementById(id);
  if (!linePath) return;
  const svg = linePath.ownerSVGElement || linePath.parentElement;
  const w = 260, h = 40;
  const list = values && values.length ? values.map((v) => Math.max(0, Number(v) || 0)) : [0];
  // Auto-scale to the recent peak so both small and large rates produce visible, proportional waves.
  const peak = list.reduce((m, v) => Math.max(m, v), 0);
  const max = Math.max(peak * 1.12, 48);
  let pts = list.map((v, i) => {
    const x = list.length === 1 ? w : (i / (list.length - 1)) * w;
    const ratio = Math.max(0, Math.min(1, v / max));
    const y = h - 2 - Math.pow(ratio, 0.72) * (h - 7);
    return [x, y];
  });
  // A single sample is a flat baseline across the card, not an isolated point.
  if (pts.length === 1) pts = [[0, pts[0][1]], [w, pts[0][1]]];
  const xy = (p) => p[0].toFixed(2) + ' ' + p[1].toFixed(2);
  // Quadratic smoothing through midpoints: continuous joins, no overshoot above the sampled peak.
  let d = 'M ' + xy(pts[0]);
  if (pts.length === 2) {
    d += ' L ' + xy(pts[1]);
  } else {
    for (let i = 1; i < pts.length - 1; i++) {
      const mx = ((pts[i][0] + pts[i + 1][0]) / 2).toFixed(2);
      const my = ((pts[i][1] + pts[i + 1][1]) / 2).toFixed(2);
      d += ' Q ' + xy(pts[i]) + ' ' + mx + ' ' + my;
    }
    d += ' L ' + xy(pts[pts.length - 1]);
  }
  linePath.setAttribute('d', d);
  linePath.setAttribute('stroke', color);
  const area = svg ? svg.querySelector('.spark-area') : null;
  if (area) {
    const gradient = svg.querySelector('linearGradient');
    area.setAttribute('d', d + ' L ' + w + ' ' + h + ' L 0 ' + h + ' Z');
    if (gradient) {
      const lightFill = document.documentElement.dataset.theme === 'light';
      gradient.querySelectorAll('stop').forEach((stop, index) => {
        stop.setAttribute('stop-color', color);
        stop.setAttribute('stop-opacity', index === 0 ? (lightFill ? '.11' : '.14') : '0');
      });
      area.setAttribute('fill', 'url(#' + gradient.id + ')');
    }
  }
}

function currentExitState() {
  return state.page === 'ip' && state.ipView === 'native' && state.ipExit.mode !== null ? state.ipExit : state.exit;
}
function paintExitButtons() {
  const busy = !!currentExitState().loading;
  $$('button[data-action="refresh-exit"]').forEach((button) => {
    button.classList.toggle('is-spinning', busy);
    button.setAttribute('aria-busy', busy ? 'true' : 'false');
    if (button.classList.contains('icon-action')) button.title = busy ? '正在刷新出口信息…' : '刷新出口信息';
  });
}
function paintExitAreas() {
  try { $$('[data-ip-facts="hero"]').forEach((el) => { el.innerHTML = heroIpFactsHtml(); }); } catch (_) {}
  try { $$('[data-exit-area="dashboard"]').forEach((el) => { el.innerHTML = exitDashboardHtml(); }); } catch (_) {}
  try { $$('[data-exit-area="ip"]').forEach((el) => { el.innerHTML = exitIpAreaHtml(); }); } catch (_) {}
  paintExitButtons();
}
// Dashboard always follows the route that is really active for this computer.
async function loadExitInfo(force) {
  if (!state.db) return false;
  if (state.exit.loading && !force) return false;
  if (!force && state.exit.lastAt && Date.now() - state.exit.lastAt < 12000) return false;
  const requestId = ++state.exit.requestId;
  const startedAt = Date.now();
  state.exit.loading = true;
  state.exit.error = null;
  paintExitAreas();
  let ok = false;
  try {
    const data = await api('fetch_effective_exit_info');
    if (requestId !== state.exit.requestId) return false;
    state.exit.data = data;
    ok = true;
  } catch (error) {
    if (requestId !== state.exit.requestId) return false;
    state.exit.error = cleanError(error);
  }
  // Keep the spinner visible long enough to read even on a very fast local reply.
  const remaining = 460 - (Date.now() - startedAt);
  if (remaining > 0) await new Promise((resolve) => setTimeout(resolve, remaining));
  if (requestId !== state.exit.requestId) return false;
  state.exit.loading = false;
  state.exit.lastAt = Date.now();
  paintExitAreas();
  return ok;
}
// Explicit proxy/direct probe is only for the native IP diagnostics page.
async function loadIpExit(force) {
  const probe = state.ipExit;
  if (!state.db || probe.mode === null) return loadExitInfo(force);
  if (probe.loading && !force) return false;
  if (!force && probe.lastAt && Date.now() - probe.lastAt < 12000) return false;
  const requestId = ++probe.requestId;
  const startedAt = Date.now();
  probe.loading = true;
  probe.error = null;
  paintExitAreas();
  let ok = false;
  try {
    const data = await api('fetch_exit_info', { preferProxy: probe.viaProxy });
    if (requestId !== probe.requestId) return false;
    probe.data = data;
    ok = true;
  } catch (error) {
    if (requestId !== probe.requestId) return false;
    probe.error = cleanError(error);
  }
  const remaining = 460 - (Date.now() - startedAt);
  if (remaining > 0) await new Promise((resolve) => setTimeout(resolve, remaining));
  if (requestId !== probe.requestId) return false;
  probe.loading = false;
  probe.lastAt = Date.now();
  paintExitAreas();
  return ok;
}
function refreshActualExit() {
  state.exit.lastAt = 0;
  return loadExitInfo(true);
}
let ipWebviewTimer = null;
function syncIpWebview() {
  if (ipWebviewTimer) clearTimeout(ipWebviewTimer);
  ipWebviewTimer = setTimeout(async () => {
    ipWebviewTimer = null;
    if (!window.__TAURI__ || !window.__TAURI__.core) return;
    const visible = state.page === 'ip' && state.ipView !== 'native' && !state.modal;
    if (!visible) {
      if (state.ipOverlayVisible) {
        try { await api('ip_webview_hide'); } catch (_) {}
        state.ipOverlayVisible = false;
      }
      return;
    }
    const slot = document.getElementById('ip-webview-slot');
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    if (r.width < 40 || r.height < 40) {
      if (state.ipOverlayVisible) { try { await api('ip_webview_hide'); } catch (_) {} state.ipOverlayVisible = false; }
      return;
    }
    const theme = document.documentElement.dataset.theme === 'light' ? 'light' : 'dark';
    try {
      await api('ip_webview_show', { x: r.left, y: r.top, width: r.width, height: r.height, theme });
      state.ipOverlayVisible = true;
      state.ipOverlayError = null;
    } catch (error) {
      state.ipOverlayVisible = false;
      state.ipOverlayError = cleanError(error);
      const placeholder = $('#ip-web-placeholder');
      if (placeholder) placeholder.innerHTML = '<div class="ip-embed-state"><div class="confirm-icon warm">' + icon('info') + '</div><b>内嵌 IP 查询网页初始化失败</b><span>' + esc(state.ipOverlayError) + '</span><button class="btn btn-primary" data-action="ip-view-web">' + icon('refresh', 'icon-sm') + '重试</button></div>';
    }
  }, 30);
}

function openModal(modal) { state.modal = modal; renderModal(); syncIpWebview(); }
function closeModal() {
  if (state.busy) return;
  state.modal = null;
  const root = $('#modal-root');
  if (root) root.innerHTML = '';
  syncIpWebview();
}
function renderModal(preserveScroll) {
  const root = $('#modal-root');
  if (!root) return;
  if (!state.modal) { root.innerHTML = ''; return; }
  const oldBody = root.querySelector('.modal-body');
  const oldScroll = preserveScroll && oldBody ? oldBody.scrollTop : 0;
  try {
    root.innerHTML = modalHtml(state.modal);
    const newBody = root.querySelector('.modal-body');
    if (newBody) newBody.scrollTop = oldScroll;
    const first = root.querySelector('[autofocus]');
    if (first && !preserveScroll) setTimeout(() => { try { first.focus(); if (first.select) first.select(); } catch (_) {} }, 30);
  } catch (error) {
    root.innerHTML = '<div class="modal-backdrop"><div class="modal narrow"><div class="modal-body"><p class="confirm-text">' + esc(cleanError(error)) + '</p></div></div></div>';
  }
}

async function runAction(key, job) {
  if (state.busy) { toast('上一项操作仍在处理中，请稍候', 'info', 1600); return undefined; }
  state.busy = key;
  applyAppearance();
  paintLive();
  try { return await job(); }
  catch (error) { toast(cleanError(error), 'error'); return undefined; }
  finally { state.busy = null; applyAppearance(); paintLive(); }
}

async function pollStatus() {
  if (state.polling || !state.db) return;
  state.polling = true;
  try {
    const cur = await api('get_status');
    state.status = cur;
    state.samplesDown.push(cur.downloadSpeed || 0);
    state.samplesUp.push(cur.uploadSpeed || 0);
    if (state.samplesDown.length > 40) { state.samplesDown.shift(); state.samplesUp.shift(); }
    const key = statusKey(cur);
    if (state.lastStatusKey && state.lastStatusKey !== key) {
      // Backend changed outside this page (tray or another entry point): reload the full snapshot,
      // not only status, so switches and labels rendered from state.db follow immediately.
      await syncFromBackend('poll');
    } else {
      paintLive();
      const miniDot = document.querySelector('#sidebar-profile .status-dot');
      if (miniDot) miniDot.classList.toggle('on', !!cur.running);
      state.lastStatusKey = key;
    }
  } catch (_) {
  } finally {
    state.polling = false;
  }
}
async function pollLogs() {
  if (state.page !== 'logs' || !state.db) return;
  try {
    const logs = await api('get_logs', { limit: 600 });
    const prev = state.logs[state.logs.length - 1];
    const last = logs[logs.length - 1];
    const changed = logs.length !== state.logs.length || (last && (!prev || last.ts !== prev.ts || last.message !== prev.message));
    state.logs = logs;
    if (changed) paintLogList();
  } catch (_) {}
}
function startBackgroundPollers() {
  setInterval(pollStatus, 1000);
  setInterval(() => { if (state.page === 'logs') pollLogs(); }, 1300);
  setInterval(() => {
    if (state.page === 'dashboard' && !state.exit.loading && Date.now() - state.exit.lastAt > 44000) loadExitInfo(false);
    if (state.page === 'ip' && state.ipView === 'native' && state.ipExit.mode === null && !state.exit.loading && Date.now() - state.exit.lastAt > 44000) loadExitInfo(false);
  }, 1000);
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { if (state.db && state.db.settings.theme === 'system') applyAppearance(); });
}

async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; }
  catch (_) {
    try {
      const ta = document.createElement('textarea'); ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0'; document.body.appendChild(ta); ta.select(); const ok = document.execCommand('copy'); ta.remove(); return ok;
    } catch (_) { return false; }
  }
}

const CITY_NAMES_ZH = {"taipei":"台北","newtaipei":"新北","new taipei":"新北","taoyuan":"桃园","taichung":"台中","tainan":"台南","kaohsiung":"高雄","keelung":"基隆","hsinchu":"新竹","chiayi":"嘉义","changhua":"彰化","hualien":"花莲","dongguan":"东莞","guangzhou":"广州","shenzhen":"深圳","shanghai":"上海","beijing":"北京","hangzhou":"杭州","chengdu":"成都","chongqing":"重庆","wuhan":"武汉","nanjing":"南京","tianjin":"天津","suzhou":"苏州","foshan":"佛山","huizhou":"惠州","zhuhai":"珠海","xiamen":"厦门","changsha":"长沙","guiyang":"贵阳","nanning":"南宁","kunming":"昆明","fuzhou":"福州","quanzhou":"泉州","qingdao":"青岛","dalian":"大连","shenyang":"沈阳","jinan":"济南","zhengzhou":"郑州","hefei":"合肥","hongkong":"香港","hong kong":"香港","macau":"澳门","macao":"澳门","tokyo":"东京","osaka":"大阪","seoul":"首尔","singapore":"新加坡","bangkok":"曼谷","kualalumpur":"吉隆坡","jakarta":"雅加达","manila":"马尼拉","sydney":"悉尼","melbourne":"墨尔本","brisbane":"布里斯班","auckland":"奥克兰","london":"伦敦","manchester":"曼彻斯特","paris":"巴黎","frankfurt":"法兰克福","berlin":"柏林","amsterdam":"阿姆斯特丹","zurich":"苏黎世","stockholm":"斯德哥尔摩","newyork":"纽约","new york":"纽约","losangeles":"洛杉矶","los angeles":"洛杉矶","sanfrancisco":"旧金山","san francisco":"旧金山","seattle":"西雅图","dallas":"达拉斯","chicago":"芝加哥","miami":"迈阿密","toronto":"多伦多","vancouver":"温哥华","dubai":"迪拜","mumbai":"孟买","moscow":"莫斯科"};
const COUNTRY_NAMES_ZH = {"us":"美国","jp":"日本","kr":"韩国","sg":"新加坡","gb":"英国","uk":"英国","de":"德国","fr":"法国","ca":"加拿大","au":"澳大利亚","nl":"荷兰","ru":"俄罗斯","in":"印度","br":"巴西","it":"意大利","es":"西班牙","ch":"瑞士","se":"瑞典","fi":"芬兰","ie":"爱尔兰","nz":"新西兰","my":"马来西亚","th":"泰国","vn":"越南","ph":"菲律宾","id":"印度尼西亚","tr":"土耳其","ae":"阿联酋","sa":"沙特阿拉伯","il":"以色列","mx":"墨西哥","ar":"阿根廷","cl":"智利","za":"南非","eg":"埃及","ng":"尼日利亚","ke":"肯尼亚","ua":"乌克兰","pl":"波兰","cz":"捷克","at":"奥地利","be":"比利时","dk":"丹麦","no":"挪威","pt":"葡萄牙","gr":"希腊","ro":"罗马尼亚","hu":"匈牙利","cn":"中国","tw":"中国台湾","hk":"中国香港","mo":"中国澳门"};
function zhCityName(value) {
  if (!value) return '';
  let key = String(value).trim();
  if (/ city$/i.test(key)) key = key.slice(0, -5).trim();
  const compact = key.replace(/\s+/g, '').replace(/-/g, '').toLowerCase();
  return CITY_NAMES_ZH[compact] || CITY_NAMES_ZH[key.toLowerCase()] || '';
}
// Mirrors Orin-v2rayN IpLookupService.FormatLocation for ip.net.coffee location wording.
function formatIpLocation(d) {
  if (!d) return '';
  const cc = String(d.countryCode || '').trim().toLowerCase();
  const reg = String(d.region || '').trim();
  const cty = String(d.city || '').trim();
  let zh = zhCityName(cty);
  if (!zh) zh = zhCityName(reg);
  if (cc === 'tw') return zh ? '中国' + zh : '中国台湾';
  if (cc === 'hk') return '中国香港';
  if (cc === 'mo') return '中国澳门';
  if (cc === 'cn') return zh ? '中国' + zh : '中国';
  const countryZh = COUNTRY_NAMES_ZH[cc] || String(d.country || '').trim() || cc.toUpperCase();
  if (zh) return countryZh + ' · ' + zh;
  const fallback = cty || reg;
  return fallback ? countryZh + ' · ' + fallback : countryZh;
}
