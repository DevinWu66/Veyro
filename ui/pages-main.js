function pageHead(title, subtitle, actions) {
  return '<div class="page-head"><div><h1>' + esc(title) + '</h1></div><div class="page-actions">' + (actions || '') + '</div></div>';
}
function tlsLabel(p) {
  if (p.protocol === 'vmess') return p.tls ? 'TLS' : '';
  if (p.protocol === 'vless' || p.protocol === 'trojan') {
    if (p.security === 'reality') return 'REALITY';
    if (p.security === 'tls') return 'TLS';
    if (p.security === 'none') return '';
    return 'TLS';
  }
  if (p.protocol === 'hysteria2' || p.protocol === 'tuic') return 'TLS';
  if (p.protocol === 'http' && p.security === 'tls') return 'TLS';
  return '';
}

function heroIpFactsHtml() {
  const exitInfo = state.exit.data;
  const ipLocationText = exitInfo ? formatIpLocation(exitInfo) : (state.exit.error ? '暂未获取' : '查询中…');
  const trustScore = exitInfo ? exitInfo.trustScore : null;
  const trustText = exitInfo ? (trustScore != null ? formatTrustScore(trustScore) + scoreTier(trustScore) + ' ★' : '暂无评分') : (state.exit.error ? '暂未获取' : '查询中…');
  const trustClass = trustScore == null ? '' : (trustScore >= 80 ? 'score-green' : (trustScore >= 50 ? 'score-blue' : (trustScore >= 25 ? 'score-amber' : 'score-red')));
  return '<div class="hero-ip-facts" data-ip-facts="hero" title="数据来源：ip.net.coffee' + (exitInfo && exitInfo.ip ? ' · ' + esc(exitInfo.ip) : '') + '"><div class="hero-ip-fact"><span class="fact-label">当前IP</span><span class="fact-value">' + (exitInfo ? '<span class="flag">' + flagEmoji(exitInfo.countryCode) + '</span>' : '') + esc(ipLocationText) + '</span></div><div class="hero-ip-fact"><span class="fact-label">IP评分</span><span class="fact-value ip-score ' + trustClass + '">' + esc(trustText) + '</span></div></div>';
}

function renderDashboard() {
  const db = state.db;
  const settings = db.settings;
  const status = state.status || {};
  const active = activeProfile();
  const running = !!status.running;
  const subGroups = db.groups.filter((g) => g.kind !== 'default' && g.id !== 'default');
  const engineInfo = state.boot.availability ? (settings.engine === 'xray' ? state.boot.availability.xray : state.boot.availability.singBox) : null;
  const engineOk = !!(engineInfo && engineInfo.available);
  const visibleGroups = [];
  subGroups.forEach((g) => { const count = db.profiles.filter((p) => p.groupId === g.id).length; if (g.userinfo || count > 0) visibleGroups.push({ g, count }); });
  const preferredGroupId = active && visibleGroups.some((x) => x.g.id === active.groupId) ? active.groupId : (visibleGroups[0] ? visibleGroups[0].g.id : 'default');
  const configNodes = db.profiles.filter((p) => p.groupId === preferredGroupId);
  const previewNodes = configNodes.filter((p) => !isInfoProfile(p)).sort((a, b) => ((b.id === settings.selectedProfile ? 1 : 0) - (a.id === settings.selectedProfile ? 1 : 0)) || (a.sort - b.sort)).slice(0, 3);
  const testCount = state.testingIds.size;
  const speedBusy = active && state.speedTestingIds.has(active.id);
  const ipFactsHtml = '<div data-ip-facts="hero">' + heroIpFactsHtml() + '</div>';

  const tags = active ? [
    '<span class="tag proto">' + esc(protocolLabel(active.protocol)) + '</span>',
    '<span class="tag">' + esc(active.network || 'tcp').toUpperCase() + '</span>',
    tlsLabel(active) ? '<span class="tag">' + esc(tlsLabel(active)) + '</span>' : '',
    active.flow ? '<span class="tag">' + esc(active.flow) + '</span>' : '',
    active.allowInsecure ? '<span class="tag">允许不安全证书</span>' : ''
  ].join('') : '';

  let subHtml = '';
  if (visibleGroups.length === 0) {
    subHtml = '<div class="exit-error" style="justify-content:center"><b style="color:var(--text-soft)">还没有订阅</b><small>添加机场订阅地址后，Veyro 会自动解析节点并展示流量与到期信息。</small></div>';
  } else {
    const pick = visibleGroups.find((x) => x.g.userinfo) || visibleGroups[0];
    const g = pick.g;
    const info = g.userinfo;
    let usageHtml = '';
    if (info) {
      const used = (info.upload || 0) + (info.download || 0);
      const total = info.total || 0;
      const pct = total > 0 ? Math.min(100, Math.max(0, used / total * 100)) : 0;
      const remain = total > used ? total - used : 0;
      usageHtml = '<div class="usage-track"><div class="usage-fill" style="width:' + pct.toFixed(1) + '%"></div></div><div class="sub-foot"><span>' + (total > 0 ? '已用 ' + pct.toFixed(1) + '% · 剩余 ' + formatBytes(remain) : '总流量未设置') + '</span><span>到期 ' + esc(formatExpire(info.expire)) + '</span></div>';
    } else {
      usageHtml = '<div class="sub-foot"><span>订阅未返回用量信息</span><span>到期未知</span></div>';
    }
    subHtml = '<div class="sub-line"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:62%"><b>' + esc(g.name) + '</b></span><span>' + pick.count + ' 个节点</span></div>' + usageHtml + '<div class="sub-foot"><span>更新于 ' + esc(formatRelative(g.lastUpdate)) + '</span><span>' + (g.lastError ? '<span style="color:var(--red)">最近更新失败</span>' : '') + '</span></div>';
  }

  const previewHtml = previewNodes.length ? '<div class="preview-list">' + previewNodes.map((p) => { const cls = state.testingIds.has(p.id) ? '' : (p.delayError ? 'bad' : latencyClass(p.delayMs)); const txt = state.testingIds.has(p.id) ? '测试中' : (p.delayError ? '失败' : (p.delayMs != null ? p.delayMs + ' ms' : '未测试')); return '<div class="preview-row"><span class="p-ico">' + icon(p.id === settings.selectedProfile ? 'star' : 'play', 'icon-sm') + '</span><span class="p-name" title="' + esc(p.name) + '">' + esc(p.name) + '</span><span class="p-delay ' + cls + '">' + txt + '</span></div>'; }).join('') + '</div>' : '';

  return '<div class="page page-dashboard">' +
    pageHead('仪表盘', '连接状态、实时流量与出口概览', '<span class="chip ' + (running ? 'green' : '') + '"><span class="dot"></span><span data-live="status-text">' + (running ? '内核运行中' : '内核已停止') + '</span></span><span class="chip accent">Veyro ' + esc(state.boot.appVersion) + '</span>') +
    '<section class="hero-grid">' +
      '<div class="card hero-connection">' +
        '<div class="hero-top"><span class="chip ' + (running ? 'green' : 'accent') + '"><span class="dot"></span>' + (running ? '已连接' : '未连接') + '</span><div style="display:flex;gap:6px"><span class="chip blue">' + esc(settings.engine) + '</span><span class="chip">' + esc(routeLabel(settings.routeMode)) + '</span></div></div>' +
        '<div class="hero-main">' +
          '<button class="power-btn ' + (running ? 'running' : '') + '" data-action="toggle-core" data-live="power" title="' + (running ? '停止内核' : '启动内核') + '" aria-label="' + (running ? '停止内核' : '启动内核') + '">' + icon('power') + '</button>' +
          '<div class="hero-info"><div class="hero-kicker">' + (running ? 'ACTIVE CONNECTION' : 'READY TO CONNECT') + '</div><div class="hero-profile" title="' + esc(active ? active.name : '尚未选择代理节点') + '">' + (active ? esc(active.name) : '尚未选择代理节点') + '</div><div class="hero-endpoint" title="' + esc(active ? active.address + ':' + active.port : '导入订阅或添加节点，然后点击左侧电源按钮开始连接') + '">' + (active ? esc(active.address) + ':' + active.port : '导入订阅或添加节点，然后点击左侧电源按钮开始连接') + '</div><div class="hero-tags">' + (tags || '<span class="tag">' + (active ? '未设置高级参数' : 'Veyro · Rust 内核控制台') + '</span>') + '</div>' + ipFactsHtml + '</div>' +
        '</div>' +
        '<div class="hero-foot"><div class="hero-stat"><label>当前延迟</label><b class="is-numeric">' + (active && state.testingIds.has(active.id) ? '测试中…' : (active && active.delayError ? '测试失败' : (active && active.delayMs != null ? active.delayMs + ' ms' : '未测试'))) + '</b></div><div class="hero-stat"><label>当前出站</label><b>' + esc(routeLabel(settings.routeMode)) + '</b></div><div class="hero-stat"><label>运行时长</label><b class="is-numeric" data-live="uptime">' + formatUptime(running ? status.uptimeSecs : 0) + '</b></div><div class="hero-stat"><label>本地混合代理</label><b class="is-mono">127.0.0.1:' + settings.clientPort + '</b></div><div class="hero-stat"><label>PID</label><b class="is-mono">' + (running && status.pid ? status.pid : '—') + '</b></div></div>' +
      '</div>' +
      '<div class="speed-panel">' +
        '<div class="card speed-card download"><div class="speed-head"><span class="speed-label"><span class="speed-emblem down">' + icon('download', 'icon-sm') + '</span>实时下载</span><span class="muted">DOWN</span></div><div class="speed-big"><span class="speed-value" data-live="speed-down-val">0.00</span><span class="speed-unit" data-live="speed-down-unit">KB/s</span></div><svg class="sparkline" viewBox="0 0 260 40" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="spark-down-fill" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#00C853" stop-opacity=".14"></stop><stop offset="1" stop-color="#00C853" stop-opacity="0"></stop></linearGradient></defs><path class="spark-area" d="M0 38 L260 38 L260 40 L0 40 Z" fill="url(#spark-down-fill)"></path><path class="spark-line" id="spark-down" fill="none" stroke="#00C853" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" d="M0 38 L260 38"></path></svg><div class="speed-foot"><span data-live="speed-down-total">本机累计 0 B</span><span>全机网卡实时采样</span></div></div>' +
        '<div class="card speed-card upload"><div class="speed-head"><span class="speed-label"><span class="speed-emblem up">' + icon('upload', 'icon-sm') + '</span>实时上传</span><span class="muted">UP</span></div><div class="speed-big"><span class="speed-value" data-live="speed-up-val">0.00</span><span class="speed-unit" data-live="speed-up-unit">KB/s</span></div><svg class="sparkline" viewBox="0 0 260 40" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="spark-up-fill" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#789BB5" stop-opacity=".12"></stop><stop offset="1" stop-color="#789BB5" stop-opacity="0"></stop></linearGradient></defs><path class="spark-area" d="M0 38 L260 38 L260 40 L0 40 Z" fill="url(#spark-up-fill)"></path><path class="spark-line" id="spark-up" fill="none" stroke="#789BB5" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" d="M0 38 L260 38"></path></svg><div class="speed-foot"><span data-live="speed-up-total">本机累计 0 B</span><span>全机网卡 · 每秒刷新</span></div></div>' +
      '</div>' +
    '</section>' +
    '<section class="quick-grid">' +
      '<div class="card quick-card"><div class="quick-icon">' + icon('shield') + '</div><div class="quick-copy"><label>系统代理</label><b>' + (settings.systemProxy ? '已开启' : '未开启') + '</b><small>' + (settings.systemProxy ? (running ? '127.0.0.1:' + settings.clientPort + ' · WinINet' : '启动内核后自动恢复') : '未启用 · 内核停止时直连') + '</small></div><button class="switch ' + (settings.systemProxy ? 'on' : '') + '" data-action="toggle-proxy" aria-label="切换系统代理" title="切换系统代理"></button></div>' +
      '<div class="card quick-card"><div class="quick-icon warm">' + icon('route') + '</div><div class="quick-copy"><label>分流模式</label><b>' + esc(routeLabel(settings.routeMode)) + '</b><small>' + (settings.routeMode === 'rule' ? (settings.bypassCn ? '中国大陆与私有地址直连' : '仅按自定义规则分流') : settings.routeMode === 'global' ? '所有流量经当前代理节点' : '所有流量不经过代理') + '</small></div><div class="segmented">' + ['rule', 'global', 'direct'].map((m) => '<button class="seg-btn ' + (settings.routeMode === m ? 'active' : '') + '" data-action="set-route" data-mode="' + m + '">' + (m === 'rule' ? '规则' : m === 'global' ? '全局' : '直连') + '</button>').join('') + '</div></div>' +
      '<div class="card quick-card"><div class="quick-icon green">' + icon('cpu') + '</div><div class="quick-copy"><label>TUN 虚拟网卡</label><b>' + (settings.tunMode ? '已开启' : '已关闭') + '</b><small>' + (settings.tunMode ? (running ? esc(engineInfo ? engineInfo.version : settings.engine) : '启动内核后自动恢复') : '未启用 · 停止内核自动直连') + '</small></div><button class="switch green ' + (settings.tunMode ? 'on' : '') + '" data-action="toggle-field" data-field="tunMode" aria-label="切换 TUN 模式" title="切换 TUN 模式（需要 sing-box 与管理员权限）"></button></div>' +
    '</section>' +
    '<section class="qa-grid">' +
      '<button class="card qa-card ' + (testCount ? 'testing' : '') + '" data-action="dashboard-ping"><div class="quick-icon warm">' + icon(testCount ? 'refresh' : 'zap') + '</div><div class="quick-copy"><label>真连接延迟</label><b>' + (testCount ? '正在测试 ' + testCount + ' 个节点' : '全部真实节点') + '</b><small>' + (testCount ? '点击停止测试' : 'HTTP 真实握手') + '</small></div>' + icon('arrowUpRight', 'icon-sm qa-arrow') + '</button>' +
      '<button class="card qa-card ' + (speedBusy ? 'testing' : '') + '" data-action="dashboard-speed"><div class="quick-icon blue">' + icon(speedBusy ? 'refresh' : 'gauge') + '</div><div class="quick-copy"><label>节点测速</label><b title="' + esc(active ? active.name : '尚未选择节点') + '">' + (active ? (speedBusy ? '正在测速…' : esc(active.name)) : '尚未选择节点') + '</b><small>真实连接下载测速</small></div>' + icon('arrowUpRight', 'icon-sm qa-arrow') + '</button>' +
      '<button class="card qa-card" data-action="refresh-subs-via-proxy"><div class="quick-icon green">' + icon('refresh') + '</div><div class="quick-copy"><label>更新订阅</label><b>经代理更新全部</b><small>' + subGroups.length + ' 个订阅 · 需先启动内核</small></div>' + icon('arrowUpRight', 'icon-sm qa-arrow') + '</button>' +
      '<button class="card qa-card" data-nav="settings"><div class="quick-icon">' + icon('settings') + '</div><div class="quick-copy"><label>全部设置</label><b>内核 · 外观与数据</b><small>Veyro 配置中心</small></div>' + icon('arrowUpRight', 'icon-sm qa-arrow') + '</button>' +
    '</section>' +
    '<section class="dash-grid">' +
      '<div class="card dash-card"><div class="card-head"><div class="card-title-wrap"><span class="card-ico">' + icon('globe', 'icon-sm') + '</span><span class="card-title">当前出口</span></div><button class="icon-action" data-action="refresh-exit" title="刷新出口信息" aria-label="刷新出口信息" aria-busy="false">' + icon('refresh', 'icon-sm') + '</button></div><div class="exit-area" data-exit-area="dashboard">' + exitDashboardHtml() + '</div></div>' +
      '<div class="card dash-card"><div class="card-head"><div class="card-title-wrap"><span class="card-ico">' + icon('server', 'icon-sm') + '</span><span class="card-title">节点概览</span></div><button class="card-link" data-nav="profiles">管理 ' + icon('arrowUpRight', 'icon-sm') + '</button></div><div class="overview-tiles"><div class="stat-tile"><div class="num">' + db.profiles.length + '</div><div class="lbl">全部节点</div></div><div class="stat-tile"><div class="num">' + db.groups.length + '</div><div class="lbl">分组数量</div></div><div class="stat-tile"><div class="num">' + (active && state.testingIds.has(active.id) ? '…' : (active && active.delayError ? '失败' : (active && active.delayMs != null ? active.delayMs + '<span class="num-unit"> ms</span>' : '—'))) + '</div><div class="lbl">当前节点延迟</div></div><div class="stat-tile"><div class="num">' + subGroups.length + '</div><div class="lbl">在线订阅</div></div></div><div class="active-snippet">' + icon('star', 'icon-sm') + '<span class="name" title="' + esc(active ? active.name : '尚未选择节点') + '">' + (active ? '当前：' + esc(active.name) : '尚未选择节点') + '</span></div><div class="backend-strip"><span class="chip">本地入站 [mixed:' + settings.clientPort + ']</span><span class="chip">控制 API 127.0.0.1:' + settings.apiPort + '</span><span class="chip ' + (running ? 'green' : '') + '">' + esc(running ? status.engine + ' · PID ' + status.pid : settings.engine + ' 待机') + '</span></div></div>' +
      '<div class="card dash-card sub-summary"><div class="card-head"><div class="card-title-wrap"><span class="card-ico">' + icon('layers', 'icon-sm') + '</span><span class="card-title">当前配置</span></div><button class="card-link" data-nav="subscriptions">订阅 ' + icon('arrowUpRight', 'icon-sm') + '</button></div>' + subHtml + previewHtml + '</div>' +
    '</section>' +
  '</div>';
}

function exitDashboardHtml() {
  const e = state.exit;
  if (e.loading && !e.data) return '<div class="exit-skeleton"><div class="skeleton-line" style="width:72%"></div><div class="skeleton-line" style="width:52%"></div><div class="skeleton-line" style="width:86%;margin-top:12px"></div></div>';
  if (e.data) {
    const d = e.data;
    const loc = formatIpLocation(d) || '未知位置';
    const scoreChip = d.trustScore != null ? '<span class="chip accent exit-score" title="ip.net.coffee 信任评分"><span class="score-value">' + esc(formatTrustScore(d.trustScore)) + '</span> · ' + esc(scoreTier(d.trustScore)) + '</span>' : '<span class="chip exit-score">IP评分 --</span>';
    return '<div class="exit-main"><div class="exit-flag">' + flagEmoji(d.countryCode) + '</div><div style="min-width:0"><div class="exit-ip">' + esc(d.ip || '未知 IP') + '</div><div class="exit-loc" title="' + esc(loc) + '">' + esc(loc) + '</div></div></div><div class="exit-meta"><span class="chip ' + (d.viaProxy ? 'green' : '') + '">' + (d.viaProxy ? '经代理出口' : '直连出口') + '</span>' + scoreChip + '<span class="chip blue">' + esc(d.connectionType || '未知接入') + '</span><span class="chip" title="' + esc(d.isp || '') + '" style="max-width:100%;overflow:hidden;text-overflow:ellipsis">' + esc(d.isp || '未知运营商') + '</span></div>';
  }
  if (e.error) return '<div class="exit-error"><b>出口信息暂不可用</b><small title="' + esc(e.error) + '">' + esc(e.error) + '</small><button class="btn btn-sm btn-soft" data-action="refresh-exit">' + icon('refresh', 'icon-sm') + '重试</button></div>';
  return '<div class="exit-error"><b>尚未获取出口信息</b><small>点击右上角刷新，查看当前流量的出口 IP 与位置。</small><button class="btn btn-sm btn-soft" data-action="refresh-exit">获取信息</button></div>';
}

function groupTabCount(groupId) {
  if (groupId === 'all') return state.db.profiles.length;
  return state.db.profiles.filter((p) => p.groupId === groupId).length;
}
const PROFILE_SORT_OPTIONS = [
  ['default', '默认排序'],
  ['latencyAsc', '延迟：从低到高'],
  ['latencyDesc', '延迟：从高到低'],
  ['region', '按地区分组'],
  ['protocol', '按协议分组'],
  ['group', '按订阅分组'],
  ['speedDesc', '测速：从高到低'],
  ['recent', '最近测试优先'],
  ['name', '按名称排序']
];
const REGION_RULES = [
  { key: 'hk', label: '🇭🇰 中国香港', re: /香港|hong\s*kong|\bhk\d*\b|🇭🇰/i },
  { key: 'mo', label: '🇲🇴 中国澳门', re: /澳门|澳門|macau|macao|🇲🇴/i },
  { key: 'tw', label: '🇹🇼 中国台湾', re: /台湾|台灣|台北|新北|桃园|台中|台南|高雄|taiwan|taipei|\btw\d*\b|🇹🇼/i },
  { key: 'jp', label: '🇯🇵 日本', re: /日本|东京|東京|大阪|名古屋|tokyo|osaka|japan|\bjp\d*\b|🇯🇵/i },
  { key: 'kr', label: '🇰🇷 韩国', re: /韩国|韓國|首尔|首爾|korea|seoul|\bkr\d*\b|🇰🇷/i },
  { key: 'sg', label: '🇸🇬 新加坡', re: /新加坡|狮城|獅城|singapore|\bsg\d*\b|🇸🇬/i },
  { key: 'my', label: '🇲🇾 马来西亚', re: /马来西亚|馬來西亞|吉隆坡|malaysia|\bmy\d*\b|🇲🇾/i },
  { key: 'th', label: '🇹🇭 泰国', re: /泰国|泰國|曼谷|thailand|bangkok|\bth\d*\b|🇹🇭/i },
  { key: 'vn', label: '🇻🇳 越南', re: /越南|胡志明|河内|vietnam|\bvn\d*\b|🇻🇳/i },
  { key: 'ph', label: '🇵🇭 菲律宾', re: /菲律宾|菲律賓|马尼拉|philippines|manila|\bph\d*\b|🇵🇭/i },
  { key: 'id', label: '🇮🇩 印度尼西亚', re: /印度尼西亚|印尼|雅加达|indonesia|jakarta|\bid\d*\b|🇮🇩/i },
  { key: 'in', label: '🇮🇳 印度', re: /印度|孟买|新德里|india|mumbai|\bin\d*\b|🇮🇳/i },
  { key: 'tr', label: '🇹🇷 土耳其', re: /土耳其|伊斯坦布尔|turkey|istanbul|\btr\d*\b|🇹🇷/i },
  { key: 'ae', label: '🇦🇪 阿联酋', re: /阿联酋|迪拜|emirates|dubai|\bae\d*\b|🇦🇪/i },
  { key: 'il', label: '🇮🇱 以色列', re: /以色列|israel|\bil\d*\b|🇮🇱/i },
  { key: 'us', label: '🇺🇸 美国', re: /美国|美國|洛杉矶|洛杉磯|圣何塞|聖何塞|硅谷|西雅图|西雅圖|纽约|紐約|芝加哥|达拉斯|达拉斯|迈阿密|华盛顿|硅谷|united\s*states|\busa?\d*\b|america|🇺🇸/i },
  { key: 'ca', label: '🇨🇦 加拿大', re: /加拿大|多伦多|温哥华|canada|toronto|vancouver|\bca\d*\b|🇨🇦/i },
  { key: 'br', label: '🇧🇷 巴西', re: /巴西|圣保罗|brazil|\bbr\d*\b|🇧🇷/i },
  { key: 'ar', label: '🇦🇷 阿根廷', re: /阿根廷|argentina|\bar\d*\b|🇦🇷/i },
  { key: 'mx', label: '🇲🇽 墨西哥', re: /墨西哥|mexico|\bmx\d*\b|🇲🇽/i },
  { key: 'gb', label: '🇬🇧 英国', re: /英国|英國|伦敦|倫敦|united\s*kingdom|england|\buk\d*\b|london|🇬🇧/i },
  { key: 'de', label: '🇩🇪 德国', re: /德国|德國|法兰克福|柏林|germany|frankfurt|\bde\d*\b|🇩🇪/i },
  { key: 'fr', label: '🇫🇷 法国', re: /法国|法國|巴黎|france|paris|\bfr\d*\b|🇫🇷/i },
  { key: 'nl', label: '🇳🇱 荷兰', re: /荷兰|荷蘭|阿姆斯特丹|netherlands|amsterdam|\bnl\d*\b|🇳🇱/i },
  { key: 'ch', label: '🇨🇭 瑞士', re: /瑞士|苏黎世|switzerland|zurich|\bch\d*\b|🇨🇭/i },
  { key: 'se', label: '🇸🇪 瑞典', re: /瑞典|斯德哥尔摩|sweden|stockholm|\bse\d*\b|🇸🇪/i },
  { key: 'it', label: '🇮🇹 意大利', re: /意大利|米兰|italy|milan|\bit\d*\b|🇮🇹/i },
  { key: 'es', label: '🇪🇸 西班牙', re: /西班牙|马德里|spain|madrid|\bes\d*\b|🇪🇸/i },
  { key: 'ru', label: '🇷🇺 俄罗斯', re: /俄罗斯|俄羅斯|莫斯科|russia|moscow|\bru\d*\b|🇷🇺/i },
  { key: 'au', label: '🇦🇺 澳大利亚', re: /澳大利亚|澳洲|悉尼|墨尔本|布里斯班|australia|sydney|melbourne|\bau\d*\b|🇦🇺/i },
  { key: 'nz', label: '🇳🇿 新西兰', re: /新西兰|紐西蘭|奥克兰|new\s*zealand|auckland|\bnz\d*\b|🇳🇿/i }
];
const REGION_LABELS = Object.fromEntries(REGION_RULES.map((r) => [r.key, r.label]));
function inferRegionKey(p) {
  if (isInfoProfile(p)) return 'info';
  const name = String(p.name || '');
  for (const rule of REGION_RULES) if (rule.re.test(name)) return rule.key;
  return 'other';
}
function regionLabel(key) {
  if (key === 'info') return '📌 订阅信息';
  if (key === 'other') return '🌐 其他地区';
  return REGION_LABELS[key] || '🌐 其他地区';
}
function compareDefaultProfiles(a, b) {
  return ((a.sort || 0) - (b.sort || 0)) || String(a.name || '').localeCompare(String(b.name || ''), 'zh-CN', { numeric: true });
}
function profileDelayRank(p) {
  if (state.testingIds.has(p.id)) return 0;
  if (p.delayMs != null) return 1;
  if (p.delayError) return 3;
  return 2;
}
function compareProfileDelay(a, b, desc) {
  const ra = profileDelayRank(a), rb = profileDelayRank(b);
  if (ra !== rb) return ra - rb;
  if (ra === 1 && a.delayMs !== b.delayMs) return desc ? b.delayMs - a.delayMs : a.delayMs - b.delayMs;
  return compareDefaultProfiles(a, b);
}
function sortSelectHtml() {
  return '<div class="sort-box">' + icon('sliders', 'icon-sm') + '<select id="profile-sort" aria-label="节点排序方式">' + PROFILE_SORT_OPTIONS.map(([value, label]) => '<option value="' + value + '"' + (state.profileSort === value ? ' selected' : '') + '>' + label + '</option>').join('') + '</select></div>';
}
function profileGroupsHtml(list, mode) {
  const buckets = new Map();
  for (const p of list) {
    let key;
    if (mode === 'region') key = inferRegionKey(p);
    else if (mode === 'protocol') key = p.protocol || 'other';
    else key = p.groupId || 'default';
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key).push(p);
  }
  let order;
  if (mode === 'region') order = REGION_RULES.map((r) => r.key).concat(['other', 'info']);
  else if (mode === 'protocol') order = Object.keys(PROTO_META).concat(['other']);
  else order = state.db.groups.map((g) => g.id);
  const keys = [...buckets.keys()].sort((a, b) => { const ia = order.indexOf(a), ib = order.indexOf(b); return (ia < 0 ? 999 : ia) - (ib < 0 ? 999 : ib); });
  let cardIndex = 0;
  return keys.map((key) => {
    const items = buckets.get(key).slice().sort((a, b) => compareProfileDelay(a, b, false));
    const label = mode === 'region' ? regionLabel(key) : (mode === 'protocol' ? protocolLabel(key) : groupNameOf(key));
    const cards = items.map((p) => profileCardHtml(p, cardIndex++)).join('');
    return '<section class="profile-group"><div class="profile-group-head"><span class="profile-group-title">' + esc(label) + '</span><span class="profile-group-count">' + items.length + '</span><span class="profile-group-line"></span></div><div class="profile-grid">' + cards + '</div></section>';
  }).join('');
}
function profileListViewHtml(list) {
  const mode = state.profileSort || 'default';
  if (mode === 'region' || mode === 'protocol' || mode === 'group') return profileGroupsHtml(list, mode);
  let ordered = list.slice();
  if (mode === 'latencyAsc') ordered.sort((a, b) => compareProfileDelay(a, b, false));
  else if (mode === 'latencyDesc') ordered.sort((a, b) => compareProfileDelay(a, b, true));
  else if (mode === 'name') ordered.sort((a, b) => String(a.name || '').localeCompare(String(b.name || ''), 'zh-CN', { numeric: true }));
  else if (mode === 'speedDesc') ordered.sort((a, b) => { const av = a.speedMbps, bv = b.speedMbps; if (av != null && bv != null && av !== bv) return bv - av; if ((av != null) !== (bv != null)) return av != null ? -1 : 1; return compareDefaultProfiles(a, b); });
  else if (mode === 'recent') ordered.sort((a, b) => { const at = a.delayUpdatedAt || 0, bt = b.delayUpdatedAt || 0; if (at !== bt) return bt - at; return compareDefaultProfiles(a, b); });
  else ordered.sort(compareDefaultProfiles);
  return '<div class="profile-grid">' + ordered.map((p, i) => profileCardHtml(p, i)).join('') + '</div>';
}

function renderProfilesPage() {
  const db = state.db;
  const groups = db.groups;
  return '<div class="page page-profiles">' + pageHead('代理节点', '', profileActionsHtml()) + '<div class="toolbar">' + groupTabsHtml(groups) + sortSelectHtml() + '<div class="search-box">' + icon('search', 'icon-sm') + '<input id="profile-search" type="search" placeholder="搜索名称、地址或协议…" value="' + esc(state.search) + '"></div></div><div id="profile-list">' + profileListHtml() + '</div></div>';
}
function groupTabsHtml(groups) {
  return '<div class="group-tabs"><button class="group-tab ' + (state.groupFilter === 'all' ? 'active' : '') + '" data-action="filter-group" data-group="all">全部节点 <span class="count">' + groupTabCount('all') + '</span></button>' + groups.map((g) => '<button class="group-tab ' + (state.groupFilter === g.id ? 'active' : '') + '" data-action="filter-group" data-group="' + esc(g.id) + '">' + esc(g.name) + ' <span class="count">' + groupTabCount(g.id) + '</span></button>').join('') + '</div>';
}
function profileActionsHtml() {
  const testingNow = state.testingIds.size > 0;
  return (testingNow ? '<button class="btn btn-soft" data-action="stop-tests">' + icon('x', 'icon-sm') + '停止测试 (' + state.testingIds.size + ')</button>' : '<button class="btn" data-action="test-all" title="启动独立测试内核，通过节点实际发起 HTTP 请求">' + icon('zap', 'icon-sm') + '真连接延迟</button>') +
    '<button class="btn" data-action="import-clipboard" title="从系统剪贴板导入分享链接">' + icon('copy', 'icon-sm') + '剪贴板导入</button>' +
    '<button class="btn" data-action="open-import">' + icon('import', 'icon-sm') + '批量导入</button>' +
    '<button class="btn btn-primary" data-action="add-profile">' + icon('plus', 'icon-sm') + '添加节点</button>';
}
function filteredProfiles() {
  const term = state.search.trim().toLowerCase();
  return state.db.profiles.filter((p) => {
    if (state.groupFilter !== 'all' && p.groupId !== state.groupFilter) return false;
    if (!term) return true;
    return [p.name, p.address, p.protocol, p.network, groupNameOf(p.groupId)].join(' ').toLowerCase().indexOf(term) >= 0;
  });
}
function groupNameOf(id) { const g = groupById(id); return g ? g.name : '默认分组'; }
function profileListHtml() {
  const db = state.db;
  if (db.profiles.length === 0) {
    return '<div class="empty-state"><div class="empty-art">' + icon('server') + '</div><div class="empty-title">还没有代理节点</div><div class="empty-desc">从剪贴板导入分享链接，粘贴 Base64 订阅内容，或先添加一个订阅地址。Veyro 会用 Rust 重新解析并管理所有节点。</div><div class="empty-actions"><button class="btn btn-primary" data-action="add-profile">' + icon('plus', 'icon-sm') + '添加第一个节点</button><button class="btn" data-action="import-clipboard">' + icon('copy', 'icon-sm') + '从剪贴板导入</button><button class="btn" data-action="open-import">' + icon('import', 'icon-sm') + '批量粘贴</button><button class="btn btn-soft" data-nav="subscriptions">' + icon('layers', 'icon-sm') + '添加订阅</button></div></div>';
  }
  const list = filteredProfiles();
  if (list.length === 0) {
    return '<div class="empty-state" style="min-height:280px"><div class="empty-art" style="width:68px;height:68px;border-radius:22px">' + icon('search') + '</div><div class="empty-title">没有匹配的节点</div><div class="empty-desc">换一个关键词，或切换到其他分组查看。</div><button class="btn" data-action="clear-profile-search">' + icon('x', 'icon-sm') + '清除筛选</button></div>';
  }
  return profileListViewHtml(list);
}
function profileCardHtml(p, index) {
  const selected = state.db.settings.selectedProfile === p.id;
  const meta = PROTO_META[p.protocol] || { short: 'PX' };
  const testing = state.testingIds.has(p.id);
  const speedTesting = state.speedTestingIds.has(p.id);
  const tags = [
    '<span class="tag proto">' + esc(p.protocol) + '</span>',
    '<span class="tag">' + esc((p.network || 'tcp').toUpperCase()) + '</span>',
    tlsLabel(p) ? '<span class="tag">' + esc(tlsLabel(p)) + '</span>' : '',
    p.flow ? '<span class="tag">' + esc(p.flow) + '</span>' : '',
    '<span class="tag">' + esc(groupNameOf(p.groupId)) + '</span>'
  ].filter(Boolean).join('');
  const failed = !!p.delayError;
  const latClass = testing ? 'none testing' : (failed ? 'bad' : latencyClass(p.delayMs));
  const latContent = testing ? icon('refresh', 'icon-sm') + '真连接测试中…' : '<span class="bars"><i></i><i></i><i></i><i></i></span>' + (failed ? '<span title="' + esc(p.delayError) + '">测试失败</span>' : (p.delayMs == null ? '未测试' : p.delayMs + ' ms'));
  const speed = speedTesting ? '<span class="speed-chip testing">测速中…</span>' : (p.speedMbps != null ? '<span class="speed-chip">' + Number(p.speedMbps).toFixed(1) + ' Mbps</span>' : '');
  return '<article class="profile-card ' + (selected ? 'active ' : '') + (testing || speedTesting ? 'testing-card ' : '') + '" style="animation-delay:' + Math.min(index, 12) * 24 + 'ms" data-action="select-profile" data-id="' + esc(p.id) + '">' +
    '<div class="profile-top"><div class="proto-badge ' + esc(p.protocol) + '">' + esc(meta.short) + '</div><div class="profile-info"><div class="profile-name-row"><span class="profile-name" title="' + esc(p.name) + '">' + esc(p.name) + '</span>' + (selected ? '<span class="current-flag">' + icon('check', 'icon-sm') + '当前使用</span>' : '') + '</div><div class="profile-endpoint" title="' + esc(p.address + ':' + p.port) + '">' + esc(p.address) + ':' + p.port + '</div></div>' +
    '<div class="profile-actions"><button class="icon-btn accent ' + (testing ? 'testing' : '') + '" data-action="test-profile" data-id="' + esc(p.id) + '" title="真连接延迟测试">' + icon(testing ? 'refresh' : 'zap', 'icon-sm') + '</button><button class="icon-btn accent ' + (speedTesting ? 'testing' : '') + '" data-action="test-speed" data-id="' + esc(p.id) + '" title="节点测速（真连接下载）">' + icon(speedTesting ? 'refresh' : 'gauge', 'icon-sm') + '</button><button class="icon-btn" data-action="copy-profile-link" data-id="' + esc(p.id) + '" title="复制分享链接">' + icon('link', 'icon-sm') + '</button><button class="icon-btn" data-action="edit-profile" data-id="' + esc(p.id) + '" title="编辑节点">' + icon('edit', 'icon-sm') + '</button><button class="icon-btn" data-action="duplicate-profile" data-id="' + esc(p.id) + '" title="复制节点">' + icon('copy', 'icon-sm') + '</button><button class="icon-btn danger" data-action="delete-profile" data-id="' + esc(p.id) + '" title="删除节点">' + icon('trash', 'icon-sm') + '</button></div></div>' +
    '<div class="profile-tags">' + tags + '</div>' +
    '<div class="profile-meta"><span class="latency ' + latClass + '">' + latContent + '</span><div class="profile-meta-right">' + speed + '<span>' + (testing ? '等待真连接结果' : (failed ? '真连接失败' : (p.delayUpdatedAt ? formatRelative(p.delayUpdatedAt) : '尚未测速'))) + '</span></div></div>' +
  '</article>';
}
function paintProfileList() {
  const box = $('#profile-list');
  if (box) box.innerHTML = profileListHtml();
  const actions = $('.page-profiles .page-actions');
  if (actions) actions.innerHTML = profileActionsHtml();
}

function renderSubscriptionsPage() {
  const db = state.db;
  const subCount = db.groups.filter((g) => g.kind !== 'default' && g.id !== 'default' && g.url).length;
  const actions = '<button class="btn" data-action="refresh-all-subs"' + (subCount === 0 ? ' disabled' : '') + '>' + icon('refresh', 'icon-sm') + '全部更新</button><button class="btn" data-action="refresh-subs-via-proxy"' + (subCount === 0 ? ' disabled' : '') + ' title="先启动内核，再经当前节点更新所有订阅">' + icon('shield', 'icon-sm') + '经代理更新</button><button class="btn btn-primary" data-action="add-subscription">' + icon('plus', 'icon-sm') + '添加订阅</button>';
  return '<div class="page page-subscriptions">' + pageHead('订阅管理', '拉取远程节点、查看流量用量并跟踪到期时间', actions) + '<div class="sub-grid">' + db.groups.map((g, i) => subscriptionCardHtml(g, i)).join('') + '</div></div>';
}
function subscriptionCardHtml(g, index) {
  const db = state.db;
  const isDefault = g.kind === 'default' || g.id === 'default';
  const count = db.profiles.filter((p) => p.groupId === g.id).length;
  let urlText = isDefault ? '手动添加、剪贴板导入与批量导入的节点' : g.url;
  let parsed = null;
  if (!isDefault) { try { const u = new URL(g.url); urlText = u.host + (u.pathname && u.pathname !== '/' ? u.pathname : ''); } catch (_) {} }
  const statusBadge = isDefault ? '<span class="status-badge ok"><span class="dot"></span>本地</span>' : (g.lastError ? '<span class="status-badge error"><span class="dot"></span>更新失败</span>' : '<span class="status-badge ok"><span class="dot"></span>已同步</span>');
  let usage = '';
  if (g.userinfo) {
    const info = g.userinfo;
    const used = (info.upload || 0) + (info.download || 0);
    const total = info.total || 0;
    const pct = total > 0 ? Math.min(100, Math.max(0, used / total * 100)) : 0;
    const remain = total > used ? total - used : 0;
    usage = '<div class="sub-usage"><div class="usage-head"><span>已用 <b>' + esc(formatBytes(used)) + '</b>' + (total > 0 ? ' / ' + esc(formatBytes(total)) : '') + '</span><b>' + (total > 0 ? pct.toFixed(1) + '%' : '未设总量') + '</b></div><div class="usage-track"><div class="usage-fill ' + (pct >= 85 ? '' : 'blue') + '" style="width:' + (total > 0 ? Math.max(pct, 1.5).toFixed(1) : 0) + '%"></div></div><div class="sub-usage-foot"><span>剩余 ' + (total > 0 ? esc(formatBytes(remain)) : '未知') + '</span><span>到期 ' + esc(formatExpire(info.expire)) + '</span></div></div>';
  } else if (!isDefault) {
    usage = '<div class="sub-usage"><div class="sub-usage-foot" style="margin-top:0"><span>未提供流量用量信息</span><span>到期时间未知</span></div></div>';
  }
  let actions = '';
  if (isDefault) {
    actions = '<button class="btn btn-sm btn-soft" data-action="goto-filter" data-group="default">' + icon('server', 'icon-sm') + '查看节点</button><button class="btn btn-sm btn-ghost" data-action="rename-group" data-id="' + esc(g.id) + '">' + icon('edit', 'icon-sm') + '重命名</button>';
  } else {
    actions = '<button class="btn btn-sm btn-soft" data-action="refresh-sub" data-id="' + esc(g.id) + '">' + icon('refresh', 'icon-sm') + '立即更新</button><button class="btn btn-sm btn-ghost" data-action="rename-group" data-id="' + esc(g.id) + '">' + icon('edit', 'icon-sm') + '重命名</button><button class="btn btn-sm btn-ghost" data-action="copy-sub-url" data-id="' + esc(g.id) + '" title="复制订阅地址">' + icon('link', 'icon-sm') + '</button><button class="btn btn-sm btn-ghost" style="color:var(--red)" data-action="delete-group" data-id="' + esc(g.id) + '" title="删除订阅及节点">' + icon('trash', 'icon-sm') + '</button>';
  }
  return '<article class="card sub-card ' + (isDefault ? 'default-card' : '') + '" style="animation-delay:' + Math.min(index, 9) * 38 + 'ms">' +
    '<div class="sub-top"><div class="sub-icon ' + (isDefault ? 'default' : '') + '">' + icon(isDefault ? 'inbox' : 'globe') + '</div><div class="sub-title-wrap"><div class="sub-title-row"><span class="sub-title" title="' + esc(g.name) + '">' + esc(g.name) + '</span>' + statusBadge + '</div><div class="sub-url" title="' + esc(isDefault ? urlText : g.url) + '">' + esc(urlText) + '</div></div></div>' +
    (g.lastError ? '<div class="sub-error" title="' + esc(g.lastError) + '">' + icon('info', 'icon-sm') + ' ' + esc(g.lastError) + '</div>' : '') +
    '<div class="sub-stats"><span class="inline-stat">' + icon('server', 'icon-sm') + '<b>' + count + '</b> 个节点</span><span class="inline-stat">' + icon('clock', 'icon-sm') + (isDefault ? '仅保存在本机' : '更新于 <b>' + esc(formatRelative(g.lastUpdate)) + '</b>') + '</span>' + (!isDefault && g.updateIntervalHours ? '<span class="inline-stat">' + icon('refresh', 'icon-sm') + '每 ' + g.updateIntervalHours + ' 小时</span>' : '') + '</div>' +
    usage + '<div class="sub-actions">' + actions + '</div></article>';
}
