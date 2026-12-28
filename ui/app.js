function hardCloseModal() {
  state.modal = null;
  const root = $('#modal-root');
  if (root) root.innerHTML = '';
  syncIpWebview();
}
function newProfile() {
  const group = state.groupFilter !== 'all' && groupById(state.groupFilter) ? state.groupFilter : 'default';
  return { id: '', name: '', groupId: group, protocol: 'vmess', address: '', port: 443, uuid: '', password: '', username: '', tls: false, alterId: 0, security: 'auto', network: 'tcp', headerType: '', host: '', path: '', serviceName: '', sni: '', alpn: [], flow: '', fingerprint: '', publicKey: '', shortId: '', allowInsecure: false, delayMs: null, delayError: null, speedMbps: null, delayUpdatedAt: 0, sort: 0, createdAt: 0, updatedAt: 0 };
}
function toastImport(result) {
  const parts = [];
  if (result.imported) parts.push('新增 ' + result.imported + ' 个节点');
  if (result.skipped) parts.push('跳过 ' + result.skipped + ' 个重复节点');
  if (parts.length) toast(parts.join('，'), result.imported ? 'success' : 'info');
  if (result.errors && result.errors.length) toast(result.errors[0], result.imported ? 'warn' : 'error', 5200);
}
async function refreshAfterFailure() {
  try {
    await reloadData();
    state.settingsDraft = null;
    state.ruleDraft = null;
    renderCurrent();
  } catch (_) {}
}

function persistThemePreference(theme) {
  // Appearance is a top-level preference: apply it immediately and persist it
  // without touching any other unsaved settings draft fields.
  const seq = (state.themeSaveSeq || 0) + 1;
  state.themeSaveSeq = seq;
  const run = (state.themeSave || Promise.resolve()).catch(() => {}).then(async () => {
    const saved = await api('update_settings', { settings: Object.assign({}, state.db.settings, { theme }) });
    state.db = saved;
    if (seq !== state.themeSaveSeq) return saved;
    const draftNeedsSync = !!(state.settingsDraft && state.settingsDraft.theme !== theme);
    if (state.settingsDraft) state.settingsDraft.theme = theme;
    applyAppearance();
    if (state.page === 'settings') {
      if (draftNeedsSync) renderCurrent();
      else {
        const dirty = $('#settings-dirty');
        if (dirty) dirty.style.display = settingsDirty() ? 'inline-flex' : 'none';
      }
    }
    return saved;
  });
  state.themeSave = run.catch(() => {});
  run.catch((error) => {
    if (seq !== state.themeSaveSeq) return;
    if (state.settingsDraft) state.settingsDraft.theme = state.db.settings.theme;
    applyAppearance();
    if (state.page === 'settings') renderCurrent();
    toast('外观保存失败：' + cleanError(error), 'error', 5600);
  });
}

async function persistSettings(next, message, resetDraft) {
  try {
    const saved = await api('update_settings', { settings: next });
    state.db = saved;
    if (resetDraft) { state.settingsDraft = null; state.ruleDraft = null; }
    await reloadData();
    applyAppearance();
    renderCurrent();
    // Saving route, TUN or proxy-related settings can change the real egress path.
    refreshActualExit();
    if (message) toast(message, 'success');
    return true;
  } catch (error) {
    toast(cleanError(error), 'error', 5600);
    await refreshAfterFailure();
    return false;
  }
}

function onProfileFieldChange(target) {
  const m = state.modal;
  if (!m || m.type !== 'profile') return;
  const field = target.dataset.field;
  if (!field) return;
  const d = m.data;
  if (target.type === 'checkbox') d[field] = target.checked;
  else if (field === 'port' || field === 'alterId') d[field] = Math.max(0, Number(target.value) || 0);
  else d[field] = target.value;
  if (field === 'protocol') {
    d.protocol = target.value;
    d.network = 'tcp';
    d.tls = false;
    d.allowInsecure = false;
    d.fingerprint = '';
    d.publicKey = '';
    d.shortId = '';
    d.flow = '';
    if (d.protocol === 'vmess') d.security = 'auto';
    else if (d.protocol === 'vless' || d.protocol === 'trojan') d.security = 'tls';
    else if (d.protocol === 'shadowsocks') d.security = 'aes-256-gcm';
    else d.security = 'none';
    const defaults = { vmess: 443, vless: 443, trojan: 443, shadowsocks: 8388, socks: 1080, http: 8080, hysteria2: 443, tuic: 443 };
    if (!d.port || Object.values(defaults).indexOf(Number(d.port)) >= 0) d.port = defaults[d.protocol] || 443;
  }
  if (field === 'security' && d.protocol === 'trojan' && target.value === 'reality' && !d.fingerprint) d.fingerprint = 'chrome';
  if (field === 'security' && d.protocol === 'vless' && target.value === 'reality' && !d.fingerprint) d.fingerprint = 'chrome';
}

function showProfileDelete(id) {
  const p = state.db.profiles.find((x) => x.id === id);
  if (!p) return;
  const runningActive = state.status && state.status.running && state.db.settings.selectedProfile === id;
  openModal({ type: 'confirm', title: '删除节点', message: '确定要删除节点 <b>' + esc(p.name) + '</b> 吗？此操作会从本地配置中移除该节点，且无法撤销。' + (runningActive ? '<br><br>当前内核正在使用该节点，删除后会立即停止内核。' : ''), confirmLabel: '删除节点', action: 'confirm-delete-profile', danger: true, iconName: 'trash', payload: { id } });
}
function showGroupDelete(id) {
  const g = groupById(id);
  if (!g) return;
  const count = state.db.profiles.filter((p) => p.groupId === id).length;
  openModal({ type: 'confirm', title: '删除订阅分组', message: '确定要删除分组 <b>' + esc(g.name) + '</b> 吗？<br><br>分组内的 <b>' + count + ' 个节点</b> 也会一并删除。该操作不会影响订阅服务器上的数据，且无法在本机撤销。', confirmLabel: '删除分组与节点', action: 'confirm-delete-group', danger: true, iconName: 'trash', payload: { id } });
}

function repaintTestState() {
  paintSidebar();
  if (state.page === 'profiles') paintProfileList();
  else if (state.page === 'dashboard') renderCurrent();
  paintLive();
}

async function runRealDelayTests(ids, title) {
  const pending = ids.filter((id) => !state.testingIds.has(id));
  if (!pending.length) { toast('所选节点已全部在测试队列中', 'info'); return; }
  pending.forEach((id) => state.testingIds.add(id));
  state.testAbort = false;
  repaintTestState();
  let done = 0, ok = 0, failed = 0;
  const total = pending.length;
  const batchSize = 8;
  try {
    for (let i = 0; i < pending.length; i += batchSize) {
      if (state.testAbort) break;
      const chunk = pending.slice(i, i + batchSize);
      const results = await Promise.all(chunk.map(async (id) => {
        try { return { id, ok: true, ms: await api('test_profile_delay', { id }) }; }
        catch (error) { return { id, ok: false, error: cleanError(error) }; }
      }));
      done += results.length;
      results.forEach((r) => { if (r.ok) ok++; else failed++; state.testingIds.delete(r.id); });
      await reloadData();
      repaintTestState();
    }
  } catch (error) {
    toast(cleanError(error), 'error', 5000);
  } finally {
    const aborted = state.testAbort;
    pending.forEach((id) => state.testingIds.delete(id));
    state.testAbort = false;
    try { await reloadData(); } catch (_) {}
    repaintTestState();
    if (aborted) toast('已停止测试：完成 ' + done + ' / ' + total + ' 个节点', 'info', 3600);
    else toast((title || '真连接延迟测试') + '完成：可达 ' + ok + ' / ' + total + (failed ? '，失败 ' + failed : ''), ok ? 'success' : 'warn', 4800);
  }
}

async function runNodeSpeedTest(id) {
  if (state.speedTestingIds.has(id)) { toast('该节点正在进行测速', 'info', 2000); return; }
  const profile = state.db.profiles.find((x) => x.id === id);
  if (!profile) return;
  state.speedTestingIds.add(id);
  repaintTestState();
  try {
    const mbps = await api('test_download_speed', { id });
    await reloadData();
    repaintTestState();
    toast('「' + profile.name + '」测速完成：' + Number(mbps).toFixed(2) + ' Mbps', 'success', 4800);
  } catch (error) {
    try { await reloadData(); } catch (_) {}
    repaintTestState();
    toast('「' + profile.name + '」测速失败：' + cleanError(error), 'error', 5600);
  } finally {
    state.speedTestingIds.delete(id);
    repaintTestState();
  }
}

async function handleClick(event) {
  const navEl = event.target.closest('[data-nav]');
  if (navEl) { navigate(navEl.dataset.nav); return; }
  const actionEl = event.target.closest('[data-action]');
  if (!actionEl) return;
  if (actionEl.tagName === 'BUTTON' && actionEl.disabled) return;
  const action = actionEl.dataset.action;
  if (action === 'close-modal' && actionEl.classList.contains('modal-backdrop') && event.target !== actionEl) return;
  const id = actionEl.dataset.id || '';
  switch (action) {
    case 'close-modal': closeModal(); break;
    case 'reload-boot': window.location.reload(); break;
    case 'toggle-core': {
      const remembered = [];
      if (state.db && state.db.settings.systemProxy) remembered.push('系统代理');
      if (state.db && state.db.settings.tunMode) remembered.push('TUN');
      await runAction('core', async () => {
        let result;
        try { result = state.status && state.status.running ? await api('stop_core') : await api('start_core'); }
        catch (error) { await reloadData(); renderCurrent(); throw error; }
        state.status = result;
        await reloadData();
        state.status = result;
        renderCurrent();
        state.exit.data = null;
        refreshActualExit();
        const stoppedMessage = '内核已停止，网络恢复直连' + (remembered.length ? '；已记住' + remembered.join('、') + '开启状态，下次启动自动恢复' : '');
        toast(result.running ? '连接已建立，本地代理开始工作' : stoppedMessage, 'success', remembered.length ? 5600 : 3200);
      });
      break;
    }
    case 'toggle-proxy': {
      const running = !!(state.status && state.status.running);
      await runAction('proxy', async () => {
        const enable = !state.db.settings.systemProxy;
        const status = await api('set_system_proxy', { enabled: enable });
        state.status = status;
        await reloadData();
        state.status = status;
        renderCurrent();
        state.exit.data = null;
        refreshActualExit();
        const message = enable
          ? (running ? 'Windows 系统代理已开启' : '已记住系统代理开启状态，启动内核后自动恢复')
          : (running ? 'Windows 系统代理已关闭并恢复' : '已关闭系统代理的自动恢复');
        toast(message, 'success', running ? 3200 : 4800);
      });
      break;
    }
    case 'set-route': {
      const mode = actionEl.dataset.mode;
      if (!mode || mode === state.db.settings.routeMode) break;
      const next = clone(state.db.settings);
      next.routeMode = mode;
      await runAction('settings', async () => { await persistSettings(next, '分流模式已切换为「' + routeLabel(mode) + '」', true); });
      break;
    }
    case 'toggle-field': {
      const field = actionEl.dataset.field;
      if (!field) break;
      const running = !!(state.status && state.status.running);
      const next = clone(state.db.settings);
      next[field] = !next[field];
      const tunField = field === 'tunMode';
      const message = next[field]
        ? (tunField && !running ? '已记住 TUN 开启状态，启动内核后自动恢复' : '已开启对应选项')
        : (tunField && !running ? '已关闭 TUN 的自动恢复' : '已关闭对应选项');
      await runAction('settings', async () => { await persistSettings(next, message, true); });
      break;
    }
    case 'refresh-exit':
      if (state.page === 'ip' && state.ipView === 'native' && state.ipExit.mode !== null) loadIpExit(true);
      else if (!state.exit.loading) loadExitInfo(true);
      break;
    case 'ip-view': {
      state.ipView = actionEl.dataset.view === 'native' ? 'native' : 'web';
      renderCurrent();
      if (state.ipView === 'native') { if (state.ipExit.mode === null) loadExitInfo(false); else loadIpExit(false); }
      break;
    }
    case 'ip-view-web': {
      state.ipView = 'web';
      state.ipOverlayError = null;
      renderCurrent();
      break;
    }
    case 'ip-web-refresh': {
      try { await api('ip_webview_refresh'); } catch (error) { toast(cleanError(error), 'error'); }
      break;
    }
    case 'ip-mode': {
      // Manual probes belong to the IP diagnostics page and never overwrite Dashboard's actual exit.
      state.ipExit.mode = actionEl.dataset.proxy === 'true';
      state.ipExit.viaProxy = state.ipExit.mode;
      state.ipExit.data = null;
      state.ipExit.error = null;
      state.ipExit.lastAt = 0;
      loadIpExit(true);
      break;
    }
    case 'copy-ip': {
      const shown = state.page === 'ip' && state.ipView === 'native' && state.ipExit.mode !== null ? state.ipExit : state.exit;
      if (!shown.data || !shown.data.ip) { toast('暂无可复制的 IP 信息', 'warn'); break; }
      const ok = await copyText(shown.data.ip);
      toast(ok ? 'IP 已复制到剪贴板' : '复制失败，请手动选择复制', ok ? 'success' : 'error');
      break;
    }
    case 'open-external': {
      const url = actionEl.dataset.url;
      try { await api('open_url', { url }); } catch (error) { toast(cleanError(error), 'error'); }
      break;
    }
    case 'add-profile': openModal({ type: 'profile', mode: 'add', data: newProfile() }); break;
    case 'edit-profile': {
      const p = state.db.profiles.find((x) => x.id === id);
      if (p) openModal({ type: 'profile', mode: 'edit', data: clone(p) });
      break;
    }
    case 'filter-group': state.groupFilter = actionEl.dataset.group || 'all'; renderCurrent(); break;
    case 'clear-profile-search': state.search = ''; renderCurrent(); break;
    case 'goto-filter': {
      const g = actionEl.dataset.group || 'all';
      state.groupFilter = g;
      state.search = '';
      navigate('profiles');
      break;
    }
    case 'select-profile': {
      if (!id) break;
      const p = state.db.profiles.find((x) => x.id === id);
      if (!p) break;
      if (state.db.settings.selectedProfile === id) { toast('该节点已是当前节点', 'info'); break; }
      await runAction('select', async () => {
        let result;
        try { result = await api('select_profile', { id }); }
        catch (error) { await reloadData(); renderCurrent(); throw error; }
        state.status = result;
        await reloadData();
        state.status = result;
        renderCurrent();
        toast('已切换至「' + p.name + '」' + (result.running ? '，内核已重载' : ''), 'success');
      });
      break;
    }
    case 'test-profile': {
      if (!state.db.profiles.some((x) => x.id === id)) break;
      await runRealDelayTests([id], '真连接延迟测试');
      break;
    }
    case 'test-all': {
      const list = filteredProfiles().filter((p) => !isInfoProfile(p));
      if (!list.length) { toast('当前列表没有可测试的真实节点', 'warn'); break; }
      await runRealDelayTests(list.map((p) => p.id), '真连接延迟测试');
      break;
    }
    case 'stop-tests': {
      state.testAbort = true;
      toast('正在停止测试，等待当前批次结束…', 'info', 2500);
      break;
    }
    case 'dashboard-ping': {
      if (state.testingIds.size > 0) { state.testAbort = true; toast('正在停止测试，等待当前批次结束…', 'info', 2500); break; }
      const ids = state.db.profiles.filter((p) => !isInfoProfile(p)).map((p) => p.id);
      if (!ids.length) { toast('没有可测试的真实节点', 'warn'); break; }
      await runRealDelayTests(ids, '真连接延迟测试');
      break;
    }
    case 'dashboard-speed': {
      const current = activeProfile();
      if (!current) { toast('请先选择一个节点', 'warn'); break; }
      await runNodeSpeedTest(current.id);
      break;
    }
    case 'test-speed': {
      await runNodeSpeedTest(id);
      break;
    }
    case 'duplicate-profile': {
      const p = state.db.profiles.find((x) => x.id === id);
      if (!p) break;
      await runAction('duplicate', async () => {
        const copy = await api('duplicate_profile', { id });
        await reloadData();
        renderCurrent();
        toast('已复制节点「' + copy.name + '」', 'success');
      });
      break;
    }
    case 'delete-profile': showProfileDelete(id); break;
    case 'confirm-delete-profile': {
      const pid = state.modal && state.modal.payload ? state.modal.payload.id : '';
      await runAction('delete', async () => {
        try { await api('delete_profile', { id: pid }); } catch (error) { throw error; }
        hardCloseModal();
        await reloadData();
        renderCurrent();
        toast('节点已删除', 'success');
      });
      break;
    }
    case 'copy-profile-link': {
      const links = await api('export_profiles', { ids: [id] }).catch(() => []);
      if (!links.length) { toast('没有可导出的节点', 'warn'); break; }
      const ok = await copyText(links[0]);
      toast(ok ? '分享链接已复制到剪贴板' : '复制失败', ok ? 'success' : 'error');
      break;
    }
    case 'open-import': openModal({ type: 'import', text: '', groupId: state.groupFilter !== 'all' ? state.groupFilter : 'default' }); break;
    case 'import-paste': {
      try {
        const text = await navigator.clipboard.readText();
        if (state.modal && state.modal.type === 'import') { state.modal.text = text; renderModal(true); const ta = $('#import-text'); if (ta) { ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); } }
        if (!text.trim()) toast('剪贴板为空', 'warn');
      } catch (_) { toast('读取剪贴板失败，请在文本框中手动粘贴', 'warn'); }
      break;
    }
    case 'import-clipboard': {
      await runAction('clipboard', async () => {
        let text = '';
        try { text = await navigator.clipboard.readText(); }
        catch (_) { openModal({ type: 'import', text: '', groupId: state.groupFilter !== 'all' ? state.groupFilter : 'default' }); toast('读取剪贴板失败，请手动粘贴内容', 'warn'); return; }
        if (!text.trim()) { toast('剪贴板为空', 'warn'); return; }
        const res = await api('import_profiles', { text, groupId: state.groupFilter !== 'all' ? state.groupFilter : null });
        await reloadData();
        if (state.page !== 'profiles') navigate('profiles'); else renderCurrent();
        toastImport(res);
      });
      break;
    }
    case 'add-subscription': openModal({ type: 'sub', name: '', url: '' }); break;
    case 'refresh-sub': {
      await runAction('refresh-sub', async () => {
        try {
          const res = await api('refresh_subscription', { groupId: id });
          await reloadData();
          renderCurrent();
          toast('订阅更新完成：新增 ' + res.added + '，更新 ' + res.updated + '，移除 ' + res.removed, 'success');
        } catch (error) {
          await reloadData();
          renderCurrent();
          toast(cleanError(error), 'error', 5600);
        }
      });
      break;
    }
    case 'refresh-all-subs': {
      await runAction('refresh-all', async () => {
        try {
          const results = await api('refresh_all_subscriptions');
          await reloadData();
          renderCurrent();
          const failed = state.db.groups.filter((g) => g.lastError).length;
          toast('订阅更新完成：成功 ' + results.length + ' 个' + (failed ? '，失败 ' + failed + ' 个（详见卡片）' : ''), failed ? 'warn' : 'success', 5000);
        } catch (error) { await refreshAfterFailure(); throw error; }
      });
      break;
    }
    case 'refresh-subs-via-proxy': {
      if (!state.status || !state.status.running) { toast('请先启动内核并连接可用节点，再经代理更新订阅', 'warn', 4200); break; }
      await runAction('refresh-proxy', async () => {
        try {
          const results = await api('refresh_all_subscriptions_via_proxy');
          await reloadData();
          renderCurrent();
          const failed = state.db.groups.filter((g) => g.lastError).length;
          toast('经代理更新完成：成功 ' + results.length + ' 个' + (failed ? '，失败 ' + failed + ' 个' : ''), failed ? 'warn' : 'success', 5200);
        } catch (error) { await refreshAfterFailure(); throw error; }
      });
      break;
    }
    case 'copy-sub-url': {
      const g = groupById(id);
      if (!g) break;
      const ok = await copyText(g.url);
      toast(ok ? '订阅地址已复制' : '复制失败', ok ? 'success' : 'error');
      break;
    }
    case 'rename-group': {
      const g = groupById(id);
      if (g) openModal({ type: 'rename', id: g.id, name: g.name });
      break;
    }
    case 'delete-group': showGroupDelete(id); break;
    case 'confirm-delete-group': {
      const gid = state.modal && state.modal.payload ? state.modal.payload.id : '';
      await runAction('delete-group', async () => {
        try { await api('delete_group', { id: gid }); } catch (error) { throw error; }
        hardCloseModal();
        if (state.groupFilter === gid) state.groupFilter = 'all';
        await reloadData();
        renderCurrent();
        toast('订阅分组及其中节点已删除', 'success');
      });
      break;
    }
    case 'set-log-level': state.logView.level = actionEl.dataset.level || 'all'; renderCurrent(); paintLogList(); break;
    case 'refresh-logs': {
      try { state.logs = await api('get_logs', { limit: 600 }); paintLogList(); } catch (error) { toast(cleanError(error), 'error'); }
      break;
    }
    case 'clear-logs': {
      await runAction('clear-logs', async () => {
        await api('clear_logs');
        state.logs = await api('get_logs', { limit: 600 });
        paintLogList();
        toast('日志已清空', 'success');
      });
      break;
    }
    case 'pick-theme': {
      const draft = ensureSettingsDraft();
      const theme = actionEl.dataset.theme || 'system';
      draft.theme = theme;
      applyAppearance(theme);
      renderCurrent();
      persistThemePreference(theme);
      break;
    }
    case 'pick-engine': {
      const draft = ensureSettingsDraft();
      draft.engine = actionEl.dataset.engine || 'sing-box';
      renderCurrent();
      break;
    }
    case 'toggle-draft': {
      const draft = ensureSettingsDraft();
      const field = actionEl.dataset.field;
      if (!field) break;
      draft[field] = !draft[field];
      applyAppearance(draft.theme);
      renderCurrent();
      break;
    }
    case 'reset-settings': {
      state.settingsDraft = clone(state.db.settings);
      applyAppearance();
      renderCurrent();
      toast('已还原为上次保存的设置', 'info');
      break;
    }
    case 'save-settings': {
      await runAction('save-settings', async () => {
        const next = clone(ensureSettingsDraft());
        if (next.tunMode && next.engine === 'xray') { toast('TUN 模式仅支持 sing-box，请关闭 TUN 或切换内核', 'warn'); return; }
        if (!next.clientPort || !next.apiPort) { toast('端口必须大于 0', 'warn'); return; }
        if (Number(next.clientPort) === Number(next.apiPort)) { toast('本地代理端口与 API 端口不能相同', 'warn'); return; }
        const running = !!(state.status && state.status.running);
        await persistSettings(next, running ? '设置已保存并应用' : '设置已保存，启动内核时按当前开关状态生效', true);
      });
      break;
    }
    case 'save-rules': {
      await runAction('save-rules', async () => {
        const d = ensureRuleDraft();
        const next = clone(state.db.settings);
        next.customDirect = linesToList(d.customDirect);
        next.customBlock = linesToList(d.customBlock);
        next.customProxy = linesToList(d.customProxy);
        await persistSettings(next, '分流规则已保存并应用到内核配置', true);
      });
      break;
    }
    case 'open-data-dir': {
      try { await api('open_data_dir'); } catch (error) { toast(cleanError(error), 'error'); }
      break;
    }
    case 'open-program-dir': {
      try { await api('open_program_dir'); } catch (error) { toast(cleanError(error), 'error'); }
      break;
    }
    case 'restart-core-settings': {
      await runAction('restart-core', async () => {
        try {
          const result = await api('restart_core');
          state.status = result;
          await reloadData();
          state.status = result;
          renderCurrent();
          toast('配置已重载，内核已重启', 'success', 3800);
        } catch (error) { await reloadData(); renderCurrent(); throw error; }
      });
      break;
    }
    case 'clear-statistics': {
      await runAction('clear-stats', async () => {
        const db = await api('clear_server_statistics');
        state.db = db;
        await reloadData();
        renderCurrent();
        toast('已清除全部服务器延迟与测速统计', 'success', 3600);
      });
      break;
    }
    case 'export-backup': {
      await runAction('backup', async () => {
        const raw = await api('export_backup');
        const blob = new Blob([raw], { type: 'application/json' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = 'Veyro-backup-' + new Date().toISOString().slice(0, 10) + '.json';
        document.body.appendChild(a); a.click(); a.remove();
        setTimeout(() => URL.revokeObjectURL(url), 4000);
        const copied = await copyText(raw);
        toast(copied ? '备份已下载并复制到剪贴板' : '备份文件已下载', 'success', 4200);
      });
      break;
    }
    case 'apply-backup': {
      const raw = state.modal && state.modal.raw ? state.modal.raw : '';
      await runAction('apply-backup', async () => {
        const db = await api('import_backup', { raw });
        hardCloseModal();
        state.settingsDraft = null; state.ruleDraft = null; state.groupFilter = 'all'; state.search = '';
        await reloadData();
        state.db = db;
        navigate('dashboard');
        toast('备份已导入，共恢复 ' + db.profiles.length + ' 个节点', 'success');
      });
      break;
    }
    default: break;
  }
}

function handleInput(event) {
  const t = event.target;
  if (!t) return;
  if (t.id === 'profile-search') { state.search = t.value; paintProfileList(); return; }
  if (t.id === 'log-search') { state.logView.search = t.value; paintLogList(); return; }
  if (t.dataset && t.dataset.ruleField) {
    const draft = ensureRuleDraft();
    draft[t.dataset.ruleField] = t.value;
    const foot = $('.rule-foot .dirty-hint');
    if (foot) { if (!rulesDirty()) foot.remove(); } else if (rulesDirty()) { const btnWrap = $('.rule-foot'); if (btnWrap) btnWrap.insertAdjacentHTML('afterbegin', '<span class="dirty-hint">有尚未保存的规则修改</span>'); }
    return;
  }
  if (t.dataset && t.dataset.draftField) {
    if (t.tagName === 'SELECT' || t.type === 'checkbox') return;
    const draft = ensureSettingsDraft();
    const field = t.dataset.draftField;
    draft[field] = (field === 'clientPort' || field === 'apiPort') ? (Number(t.value) || 0) : t.value;
    paintSettingsDirty();
    return;
  }
  if (t.dataset && t.dataset.field && state.modal) {
    if (t.tagName === 'SELECT' || t.type === 'checkbox') return;
    const m = state.modal;
    const field = t.dataset.field;
    if (m.type === 'profile') {
      if (field === 'port' || field === 'alterId') m.data[field] = Math.max(0, Number(t.value) || 0);
      else m.data[field] = t.value;
    } else if (m.type === 'import') {
      if (field === 'text') m.text = t.value;
      else if (field === 'groupId') m.groupId = t.value;
    } else {
      m[field] = t.value;
    }
  }
}

function handleChange(event) {
  const t = event.target;
  if (!t) return;
  if (t.id === 'profile-sort') {
    state.profileSort = t.value || 'default';
    paintProfileList();
    return;
  }
  if (t.id === 'backup-input') {
    const file = t.files && t.files[0];
    t.value = '';
    if (!file) return;
    file.text().then((raw) => {
      let summary = '';
      try {
        const parsed = JSON.parse(raw);
        if (!parsed || !Array.isArray(parsed.profiles) || !Array.isArray(parsed.groups)) throw new Error('bad shape');
        summary = '该文件包含 <b>' + parsed.profiles.length + ' 个节点</b>、<b>' + parsed.groups.length + ' 个分组</b>。<br><br>';
      } catch (_) { toast('选择的文件不是有效的 Veyro 备份 JSON', 'error'); return; }
      openModal({ type: 'confirm', title: '导入备份', message: '从 <b>' + esc(file.name) + '</b> 恢复配置。' + summary + '导入后将<b>替换</b>当前全部节点、订阅与设置，并停止正在运行的内核。是否继续？', confirmLabel: '确认导入并替换', action: 'apply-backup', danger: true, iconName: 'database', raw });
    }).catch((error) => toast('读取备份文件失败：' + cleanError(error), 'error'));
    return;
  }
  if (t.dataset && t.dataset.draftField) {
    const draft = ensureSettingsDraft();
    const field = t.dataset.draftField;
    if (t.type === 'checkbox') draft[field] = t.checked;
    else if (field === 'clientPort' || field === 'apiPort') draft[field] = Number(t.value) || 0;
    else draft[field] = t.value;
    if (t.tagName === 'SELECT') { renderCurrent(); } else { paintSettingsDirty(); }
    return;
  }
  if (t.dataset && t.dataset.field && state.modal) {
    if (t.tagName !== 'SELECT' && t.type !== 'checkbox') return;
    if (state.modal.type === 'profile') {
      onProfileFieldChange(t);
      renderModal(true);
    } else {
      const m = state.modal;
      const field = t.dataset.field;
      if (m.type === 'import') { if (field === 'groupId') m.groupId = t.value; }
      else m[field] = t.type === 'checkbox' ? t.checked : t.value;
    }
  }
}

async function handleSubmit(event) {
  const form = event.target;
  if (!form || !form.id) return;
  event.preventDefault();
  if (state.busy) return;
  if (form.id === 'profile-form') {
    const m = state.modal;
    if (!m || m.type !== 'profile') return;
    const p = clone(m.data);
    p.name = String(p.name || '').trim();
    p.address = String(p.address || '').trim();
    p.port = Number(p.port) || 0;
    p.alterId = Number(p.alterId) || 0;
    if (!p.name) p.name = p.address ? p.address + ':' + p.port : '新节点';
    await runAction('save-profile', async () => {
      const saved = await api('save_profile', { profile: p });
      hardCloseModal();
      await reloadData();
      renderCurrent();
      toast(m.mode === 'edit' ? '节点修改已保存' : '已添加节点「' + saved.name + '」', 'success');
    });
  } else if (form.id === 'import-form') {
    const m = state.modal;
    if (!m || m.type !== 'import') return;
    const text = m.text || '';
    if (!text.trim()) { toast('请先粘贴节点链接或订阅文本', 'warn'); return; }
    await runAction('import-submit', async () => {
      const res = await api('import_profiles', { text, groupId: m.groupId || 'default' });
      hardCloseModal();
      await reloadData();
      if (state.page !== 'profiles') navigate('profiles'); else renderCurrent();
      toastImport(res);
    });
  } else if (form.id === 'sub-form') {
    const m = state.modal;
    if (!m || m.type !== 'sub') return;
    const url = String(m.url || '').trim();
    if (!url) { toast('请输入订阅地址', 'warn'); return; }
    await runAction('add-sub', async () => {
      const group = await api('add_subscription', { name: String(m.name || '').trim() || null, url });
      hardCloseModal();
      await reloadData();
      renderCurrent();
      toast('订阅「' + group.name + '」已添加并完成首次同步', 'success', 4200);
    });
  } else if (form.id === 'rename-form') {
    const m = state.modal;
    if (!m || m.type !== 'rename') return;
    const name = String(m.name || '').trim();
    if (!name) { toast('分组名称不能为空', 'warn'); return; }
    await runAction('rename', async () => {
      await api('rename_group', { id: m.id, name });
      hardCloseModal();
      await reloadData();
      renderCurrent();
      toast('分组已重命名为「' + name + '」', 'success');
    });
  }
}

function bindRenderedPage() {
  if (state.page === 'logs') paintLogList();
}

function setupWindowControls() {
  try {
    const tw = window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow ? window.__TAURI__.window.getCurrentWindow() : null;
    state.tauriWindow = tw;
    if (!tw) return;
    $('#win-min').addEventListener('click', () => tw.minimize());
    $('#win-max').addEventListener('click', () => tw.toggleMaximize());
    $('#win-close').addEventListener('click', () => tw.close());
    $('#titlebar').addEventListener('dblclick', (e) => { if (!e.target.closest('.win-btn')) tw.toggleMaximize(); });
  } catch (_) {}
}

async function initApp() {
  setupWindowControls();
  document.addEventListener('click', (event) => { handleClick(event); });
  document.addEventListener('input', handleInput);
  document.addEventListener('change', handleChange);
  document.addEventListener('submit', handleSubmit);
  document.addEventListener('keydown', (event) => { if (event.key === 'Escape' && state.modal) closeModal(); });
  window.addEventListener('resize', () => { syncIpWebview(); });
  if (!window.__TAURI__ || !window.__TAURI__.core) {
    $('#view').innerHTML = '<div class="boot-screen boot-error"><div class="boot-title">Veyro 需要桌面运行时</div><div class="boot-sub">请通过编译后的 Veyro 桌面程序打开本界面，Tauri IPC 桥接在普通浏览器中不可用。</div></div>';
    return;
  }
  installBackendSync();
  try {
    const boot = await api('get_bootstrap');
    state.boot = boot;
    state.db = boot.db;
    state.status = boot.status;
    state.lastStatusKey = statusKey(boot.status);
    state.samplesDown = Array.from({ length: 24 }, () => 0);
    state.samplesUp = Array.from({ length: 24 }, () => 0);
    applyAppearance();
    paintSidebar();
    renderCurrent();
    startBackgroundPollers();
    setTimeout(() => loadExitInfo(true), 350);
  } catch (error) {
    $('#view').innerHTML = '<div class="boot-screen boot-error"><div class="boot-orb" style="animation:none"></div><div class="boot-title">Veyro 启动失败</div><div class="boot-sub">' + esc(cleanError(error)) + '</div><button class="btn btn-primary" data-action="reload-boot">重新加载</button></div>';
  }
}

initApp();
