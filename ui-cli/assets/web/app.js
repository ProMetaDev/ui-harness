/* UI V5 / Phase 0-1: workbench shell wired to the existing /api.
   No framework, no third-party runtime. */
(function () {
  'use strict';
  const $ = (s, root) => (root || document).querySelector(s);
  const $$ = (s, root) => Array.from((root || document).querySelectorAll(s));
  const state = {
    meta: null, ready: null, sessions: [], busy: false, seq: 0,
    eventLog: [], approvalSeq: 0, checkpoint: '', changes: null,
    treePath: '', messageCount: 0, lastTurn: null,
    sessionQuery: '', sessionLimit: 20,
    failed: false, lastTask: '', lastError: '',
    tokens: 0, budget: 0
  };
  let es = null;
  let reconnectTimer = null;
  let themePref = 'auto';
  let tourIndex = 0;
  let paletteIndex = 0;
  let paletteActions = [];
  let treeRefreshTimer = null;

  function tourSeen() {
    try { if (localStorage.getItem('ui-tour-seen')) return true; } catch (_) {}
    return document.cookie.split('; ').some((c) => c === 'ui-tour-seen=1');
  }
  function markTourSeen() {
    try { localStorage.setItem('ui-tour-seen', '1'); } catch (_) {}
    try { document.cookie = 'ui-tour-seen=1; Path=/; Max-Age=31536000; SameSite=Lax'; } catch (_) {}
  }
  function readPref(name, fallback) {
    try { const value = localStorage.getItem(name); if (value) return value; } catch (_) {}
    const hit = document.cookie.split('; ').find((c) => c.startsWith(name + '='));
    return hit ? decodeURIComponent(hit.slice(name.length + 1)) : fallback;
  }
  function writePref(name, value) {
    try { localStorage.setItem(name, value); } catch (_) {}
    try { document.cookie = name + '=' + encodeURIComponent(value) + '; Path=/; Max-Age=31536000; SameSite=Lax'; } catch (_) {}
  }
  function rememberTask(text) {
    try { localStorage.setItem('ui-last-task', text || ''); } catch (_) {}
  }
  function forgetTask() {
    try { localStorage.removeItem('ui-last-task'); } catch (_) {}
  }
  try {
    // 页面刷新后不能把上一次失败的任务丢掉；重试按钮仍需要它。
    state.lastTask = localStorage.getItem('ui-last-task') || '';
  } catch (_) {}

  function toast(text) {
    const t = $('#toast'); t.textContent = text; t.classList.add('show');
    clearTimeout(toast.timer); toast.timer = setTimeout(() => t.classList.remove('show'), 2400);
  }

  /* ---------- legacy moments: theme, UU, splash, palette, tour ---------- */
  function applyTheme(pref) {
    themePref = pref || 'auto';
    const dark = themePref === 'dark' || (themePref === 'auto' && window.matchMedia && matchMedia('(prefers-color-scheme: dark)').matches);
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    writePref('ui-theme', themePref);
    const label = {auto: '自动', light: '明亮', dark: '暗色'}[themePref] || '自动';
    const menu = $('#menuThemeLabel'); if (menu) menu.textContent = label;
    const btn = $('#themeBtn'); if (btn) btn.title = '外观：' + label;
  }
  function cycleTheme() {
    const order = ['auto', 'light', 'dark'];
    applyTheme(order[(order.indexOf(themePref) + 1) % order.length]);
    toast('外观：' + ({auto: '跟随系统', light: '明亮', dark: '暗色'}[themePref] || '自动'));
  }
  function applyMascot(value) {
    const on = value !== 'off';
    document.documentElement.dataset.mascot = on ? 'on' : 'off';
    writePref('ui-mascot', on ? 'on' : 'off');
    const b = $('#menuMascot b'); if (b) b.textContent = on ? '开' : '关';
  }
  function toggleMascot() {
    applyMascot(document.documentElement.dataset.mascot === 'off' ? 'on' : 'off');
  }
  function setUuMood(mood) {
    const btn = $('#uuButton'); if (!btn) return;
    const labels = {idle: '空闲', thinking: '思考中', waiting: '等待审批', happy: '完成', error: '失败'};
    btn.dataset.mood = mood;
    const svg = btn.querySelector('.uu'); if (svg) svg.dataset.mood = mood;
    btn.setAttribute('aria-label', 'UU 状态：' + (labels[mood] || mood));
    btn.title = 'UU · ' + (labels[mood] || mood);
  }
  function updateBudget() {
    const used = Number(state.tokens) || 0;
    const budget = Number(state.budget) || 0;
    const pct = budget > 0 ? Math.min(100, Math.round(used / budget * 100)) : 0;
    const tok = $('#tok'), max = $('#budgetMax'), bar = $('#rbar'), pctEl = $('#rpct');
    if (tok) tok.textContent = used.toLocaleString();
    if (max) max.textContent = budget > 0 ? budget.toLocaleString() : '—';
    if (bar) bar.style.width = pct + '%';
    if (pctEl) pctEl.textContent = pct + '%';
  }
  function updateChain() {
    const blocks = $('#chainBlocks'); if (!blocks) return;
    const events = state.eventLog || [];
    blocks.textContent = '';
    const recent = events.slice(-18);
    if (!recent.length) {
      const genesis = document.createElement('span');
      genesis.className = 'chain-empty';
      genesis.textContent = 'GENESIS';
      blocks.appendChild(genesis);
    } else {
      recent.forEach((ev, i) => {
        const b = document.createElement('i');
        b.className = 'chain-block' + (state.chainOk ? ' verified' : ' pending');
        b.style.animationDelay = (i * 18) + 'ms';
        b.title = (ev.type || 'event') + (ev.name ? ' · ' + ev.name : '') + (ev.detail ? ' · ' + String(ev.detail).slice(0, 80) : '');
        blocks.appendChild(b);
      });
    }
    // HASH CHAIN 只描述日志链本身；任务失败不是链损坏。避免把 task error 误报成
    // HASH CHAIN ERROR，和记录页“已验证”互相矛盾。
    let status = state.chainOk ? 'VERIFIED' : 'PENDING';
    if (state.busy) status = 'LIVE';
    const el = $('#chainStatus');
    if (el) { el.textContent = status; el.className = 'chain-status ' + status.toLowerCase(); }
    const count = $('#chainCount'); if (count) count.textContent = events.length + ' EVENTS';
    const seq = $('#chainSeq'); if (seq) seq.textContent = 'SEQ ' + events.length;
  }
  function finishSplash() {
    const s = $('#splash'); if (!s) return;
    s.classList.add('gone');
    setTimeout(() => { s.hidden = true; }, 300);
    try {
      if (!navigator.webdriver && !tourSeen() && !new URLSearchParams(location.search).has('shot')) {
        setTimeout(() => startTour(false), 500);
      }
    } catch (_) {}
  }
  function runSplash() {
    const s = $('#splash'); if (!s) return;
    if (new URLSearchParams(location.search).has('shot') || new URLSearchParams(location.search).has('nosplash')) {
      s.hidden = true; return;
    }
    s.hidden = false;
    const ticks = $('#splashTicks');
    if (ticks) {
      ticks.textContent = '';
      for (let i = 0; i < 5; i++) ticks.appendChild(document.createElement('i'));
      Array.from(ticks.children).forEach((el, i) => setTimeout(() => el.classList.add('on'), 700 + i * 120));
    }
    const steps = $('#splashSteps');
    if (steps) {
      steps.textContent = '';
      ['READY', 'JOURNAL', 'MODEL', 'TOOLS'].forEach((label, i) => {
        const row = document.createElement('div');
        const b = document.createElement('b'); b.textContent = label;
        row.appendChild(b); row.appendChild(document.createTextNode('初始化'));
        steps.appendChild(row);
        setTimeout(() => row.classList.add('on'), 850 + i * 170);
      });
    }
    setTimeout(() => { s.classList.add('settled'); const ok = $('#splashOk'); if (ok) ok.hidden = false; }, 1700);
    setTimeout(finishSplash, 2500);
  }
  function tourStops() {
    return [
      {selector: '#input', title: '开始一个任务', text: '在中央输入框描述你想要的结果，Enter 发送，Shift+Enter 换行。'},
      {selector: '#tools', title: '控制执行范围', text: '左侧工具按钮决定下一轮可用能力；灰色是关闭，亮起是开启。'},
      {selector: '#reviewBtn', title: '审阅修改', text: '任务完成后点击这里查看 diff，逐文件、逐 hunk 接受或拒绝。'},
      {selector: '#auditBtn, #navRecord', title: '审计与回放', text: '右侧审计卡或顶部“记录”可以校验 hash chain、回放事件和导出。'}
    ];
  }
  function renderTour() {
    const stops = tourStops();
    const stop = stops[tourIndex];
    const card = $('#tourCard'), hole = $('#tourHole');
    if (!stop || !card || !hole) return;
    const target = $(stop.selector.split(',')[0]);
    if (target) {
      const r = target.getBoundingClientRect();
      hole.hidden = false;
      hole.style.left = Math.max(4, r.left - 4) + 'px';
      hole.style.top = Math.max(4, r.top - 4) + 'px';
      hole.style.width = Math.max(12, r.width + 8) + 'px';
      hole.style.height = Math.max(12, r.height + 8) + 'px';
    } else {
      hole.hidden = true;
    }
    $('#tourStep').textContent = String(tourIndex + 1).padStart(2, '0') + ' / ' + String(stops.length).padStart(2, '0');
    $('#tourTitle').textContent = stop.title;
    $('#tourText').textContent = stop.text;
    $('#tourBack').disabled = tourIndex === 0;
    $('#tourNext').textContent = tourIndex === stops.length - 1 ? '完成' : '下一步';
    card.hidden = false;
  }
  function startTour(force) {
    if (!force && tourSeen()) return;
    tourIndex = 0;
    renderTour();
  }
  function endTour() {
    const card = $('#tourCard'), hole = $('#tourHole');
    if (card) card.hidden = true;
    if (hole) hole.hidden = true;
    markTourSeen();
  }
  function paletteActionsList() {
    return [
      {label: '新建会话', k: '', run: createSession},
      {label: '打开项目', k: '', run: openProjectPicker},
      {label: '切换到工作台', k: '', run: closeRecord},
      {label: '打开执行记录', k: '', run: openRecord},
      {label: '切换外观', k: '', run: cycleTheme},
      {label: '显示 / 隐藏 UU', k: '', run: toggleMascot},
      {label: '重新看引导', k: '?', run: () => startTour(true)}
    ];
  }
  function renderPalette() {
    const list = $('#paletteList'); if (!list) return;
    const q = ($('#paletteInput').value || '').trim().toLowerCase();
    paletteActions = paletteActionsList().filter((a) => !q || a.label.toLowerCase().includes(q));
    if (paletteIndex >= paletteActions.length) paletteIndex = Math.max(0, paletteActions.length - 1);
    list.textContent = '';
    paletteActions.forEach((a, i) => {
      const row = document.createElement('button');
      row.type = 'button'; row.className = 'palette-row' + (i === paletteIndex ? ' on' : '');
      const label = document.createElement('span'); label.textContent = a.label;
      row.appendChild(label);
      if (a.k) { const k = document.createElement('kbd'); k.textContent = a.k; row.appendChild(k); }
      row.onclick = () => { closePalette(); a.run(); };
      list.appendChild(row);
    });
  }
  function openPalette() {
    const p = $('#palette'); if (!p) return;
    p.hidden = false; paletteIndex = 0;
    const input = $('#paletteInput'); if (input) { input.value = ''; input.focus(); }
    renderPalette();
  }
  function closePalette() {
    const p = $('#palette'); if (p) p.hidden = true;
    const input = $('#paletteInput'); if (input) input.value = '';
  }
  function runPaletteSelection() {
    const a = paletteActions[paletteIndex];
    if (!a) return;
    closePalette(); a.run();
  }
  async function json(url, opts) {
    const r = await fetch(url, opts);
    const t = await r.text();
    let d = null;
    try { d = JSON.parse(t); } catch (e) {}
    if (!r.ok || (d && d.ok === false)) throw new Error((d && (d.error || d.reason)) || ('HTTP ' + r.status));
    return d;
  }
  function fmtTime(ts) {
    try { return new Date(ts || Date.now()).toLocaleTimeString('zh-CN', {hour12:false}); }
    catch (e) { return ''; }
  }
  function basename(p) {
    return String(p || '').replace(/\\/g, '/').split('/').filter(Boolean).pop() || '工作区';
  }

  /* ---------- meta ---------- */
  async function loadMeta() {
    try {
      const [meta, ready, sessions, providers] = await Promise.all([
        json('/api/meta'), json('/api/ready'), json('/api/sessions'), json('/api/providers')
      ]);
      state.meta = meta; state.ready = ready;
      state.budget = Number(ready.budget) || 0;
      const mt = $('#maxTokens'); if (mt && state.budget > 0) mt.value = state.budget;
      updateBudget();
      state.sessions = (sessions && sessions.sessions) || [];
      const name = basename(meta.workspace);
      $('#projectName').textContent = name;
      $('#wsName').textContent = name;
      $('#wsPath').textContent = meta.workspace || '';
      $('#crumbProject').textContent = name;
      const modelSel = $('#modelSel');
      modelSel.textContent = '';
      const providerList = (providers && providers.available) || [];
      state.hasProviders = providerList.length > 0;
      if (state.hasProviders) {
        providerList.forEach((p) => {
          const opt = document.createElement('option');
          opt.value = p.name || '';
          opt.textContent = (p.name || '') + (p.model ? ' · ' + p.model : '');
          modelSel.appendChild(opt);
        });
        const current = (providers && (providers.current || providers.default)) || providerList[0].name;
        if (current) modelSel.value = current;
        modelSel.disabled = false;
        modelSel.title = '下一轮生效';
        modelSel.onchange = async () => {
          try {
            await json('/api/runconfig', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({provider:modelSel.value})});
            toast('模型 provider 已切换，下一轮生效');
          } catch (e) { toast('模型切换失败：' + e.message); }
        };
      } else {
        const opt = document.createElement('option');
        opt.textContent = meta.model === 'external' ? '外部模型' : (meta.model || '当前模型');
        opt.value = meta.model || '';
        modelSel.appendChild(opt);
        modelSel.disabled = true;
      }
      renderTools(meta.tools || []);
      renderTasks();
      const jstep = (ready.steps || []).find((s) => s.id === 'journal');
      state.chainOk = !!(jstep && /链完整/.test(jstep.detail || ''));
      updateChain();
      if (!state.messageCount) { showWelcome(); updateFlow({type:'idle'}); }
      await loadTree('');
    } catch (e) {
      addSystem('无法读取工作区：' + e.message);
    }
  }
  function renderTools(tools) {
    const box = $('#tools'); if (!box) return;
    box.textContent = '';
    const groups = new Map(['文件', '代码', '命令', '任务', '扩展', '上下文', '其它'].map(label => [label, []]));
    for (const t of tools) {
      const label = groups.has(t.category) ? t.category : '其它';
      groups.get(label).push(t);
    }
    const buttons = [];
    async function configure(include) {
      const selected = buttons.filter(include).map(b => b.dataset.name);
      const controls = box.querySelectorAll('button');
      controls.forEach(b => { b.disabled = true; });
      try {
        await json('/api/runconfig', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({tools:selected})});
        buttons.forEach(b => {
          const on = selected.includes(b.dataset.name);
          b.classList.toggle('on', on);
          b.setAttribute('aria-pressed', String(on));
        });
        toast('工具集合已更新，下一轮生效');
      } catch (e) { toast('工具设置失败：' + e.message); }
      finally { controls.forEach(b => { b.disabled = false; }); }
    }
    if (!tools.length) { box.textContent = '暂无可用工具'; return; }
    const actions = fileElement('div', 'tool-actions', '');
    for (const on of [true, false]) {
      const action = fileElement('button', 'btn ghost', on ? '全部启用' : '全部关闭');
      action.addEventListener('click', () => configure(() => on));
      actions.appendChild(action);
    }
    box.appendChild(actions);
    for (const [label, items] of groups) {
      if (!items.length) continue;
      const group = document.createElement('details');
      group.className = 'tool-group';
      group.open = true;
      group.appendChild(fileElement('summary', '', `${label} · ${items.length}`));
      for (const t of items) {
        const b = fileElement('button', 'tool on', '');
        b.dataset.name = t.name;
        b.setAttribute('aria-pressed', 'true');
        b.title = (t.summary || t.name) + ' · 点击切换下一轮是否启用';
        const info = fileElement('span', 'tool-info', t.name);
        info.appendChild(fileElement('small', '', t.summary || t.description || '暂无说明'));
        b.append(fileElement('span', 'tdot', ''), info);
        b.addEventListener('click', () => configure(item => item === b ? !item.classList.contains('on') : item.classList.contains('on')));
        buttons.push(b);
        group.appendChild(b);
      }
      box.appendChild(group);
    }
  }

  /* ---------- files ---------- */
  const fileTabs = new Map();
  let activeFile = '';
  let fileEditing = false;
  let findHits = [];
  let findIndex = 0;

  function fileElement(tag, cls, text) {
    const el = document.createElement(tag);
    el.className = cls;
    el.textContent = text;
    if (tag === 'button') el.type = 'button';
    return el;
  }
  function highlightFile() {
    $$('#tree [data-file]').forEach(row => {
      row.classList.toggle('selected', row.dataset.file === activeFile);
    });
  }
  async function loadTree(path, container = $('#tree')) {
    container.replaceChildren(fileElement('div', 'side-empty', '读取中…'));
    try {
      const data = await json('/api/tree?path=' + encodeURIComponent(path));
      if (data.error) throw new Error(data.error);
      container.replaceChildren();
      for (const entry of data.entries || []) {
        const next = path ? path + '/' + entry.name : entry.name;
        const row = fileElement('button', 'tree-row', '');
        const caret = fileElement('span', 'caret', entry.dir ? '▸' : '');
        row.title = next;
        row.append(caret, fileElement('span', 'fi', entry.dir ? '▱' : '▤'),
          fileElement('span', 'fname', entry.name));
        container.append(row);
        if (entry.dir) {
          const children = fileElement('div', 'tree-children', '');
          children.hidden = true;
          container.append(children);
          row.setAttribute('aria-expanded', 'false');
          row.onclick = () => {
            children.hidden = !children.hidden;
            caret.textContent = children.hidden ? '▸' : '▾';
            row.setAttribute('aria-expanded', String(!children.hidden));
            if (!children.hidden && !children.childElementCount) loadTree(next, children);
          };
        } else {
          row.dataset.file = next;
          row.classList.toggle('selected', next === activeFile);
          row.onclick = () => openFile(next);
        }
      }
      if (!container.childElementCount) container.append(fileElement('div', 'side-empty', '空目录'));
    } catch (e) {
      const retry = fileElement('button', 'tree-row', '读取失败，点击重试：' + e.message);
      retry.onclick = () => loadTree(path, container);
      container.replaceChildren(retry);
    }
  }
  function hideFileViewer() {
    $('#fileViewer').hidden = true;
    $('.center').hidden = false;
    activeFile = '';
    fileEditing = false;
    highlightFile();
  }
  function renderCode(text) {
    const pre = $('#fileCode'); pre.textContent = '';
    const re = /(\/\/[^\n]*|#[^\n]*|\/\*[\s\S]*?\*\/|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`(?:[^`\\]|\\.)*`|\b(?:fn|let|mut|pub|struct|enum|impl|trait|use|mod|return|if|else|match|for|while|loop|async|await|const|function|var|class|import|from|export|def|true|false|null)\b|\b\d+(?:\.\d+)?\b)/g;
    let last = 0, m;
    while ((m = re.exec(text))) {
      if (m.index > last) pre.appendChild(document.createTextNode(text.slice(last, m.index)));
      const span = document.createElement('span');
      const t = m[0];
      span.className = t.startsWith('//') || t.startsWith('#') || t.startsWith('/*') ? 'tok-comment'
        : /^["'`]/.test(t) ? 'tok-string'
        : /^\d/.test(t) ? 'tok-number' : 'tok-keyword';
      span.textContent = t;
      pre.appendChild(span);
      last = re.lastIndex;
    }
    if (last < text.length) pre.appendChild(document.createTextNode(text.slice(last)));
  }
  function renderMinimap(text) {
    const map = $('#fileMinimap'); if (!map) return;
    map.textContent = '';
    const lines = text.split(/\r\n?|\n/);
    const max = Math.max(1, ...lines.slice(0, 4000).map(l => l.length));
    lines.slice(0, 4000).forEach((line) => {
      const bar = document.createElement('i');
      bar.style.width = Math.max(2, Math.round(line.length / max * 100)) + '%';
      bar.className = /^\s*(\/\/|#)/.test(line) ? 'comment' : '';
      map.appendChild(bar);
    });
    map.onclick = (e) => {
      const r = map.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (e.clientY - r.top) / Math.max(1, r.height)));
      const src = $('#fileSource');
      src.scrollTop = ratio * Math.max(0, src.scrollHeight - src.clientHeight);
    };
  }
  function renderFile() {
    const tab = fileTabs.get(activeFile);
    if (!tab) return hideFileViewer();
    const tabs = $('#fileTabs');
    tabs.replaceChildren();
    for (const path of fileTabs.keys()) {
      const group = fileElement('div', 'file-tab', '');
      const select = fileElement('button', 'file-tab-name', basename(path));
      select.title = path;
      select.setAttribute('aria-pressed', String(path === activeFile));
      select.onclick = () => { activeFile = path; fileEditing = false; renderFile(); };
      const close = fileElement('button', 'file-tab-close', '×');
      close.setAttribute('aria-label', '关闭 ' + path);
      close.onclick = () => {
        fileTabs.delete(path);
        if (activeFile === path) activeFile = Array.from(fileTabs.keys()).pop() || '';
        fileEditing = false;
        renderFile();
      };
      group.classList.toggle('active', path === activeFile);
      group.append(select, close);
      tabs.append(group);
    }
    const current = $('.file-tab.active', tabs);
    if (current && (current.offsetLeft < tabs.scrollLeft || current.offsetLeft + current.offsetWidth > tabs.scrollLeft + tabs.clientWidth)) tabs.scrollLeft = current.offsetLeft;
    $('#fileCrumbs').textContent = activeFile.split('/').join('  ›  ');
    $('#fileCrumbs').title = activeFile;
    $('#fileInfo').textContent = tab.info;
    $('#fileMode').textContent = fileEditing ? ('编辑中' + (tab.dirty ? ' · 未保存' : '')) : '只读';
    $('#fileSource').hidden = fileEditing;
    $('#fileEditor').hidden = !fileEditing;
    $('#fileEditBtn').hidden = fileEditing;
    $('#fileSaveBtn').hidden = !fileEditing;
    $('#fileCancelBtn').hidden = !fileEditing;
    if (fileEditing) {
      $('#fileEditor').value = tab.text;
      $('#fileSaveBtn').disabled = !tab.dirty;
    } else {
      $('#fileCode').textContent = tab.text;
      $('#fileLines').textContent = tab.lines;
      renderCode(tab.text);
      renderMinimap(tab.text);
      $('#fileSource').scrollTop = 0;
    }
    highlightFile();
  }
  function runFind(next) {
    const input = $('#fileFindInput');
    const query = (input && input.value || '').trim().toLowerCase();
    if (!query) { findHits = []; $('#fileFindInfo').textContent = ''; return; }
    const text = $('#fileEditor').hidden ? $('#fileCode').textContent : $('#fileEditor').value;
    const lower = text.toLowerCase();
    findHits = [];
    let at = 0;
    while (findHits.length < 2000) {
      at = lower.indexOf(query, at);
      if (at < 0) break;
      findHits.push(at);
      at += Math.max(1, query.length);
    }
    if (!findHits.length) { $('#fileFindInfo').textContent = '0 处'; return; }
    if (next) findIndex = (findIndex + 1) % findHits.length;
    if (!next) findIndex = Math.min(findIndex, findHits.length - 1);
    const hit = findHits[findIndex];
    const line = text.slice(0, hit).split(/\r\n?|\n/).length - 1;
    const lh = parseFloat(getComputedStyle($('#fileCode')).lineHeight) || 22;
    $('#fileSource').scrollTop = Math.max(0, line * lh - 60);
    $('#fileFindInfo').textContent = (findIndex + 1) + ' / ' + findHits.length + ' 行 ' + (line + 1);
  }
  function openFind() {
    $('#fileFindBar').hidden = false;
    const input = $('#fileFindInput');
    if (input) { input.focus(); input.select(); }
  }
  async function openFile(path) {
    const tab = {text:'', lines:'', info:'读取中…', dirty:false};
    fileTabs.set(path, tab);
    activeFile = path;
    fileEditing = false;
    $('.center').hidden = true;
    $('#fileViewer').hidden = false;
    renderFile();
    if (window.innerWidth <= 780) $('#fileViewer').scrollIntoView({block:'start'});
    try {
      const d = await json('/api/file?path=' + encodeURIComponent(path));
      if (!d.ok) throw new Error(d.error || '无法读取文件');
      tab.text = d.text || '';
      tab.lines = tab.text.split(/\r\n?|\n/).map((_, i) => i + 1).join('\n');
      tab.info = (d.bytes || 0) + ' 字节' + (d.truncated ? ' · 已截断' : '');
    } catch (e) { tab.info = '读取失败：' + e.message; }
    if (activeFile === path && fileTabs.get(path) === tab) renderFile();
  }
  $('#fileViewerClose').onclick = hideFileViewer;
  $('#fileCopyPath').onclick = async () => {
    try { await navigator.clipboard.writeText(activeFile); toast('已复制相对路径'); }
    catch (e) { window.prompt('请复制相对路径', activeFile); }
  };
  const fileEditBtn = $('#fileEditBtn');
  if (fileEditBtn) fileEditBtn.onclick = () => {
    if (!fileTabs.has(activeFile)) return;
    fileEditing = true;
    renderFile();
    $('#fileEditor').focus();
  };
  const fileCancelBtn = $('#fileCancelBtn');
  if (fileCancelBtn) fileCancelBtn.onclick = () => { fileEditing = false; renderFile(); };
  const fileSaveBtn = $('#fileSaveBtn');
  if (fileSaveBtn) fileSaveBtn.onclick = async () => {
    const tab = fileTabs.get(activeFile); if (!tab) return;
    const content = $('#fileEditor').value;
    fileSaveBtn.disabled = true;
    try {
      const d = await json('/api/file', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({path: activeFile, content})});
      if (!d.ok) throw new Error(d.error || '保存失败');
      tab.text = content;
      tab.lines = content.split(/\r\n?|\n/).map((_, i) => i + 1).join('\n');
      tab.info = (d.bytes || content.length) + ' 字节';
      tab.dirty = false;
      fileEditing = false;
      renderFile();
      toast('文件已保存');
    } catch (e) { toast('保存失败：' + e.message); }
    finally { fileSaveBtn.disabled = false; }
  };
  const fileEditor = $('#fileEditor');
  if (fileEditor) fileEditor.addEventListener('input', () => {
    const tab = fileTabs.get(activeFile); if (!tab) return;
    tab.dirty = fileEditor.value !== tab.text;
    $('#fileMode').textContent = '编辑中' + (tab.dirty ? ' · 未保存' : '');
    $('#fileSaveBtn').disabled = !tab.dirty;
  });
  const fileFindBtn = $('#fileFindBtn');
  if (fileFindBtn) fileFindBtn.onclick = openFind;
  const fileFindClose = $('#fileFindClose');
  if (fileFindClose) fileFindClose.onclick = () => { $('#fileFindBar').hidden = true; };
  const fileFindInput = $('#fileFindInput');
  if (fileFindInput) fileFindInput.addEventListener('input', () => { findIndex = 0; runFind(false); });
  const fileFindNext = $('#fileFindNext');
  if (fileFindNext) fileFindNext.onclick = () => runFind(true);
  const fileFindPrev = $('#fileFindPrev');
  if (fileFindPrev) fileFindPrev.onclick = () => { if (findHits.length) { findIndex = (findIndex - 1 + findHits.length) % findHits.length; runFind(false); } };

  /* ---------- tasks ---------- */
  function renderTasks() {
    const box = $('#tasks'); if (!box) return;
    box.textContent = '';
    const query = String(state.sessionQuery || '').trim().toLowerCase();
    const filtered = state.sessions.filter((s) => !query || String(s.name || 'default').toLowerCase().includes(query));
    const visible = filtered.slice(0, state.sessionLimit);
    visible.forEach((s) => {
      const b = document.createElement('div');
      b.className = 'task-row' + (s.current ? ' active' : '');
      const dot = document.createElement('span'); dot.className = 'dot done';
      const wrap = document.createElement('div');
      const title = document.createElement('b'); title.textContent = s.name || 'default';
      const sub = document.createElement('small'); sub.textContent = (s.events || 0) + ' 个事件' + (s.current ? ' · 当前' : '');
      wrap.appendChild(title); wrap.appendChild(sub);
      const time = document.createElement('time'); time.textContent = s.current ? 'now' : '';
      b.appendChild(dot); b.appendChild(wrap); b.appendChild(time);
      if (!s.current && s.name !== 'default') {
        const arch = document.createElement('button');
        arch.type = 'button'; arch.className = 'task-archive';
        arch.textContent = '归档'; arch.title = '归档会话（保留日志文件）';
        arch.setAttribute('aria-label', '归档会话 ' + (s.name || ''));
        arch.addEventListener('click', (e) => { e.stopPropagation(); archiveSession(s.name); });
        b.appendChild(arch);
      }
      b.addEventListener('click', () => switchSession(s.name));
      box.appendChild(b);
    });
    if (!visible.length) {
      const e = document.createElement('div'); e.className = 'side-empty';
      e.textContent = query ? '没有匹配的会话' : '还没有任务';
      box.appendChild(e);
    } else if (filtered.length > visible.length) {
      const more = document.createElement('button');
      more.type = 'button'; more.className = 'btn ghost';
      more.textContent = '显示更多（' + visible.length + '/' + filtered.length + '）';
      more.style.cssText = 'width:100%;margin-top:6px';
      more.onclick = () => { state.sessionLimit += 20; renderTasks(); };
      box.appendChild(more);
    }
  }
  function archiveSession(name) {
    if (!name) return;
    openModal('归档会话', '归档后不再显示在列表，日志保留在 .ui/archive/。', '', false);
    const body = $('#modalBody');
    body.textContent = '';
    const text = document.createElement('p');
    text.style.cssText = 'margin:0;color:var(--ink);font-size:14px;line-height:1.65';
    text.textContent = '确认归档会话「' + name + '」？';
    const hint = document.createElement('p');
    hint.style.cssText = 'margin:8px 0 0;color:var(--muted);font-size:12px;line-height:1.55';
    hint.textContent = '不会删除审计日志；需要恢复时从 .ui/archive/sessions 移回。';
    body.appendChild(text); body.appendChild(hint);
    $('#modalFoot').innerHTML = '<span class="hint" id="archiveHint"></span>' +
      '<button class="btn" id="archiveCancel" type="button">取消</button>' +
      '<button class="btn primary" id="archiveConfirm" type="button">归档</button>';
    $('#archiveCancel').onclick = closeModal;
    $('#archiveConfirm').onclick = async () => {
      $('#archiveHint').textContent = '正在归档…';
      try {
        await json('/api/session/archive', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({name})});
        closeModal();
        state.sessions = state.sessions.filter((s) => s.name !== name);
        renderTasks();
        toast('会话已归档');
      } catch (e) { $('#archiveHint').textContent = '归档失败：' + e.message; }
    };
    $('#archiveConfirm').focus();
  }
  function createSession() {
    openModal('新建会话', '为新任务创建一个独立会话', '', false);
    const body = $('#modalBody');
    body.textContent = '';
    const label = document.createElement('label');
    label.style.cssText = 'display:block;font-size:12px;color:var(--muted);margin-bottom:6px';
    label.textContent = '会话名称';
    const input = document.createElement('input');
    input.type = 'text';
    input.id = 'newSessionName';
    input.maxLength = 64;
    input.placeholder = '例如：fix-readme';
    input.style.cssText = 'width:100%;box-sizing:border-box;padding:9px;border:1px solid var(--line);border-radius:6px;font:inherit;font-size:13px';
    const hint = document.createElement('p');
    hint.style.cssText = 'margin:9px 0 0;color:var(--muted);font-size:12px;line-height:1.55';
    hint.textContent = '只能包含字母、数字、-、_；最多 64 个字符。';
    body.appendChild(label); body.appendChild(input); body.appendChild(hint);
    $('#modalFoot').innerHTML = '<span class="hint" id="newSessionHint"></span>' +
      '<button class="btn" id="newSessionCancel" type="button">取消</button>' +
      '<button class="btn primary" id="newSessionCreate" type="button">创建</button>';
    const submit = async () => {
      const name = input.value.trim();
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(name)) {
        hint.textContent = '会话名只能包含字母、数字、-、_，且不能为空';
        input.focus();
        return;
      }
      $('#newSessionHint').textContent = '正在创建…';
      try {
        await json('/api/session/new', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({name})});
        if (!state.sessions.some((s) => s.name === name)) {
          state.sessions.push({name, events:0, current:false});
        }
        state.sessionLimit = Math.max(state.sessionLimit, state.sessions.length);
        renderTasks();
        await switchSession(name);
        closeModal();
        toast('已新建会话');
      } catch (e) { $('#newSessionHint').textContent = '新建失败：' + e.message; }
    };
    $('#newSessionCancel').onclick = closeModal;
    $('#newSessionCreate').onclick = submit;
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); submit(); } });
    input.focus();
  }
  async function switchSession(name) {
    try {
      await json('/api/session', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({name})});
      state.sessions.forEach((s) => { s.current = s.name === name; });
      resetSessionUi();
      renderTasks();
      showWelcome();
      if (es) es.close();
      connect();
    } catch (e) { toast('切换任务失败：' + e.message); }
  }

  /* ---------- messages ---------- */
  function showWelcome() {
    const w = $('#welcome'); if (w) w.hidden = false;
  }
  function hideWelcome() {
    const w = $('#welcome'); if (w) w.hidden = true;
  }
  function addMessage(role, text, meta) {
    hideWelcome();
    const box = $('#messages'); if (!box) return null;
    const msg = document.createElement('div'); msg.className = 'msg ' + (role === 'user' ? 'user' : 'agent');
    const ava = document.createElement('div'); ava.className = 'ava'; ava.textContent = role === 'user' ? '你' : 'AI';
    const body = document.createElement('div'); body.className = 'body';
    const name = document.createElement('div'); name.className = 'name';
    name.innerHTML = '<b>' + (role === 'user' ? '你' : 'Agent') + '</b>';
    if (meta) {
      const s = document.createElement('span'); s.style.color = 'var(--accent)'; s.textContent = meta; name.appendChild(s);
    }
    const p = document.createElement('p'); p.textContent = text || '';
    body.appendChild(name); body.appendChild(p);
    msg.appendChild(ava); msg.appendChild(body); box.appendChild(msg);
    state.messageCount++;
    scrollBottom();
    return msg;
  }
  function addSystem(text) {
    hideWelcome();
    const box = $('#messages'); if (!box) return;
    const msg = document.createElement('div'); msg.className = 'msg agent';
    const ava = document.createElement('div'); ava.className = 'ava'; ava.textContent = '·';
    const body = document.createElement('div'); body.className = 'body';
    const p = document.createElement('p'); p.style.color = 'var(--muted)'; p.style.fontSize = '12px'; p.textContent = text;
    body.appendChild(p); msg.appendChild(ava); msg.appendChild(body); box.appendChild(msg);
    scrollBottom();
  }
  function addTool(name, detail) {
    hideWelcome();
    const box = $('#messages'); if (!box) return;
    const msg = document.createElement('div'); msg.className = 'msg agent';
    const body = document.createElement('div'); body.className = 'body';
    const line = document.createElement('div'); line.className = 'step-line';
    const ico = document.createElement('span'); ico.className = 'sico'; ico.textContent = '›';
    line.appendChild(ico); line.appendChild(document.createTextNode(' ' + name + (detail ? ' · ' + detail : '')));
    body.appendChild(line); msg.appendChild(body); box.appendChild(msg);
    scrollBottom();
  }
  function addApproval(ev) {
    const box = $('#messages'); if (!box) return;
    const card = document.createElement('div');
    card.className = 'msg agent approval-card';
    card.dataset.approvalId = ev.approvalId || '';
    const body = document.createElement('div'); body.className = 'body';
    const h = document.createElement('p'); h.innerHTML = '<b>需要你的批准</b>';
    const d = document.createElement('p'); d.style.color = 'var(--muted)'; d.style.fontSize = '12px';
    d.textContent = (ev.tool || 'tool') + (ev.reason ? ' · ' + ev.reason : '') + (ev.args ? '\n' + ev.args : '');
    const row = document.createElement('div'); row.style.display = 'flex'; row.style.gap = '6px'; row.style.marginTop = '8px';
    [['允许', 'once'], ['本次会话允许', 'always'], ['拒绝', 'deny']].forEach(([label, verdict]) => {
      const b = document.createElement('button'); b.className = 'btn'; b.textContent = label;
      b.addEventListener('click', () => answerApproval(ev, verdict, card));
      row.appendChild(b);
    });
    body.appendChild(h); body.appendChild(d); body.appendChild(row); card.appendChild(body); box.appendChild(card);
    scrollBottom();
  }
  async function answerApproval(ev, verdict, card) {
    try {
      const out = await json('/api/approve', {
        method: 'POST', headers: {'content-type':'application/json'},
        body: JSON.stringify({verdict, approvalId: ev.approvalId, callId: ev.callId})
      });
      if (out && out.ok === false) { toast(out.reason || '审批状态已变化'); return; }
      card.remove();
      toast('已' + (verdict === 'deny' ? '拒绝' : '允许') + '该操作');
    } catch (e) { toast('审批失败：' + e.message); }
  }
  function scrollBottom() {
    const c = $('#chat'); if (c) c.scrollTop = c.scrollHeight;
  }

  /* ---------- metrics / review ---------- */
  function setBusy(busy) {
    state.busy = busy;
    updateChain();
    $('#stopBtn').disabled = !busy;
    const dot = $('#runDot'), txt = $('#runText');
    if (busy) { state.failed = false; hideFailure(); setUuMood('thinking'); }
    else if (state.failed) setUuMood('error');
    else setUuMood('idle');
    if (!busy && state.failed) {
      dot.className = 'dot red';
      txt.textContent = '失败';
    } else {
      dot.className = 'dot ' + (busy ? 'running' : 'done');
      txt.textContent = busy ? '正在执行' : '空闲';
    }
  }
  function markCancelled() {
    state.failed = false; state.lastError = ''; state.busy = false;
    hideFailure();
    const dot = $('#runDot'), txt = $('#runText');
    if (dot) dot.className = 'dot cancelled';
    if (txt) txt.textContent = '已取消';
    setUuMood('idle');
    updateChain();
  }
  function showFailure(message) {
    state.failed = true;
    // 任务已经结束；否则 updateChain 会继续用 state.busy 把链状态显示成 LIVE。
    state.busy = false;
    updateChain();
    setUuMood('error');
    state.lastError = message || '任务没有完成';
    const dot = $('#runDot'), txt = $('#runText');
    if (dot) dot.className = 'dot red';
    if (txt) txt.textContent = '失败';
    const banner = $('#failureBanner'), text = $('#failureText');
    if (banner) banner.hidden = false;
    if (text) text.textContent = state.lastError;
    const retry = $('#retryBtn'); if (retry) retry.hidden = !state.lastTask;
    const stop = $('#stopBtn'); if (stop) stop.disabled = true;
  }
  function hideFailure() {
    state.failed = false; state.lastError = '';
    const banner = $('#failureBanner'); if (banner) banner.hidden = true;
  }
  function resetSessionUi() {
    const messages = $('#messages'); if (messages) messages.textContent = '';
    state.seq = 0; state.messageCount = 0; state.eventLog = [];
    state.runview = null; state.checkpoint = ''; state.changes = null;
    state.failed = false; state.lastError = ''; state.tokens = 0;
    state.busy = false; state.lastTask = '';
    forgetTask();
    hideFailure();
    setBusy(false);
    updateBudget();
    taskTreeCollapsed.clear();
    const metrics = ['#mFiles', '#mAdd', '#mDel', '#mEvents'];
    metrics.forEach((sel) => { const el = $(sel); if (el) el.textContent = '0'; });
    const review = $('#reviewBtn'); if (review) review.disabled = true;
    renderTaskTree();
    updateChain();
  }
  function refreshTreeSoon() {
    if (treeRefreshTimer) return;
    treeRefreshTimer = setTimeout(() => {
      treeRefreshTimer = null;
      loadTree('');
    }, 120);
  }
  function countPatch(patch) {
    let add = 0, del = 0;
    String(patch || '').split('\n').forEach((l) => {
      if (l.startsWith('+') && !l.startsWith('+++')) add++;
      if (l.startsWith('-') && !l.startsWith('---')) del++;
    });
    return [add, del];
  }
  async function refreshRun() {
    try {
      const [st, cps, rv] = await Promise.all([json('/api/state'), json('/api/checkpoints'), json('/api/runview')]);
      state.runview = rv;
      if (Number(st.maxTokens) > 0) {
        state.budget = Number(st.maxTokens);
        const mt = $('#maxTokens'); if (mt) mt.value = state.budget;
        updateBudget();
      }
      state.busy = !!st.busy;
      updateChain();
      $('#stopBtn').disabled = !st.busy;
      const cks = Array.isArray(cps) ? cps : [];
      state.checkpoint = st.checkpoint || '';
      $('#reviewBtn').disabled = !state.checkpoint;
      if (!st.busy && rv && rv.status === 'cancelled') markCancelled();
      const auditSub = $('#auditSub');
      if (auditSub) auditSub.textContent = st.busy ? '任务执行中' : state.checkpoint ? '本次修改已记录' : '等待任务开始';
      if (!st.busy && state.checkpoint && !(rv && rv.steps)) updateFlow({type:'turn'});
      if (rv && rv.steps) renderRunView(rv);
      else renderTaskTree();
      if (state.checkpoint && cks.length) {
        const diff = await json('/api/diff?checkpoint=' + encodeURIComponent(state.checkpoint));
        state.changes = diff;
        let add = 0, del = 0;
        (diff.changes || []).forEach((c) => {
          const n = countPatch(c.patch); add += n[0]; del += n[1];
        });
        const changed = (diff.changes || []).length;
        $('#mFiles').textContent = changed;
        $('#mAdd').textContent = '+' + add;
        $('#mDel').textContent = '−' + del;
        $('#reviewBtn').disabled = changed === 0;
      } else {
        state.changes = null;
        $('#mFiles').textContent = '0';
        $('#mAdd').textContent = '+0';
        $('#mDel').textContent = '−0';
        $('#reviewBtn').disabled = true;
      }
    } catch (e) {}
  }

  function openReview() {
    const diff = state.changes;
    if (!state.checkpoint || !diff) { toast('还没有可审阅的修改'); return; }
    const changes = diff.changes || [];
    const body = $('#modalBody'); body.textContent = '';
    if (!changes.length) {
      openModal('审阅修改', '工作区与 checkpoint 一致', '没有需要处理的修改。');
      return;
    }
    function lineEl(line) {
      const s = document.createElement('span');
      s.className = line.startsWith('+') ? 'a' : line.startsWith('-') ? 'd' : '';
      s.textContent = line;
      return s;
    }
    changes.forEach((c) => {
      const card = document.createElement('div'); card.className = 'review-file';
      const head = document.createElement('div'); head.className = 'review-file-head';
      const cb = document.createElement('input'); cb.type = 'checkbox'; cb.checked = true; cb.className = 'file-check';
      const path = document.createElement('span'); path.className = 'path'; path.textContent = c.path;
      const [a, d] = countPatch(c.patch);
      const add = document.createElement('span'); add.className = 'add'; add.textContent = '+' + a;
      const del = document.createElement('span'); del.className = 'del'; del.textContent = '−' + d;
      head.appendChild(cb); head.appendChild(path); head.appendChild(add); head.appendChild(del);
      const rewind = document.createElement('button');
      rewind.type = 'button'; rewind.className = 'file-revert'; rewind.textContent = '回退';
      rewind.title = '把整个文件回退到 checkpoint';
      rewind.addEventListener('click', async () => {
        if (!confirm('把 ' + c.path + ' 整个文件回退到 checkpoint？')) return;
        try {
          await json('/api/revert', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({checkpoint: state.checkpoint, path: c.path, confirm: true})});
          toast('已回退 ' + c.path);
          await refreshRun();
          await loadTree('');
          if (state.changes && (state.changes.changes || []).length) openReview();
          else closeModal();
        } catch (e) { toast('回退失败：' + e.message); }
      });
      head.appendChild(rewind);
      card.appendChild(head);
      const hunkBoxes = [];
      const hunks = c.hunks || [];
      if (hunks.length) {
        hunks.forEach((h) => {
          const wrap = document.createElement('div'); wrap.className = 'review-hunk';
          const label = document.createElement('label');
          const hb = document.createElement('input'); hb.type = 'checkbox'; hb.checked = true; hb.dataset.hunk = h.id;
          hunkBoxes.push(hb);
          const tag = document.createElement('span'); tag.textContent = ' ' + h.id;
          label.appendChild(hb); label.appendChild(tag);
          const pre = document.createElement('pre'); pre.className = 'hunk-lines';
          (h.lines || []).forEach((line) => pre.appendChild(lineEl(line)));
          wrap.appendChild(label); wrap.appendChild(pre); card.appendChild(wrap);
        });
      } else {
        const pre = document.createElement('pre'); pre.className = 'hunk-lines'; pre.textContent = c.patch || '';
        card.appendChild(pre);
        cb.dataset.file = c.path;
      }
      cb.addEventListener('change', () => { hunkBoxes.forEach((h) => { h.checked = cb.checked; }); updateHint(); });
      card.querySelectorAll('input[data-hunk]').forEach((h) => h.addEventListener('change', () => {
        cb.checked = hunkBoxes.every((x) => x.checked);
        updateHint();
      }));
      body.appendChild(card);
    });
    function selected() {
      const out = [];
      body.querySelectorAll('input[data-hunk]:checked').forEach((h) => out.push(h.dataset.hunk));
      body.querySelectorAll('input[data-file]:checked').forEach((f) => out.push(f.dataset.file));
      return out;
    }
    function updateHint() {
      const n = selected().length;
      const hint = $('#reviewHint');
      if (hint) hint.textContent = n ? n + ' 项将被接受；其余会回退到 checkpoint。' : '没有任何项被接受；提交会撤销全部修改。';
      const btn = $('#mAccept');
      if (btn) btn.disabled = !n;
    }
    $('#modalTitle').textContent = '审阅修改';
    $('#modalSub').textContent = changes.length + ' 个文件 · 逐项决定是否保留';
    $('#modalFoot').innerHTML = '<span class="hint" id="reviewHint"></span>' +
      '<button class="btn" id="mReject">撤销全部</button>' +
      '<button class="btn primary" id="mAccept">接受所选</button>';
    const overlay = $('#overlay'); overlay.hidden = false; $('#closeModal').focus();
    updateHint();
    const acceptBtn = $('#mAccept'), rejectBtn = $('#mReject');
    if (acceptBtn) acceptBtn.onclick = async () => {
      try {
        await json('/api/review', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({checkpoint: state.checkpoint, accepted: selected(), confirm: true})});
        closeModal(); toast('已应用所选修改'); await refreshRun(); await loadTree('');
      } catch (e) { toast('应用失败：' + e.message); }
    };
    if (rejectBtn) rejectBtn.onclick = async () => {
      try {
        await json('/api/review', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({checkpoint: state.checkpoint, accepted: [], confirm: true})});
        closeModal(); toast('已撤销本轮修改'); await refreshRun(); await loadTree('');
      } catch (e) { toast('撤销失败：' + e.message); }
    };
  }
  function openProjectPicker() {
    openModal('选择工作区', '其他工作区会在当前窗口整页切换（独立服务，不保留当前任务状态）', '', false);
    const current = (state.meta && state.meta.workspace) || '';
    const key = 'ui-recent-workspaces';
    function recentPaths() {
      try {
        const paths = JSON.parse(localStorage.getItem(key) || '[]');
        return Array.isArray(paths) ? [...new Set(paths.filter(p => typeof p === 'string' && p.trim()))].slice(0, 8) : [];
      } catch (_) { return []; }
    }
    const body = $('#modalBody');
    body.innerHTML = '<div class="workspace-picker"><b>当前工作区</b><div id="projectCurrent"></div>' +
      '<b>最近打开的工作区</b><div id="projectRecent"></div>' +
      '<label for="projectPathInput">打开其他工作区</label><input type="text" id="projectPathInput" autocomplete="off"></div>';
    const input = $('#projectPathInput');
    input.placeholder = '/path/to/project 或 C:\\path\\to\\project';
    $('#modalFoot').innerHTML = '<span class="hint" id="projectPickerHint" role="status"></span>' +
      '<button class="btn" id="projectCancel">取消</button>' +
      '<button class="btn" id="projectOpen">打开</button>';
    const hint = $('#projectPickerHint'), submit = $('#projectOpen');
    const open = async (path) => {
      if (submit.disabled) return;
      path = path.trim();
      if (!path) { hint.textContent = '请输入工作区路径'; input.focus(); return; }
      if (path === current) { closeModal(); return; }
      submit.disabled = true;
      hint.textContent = '正在启动…';
      try {
        const d = await json('/api/project/open', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({path})});
        if (!d || d.ok === false || !d.url) throw new Error((d && (d.error || d.reason)) || '服务未返回工作区地址');
        const url = new URL(d.url);
        if (!['http:', 'https:'].includes(url.protocol)) throw new Error('工作区地址无效');
        try { localStorage.setItem(key, JSON.stringify([path, ...recentPaths().filter(p => p !== path)].slice(0, 8))); }
        catch (_) { toast('无法保存最近工作区'); }
        window.location.href = url.href;
      } catch (e) {
        hint.textContent = '打开失败：' + e.message;
        submit.disabled = false;
      }
    };
    function addPath(container, path) {
      const button = document.createElement('button');
      button.type = 'button'; button.className = 'workspace-choice';
      button.textContent = path; button.title = path;
      button.onclick = () => open(path);
      container.appendChild(button);
    }
    if (current) addPath($('#projectCurrent'), current);
    else $('#projectCurrent').textContent = '尚未读取到当前工作区';
    const recent = recentPaths().filter(p => p !== current);
    if (!recent.length) $('#projectRecent').textContent = '暂无最近打开的工作区';
    recent.forEach(path => addPath($('#projectRecent'), path));
    $('#projectCancel').onclick = closeModal;
    submit.onclick = () => open(input.value);
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); open(input.value); } });
    input.focus();
  }
  async function openRecord() {
    await refreshRun();
    const wb = $('#workbench'), rv = $('#recordView');
    if (!rv) return;
    wb.hidden = true; rv.hidden = false;
    const nr = $('#navRecord'), nw = $('#navWorkbench');
    if (nr) nr.classList.add('active');
    if (nw) nw.classList.remove('active');
    renderRecord();
    rv.scrollTop = 0;
  }
  function closeRecord() {
    const wb = $('#workbench'), rv = $('#recordView');
    if (!wb || !rv) return;
    rv.hidden = true; wb.hidden = false;
    const nr = $('#navRecord'), nw = $('#navWorkbench');
    if (nr) nr.classList.remove('active');
    if (nw) nw.classList.add('active');
  }
  function eventSummary(ev) {
    if (ev.type === 'user') return ev.text || '';
    if (ev.type === 'assistant') return ev.text || '';
    if (ev.type === 'tool') return (ev.name || 'tool') + (ev.detail ? ' · ' + ev.detail : '');
    if (ev.type === 'turn') return 'turn 结束：' + (ev.reason || 'done');
    if (ev.type === 'approval') return '等待批准：' + (ev.tool || '');
    if (ev.type === 'error') return ev.message || '错误';
    return '';
  }
  function renderRecord() {
    const changes = (state.changes && state.changes.changes) || [];
    let add = 0, del = 0;
    changes.forEach((c) => { const n = countPatch(c.patch); add += n[0]; del += n[1]; });
    const doneSteps = $$('.flow-node.done').length + ($$('.flow-node.active').length ? 1 : 0);
    $('#recordState').textContent = state.busy ? '运行中' : '当前任务';
    $('#recordFiles').textContent = changes.length || '—';
    $('#recordLines').textContent = changes.length ? '+' + add + ' −' + del : '—';
    $('#recordSteps').textContent = doneSteps ? doneSteps + ' / 5' : '—';
    $('#recordEventsCount').textContent = state.eventLog.length;
    $('#recordCheckpoint').textContent = state.checkpoint || '—';
    $('#recordRunId').textContent = state.checkpoint ? 'RUN ' + state.checkpoint.slice(-10) : '';
    $('#recordChain').textContent = state.chainOk ? '已验证' : '待首次校验';
    $('#recordChainDesc').textContent = state.chainOk
      ? '事件序号连续，没有未完成的 turn。'
      : '执行后由服务端校验 hash chain；当前尚未读取到校验结果。';
    const box = $('#recordEvents'); box.textContent = '';
    const rows = state.eventLog.slice(-80);
    if (!rows.length) {
      const empty = document.createElement('div'); empty.className = 'record-event';
      const w = document.createElement('div'); w.className = 'what'; w.textContent = '还没有执行事件。';
      empty.appendChild(w); box.appendChild(empty); return;
    }
    const labels = {
      user:'你', assistant:'Agent', tool:'工具', turn:'结束', approval:'审批',
      approved:'批准', error:'错误', snapshot:'上下文', budget:'预算', review:'审阅'
    };
    rows.forEach((ev) => {
      const row = document.createElement('div'); row.className = 'record-event';
      const t = document.createElement('span'); t.className = 't'; t.textContent = fmtTime(ev.ts);
      const k = document.createElement('span'); k.className = 'kind'; k.textContent = labels[ev.type] || ev.type;
      const what = document.createElement('div'); what.className = 'what';
      const main = document.createElement('span'); main.style.color = 'var(--ink)';
      const summary = eventSummary(ev);
      main.textContent = summary.length > 180 ? summary.slice(0, 180) + '…' : (summary || ev.type);
      what.appendChild(main);
      if (ev.type === 'assistant' && (ev.text || '').length > 180) {
        const more = document.createElement('span'); more.textContent = ev.text; what.appendChild(more);
      }
      row.appendChild(t); row.appendChild(k); row.appendChild(what); box.appendChild(row);
    });
  }
  function openAudit() {
    const body = $('#modalBody'); body.textContent = '';
    const head = document.createElement('div');
    head.style.cssText = 'border:1px solid var(--line);border-radius:9px;padding:10px;margin-bottom:8px;color:var(--muted);font-size:12px';
    head.textContent = '当前会话 ' + state.eventLog.length + ' 个事件。完整哈希链与导出在旧高级界面/记录页中保留。';
    body.appendChild(head);
    state.eventLog.slice(-30).reverse().forEach((ev) => {
      const row = document.createElement('div'); row.className = 'audit-row';
      const t = document.createElement('span'); t.className = 't'; t.textContent = fmtTime(ev.ts);
      const w = document.createElement('div'); w.className = 'what'; w.textContent = ev.type;
      const s = document.createElement('span'); s.textContent = ev.text || '';
      w.appendChild(s); row.appendChild(t); row.appendChild(w); body.appendChild(row);
    });
    $('#modalTitle').textContent = '执行记录';
    $('#modalSub').textContent = '最近事件 · 完整记录在高级界面';
    $('#modalFoot').innerHTML = '<span class="hint">记录页和导出能力在下一阶段接入。</span>';
    $('#overlay').hidden = false;
  }
  function openModal(title, sub, body, isCode) {
    $('#modalTitle').textContent = title; $('#modalSub').textContent = sub || '';
    const b = $('#modalBody'); b.textContent = '';
    if (isCode) {
      const pre = document.createElement('pre'); pre.style.cssText = 'white-space:pre-wrap;word-break:break-word;font:12px/1.55 ui-monospace,monospace;margin:0'; pre.textContent = body;
      b.appendChild(pre);
    } else if (typeof body === 'string') {
      const p = document.createElement('p'); p.style.cssText = 'color:var(--muted);font-size:13px;margin:0'; p.textContent = body; b.appendChild(p);
    }
    $('#modalFoot').innerHTML = '<span class="hint"></span><button class="btn" id="mClose">关闭</button>';
    const c = $('#mClose'); if (c) c.onclick = closeModal;
    $('#overlay').hidden = false; $('#closeModal').focus();
  }
  function closeModal() { $('#overlay').hidden = true; }

  /* ---------- SSE ---------- */
  function connect() {
    if (es) es.close();
    es = new EventSource('/api/events?since=' + state.seq);
    es.onmessage = (e) => {
      let ev; try { ev = JSON.parse(e.data); } catch (_) { return; }
      if (typeof ev.seq === 'number') state.seq = ev.seq;
      state.eventLog.push(ev);
      handle(ev);
    };
    es.onerror = () => {
      if (reconnectTimer) return;
      reconnectTimer = setTimeout(() => { reconnectTimer = null; connect(); }, 1500);
    };
  }
  function handle(ev) {
    switch (ev.type) {
      case 'session':
        if (ev.model && !state.hasProviders) { const o = $('#modelSel option'); if (o) o.textContent = ev.model === 'external' ? '外部模型' : ev.model; }
        break;
      case 'user':
        addMessage('user', ev.text); break;
      case 'assistant':
        addMessage('agent', ev.text, (state.ready && state.ready.model) || '模型'); break;
      case 'tool':
        addTool(ev.name || 'tool', ev.detail || '');
        if (ev.ok !== false && /^(fs_write|fs_edit|fs_append|patch|fs_mv)$/.test(ev.name || '')) {
          refreshTreeSoon();
          refreshRun();
        }
        break;
      case 'approval':
        setUuMood('waiting');
        addApproval(ev); break;
      case 'approved':
        ['[data-approval-id="' + ev.approvalId + '"]'].forEach((sel) => { const n = $(sel); if (n) n.remove(); });
        break;
      case 'error':
        addSystem('错误：' + (ev.message || '未知'));
        showFailure(ev.message || '任务执行出错');
        break;
      case 'budget':
        state.tokens = Number(ev.tokens) || state.tokens;
        updateBudget();
        break;
      case 'turn': {
        const reason = ev.reason || 'done';
        const stopped = reason === 'cancelled' || reason === 'cancel' || reason === 'cancelled-by-user';
        setBusy(false);
        if (stopped) {
          markCancelled();
        } else if (reason === 'done') {
          hideFailure();
          setUuMood('happy');
        } else {
          showFailure('结束原因：' + reason);
        }
        refreshRun();
        break;
      }
      case 'task-started':
        setBusy(true); break;
      case 'task-cancelled':
        setBusy(false); markCancelled(); break;
      case 'cancel-requested':
        break;
      case 'journal':
        if (ev.kind === 'write/required') {
          const stage = ev.payload && ev.payload.stage;
          if (stage === 'prompted') {
            addSystem('本轮勾选了“必须写入”，但还没有成功修改文件；已自动追加一次写入要求。');
          } else if (stage === 'unmet') {
            addSystem('本轮没有完成写入，已按“必须写入”结束。');
          }
        } else if (ev.kind === 'tool/loop') {
          const p = ev.payload || {};
          const action = p.action === 'search-skipped' ? '相同搜索查询' : '相同工具调用';
          addSystem('已跳过重复调用：' + action + ' ' + (p.tool || '') + ' ×' + (p.count || ''));
        }
        break;
      case 'events-dropped':
        addSystem('事件窗口已向前移动，部分日志未显示。'); break;
      case 'session-switched':
        if (ev.session) state.sessions.forEach((s) => { s.current = s.name === ev.session; });
        resetSessionUi();
        renderTasks();
        showWelcome();
        break;
      default:
        break;
    }
    updateFlow(ev);
    if (ev.type === 'session-switched' || ev.type === 'user') {
      taskTreeCollapsed.clear();
      state.runview = null;
      refreshRun();
    }
    renderTaskTree();
    $('#mEvents').textContent = state.eventLog.length;
    updateChain();
    scrollBottom();
  }
  const taskTreeCollapsed = new Set();
  function renderTaskTree() {
    const host = $('#taskTree'); if (!host) return;
    const rv = state.runview || {};
    const steps = Array.isArray(rv.steps) ? rv.steps : [];
    const log = state.eventLog;
    let start = log.length;
    while (start && !['user', 'session-switched'].includes(log[start - 1].type)) start--;
    const boundary = start ? log[start - 1] : null;
    const task = boundary && boundary.type === 'user' ? boundary.text : rv.task;
    const groups = new Map(steps.map(s => [s.id, []]));
    const stepPhase = new Map();
    const loose = [];
    let pending = [];
    let terminal = '';
    for (let i = start; i < log.length; i++) {
      const ev = log[i];
      if (ev.type === 'run/step' || (ev.type === 'journal' && ev.kind === 'run/step')) {
        const p = ev.payload || ev;
        pending = [];
        if (p.step != null) stepPhase.set(Number(p.step), p.phase);
        const tools = Array.isArray(p.tools) ? p.tools : [];
        const known = groups.has(p.phase) && steps.filter(s => s.id === p.phase).length === 1;
        const valid = p.toolCount == null || p.toolCount === tools.length;
        const target = known && valid ? groups.get(p.phase) : loose;
        tools.forEach(name => {
          if (typeof name !== 'string' || !name) return;
          const item = {name, status:'pending', detail:''};
          target.push(item);
          pending.push(item);
        });
      } else if (ev.type === 'tool') {
        const matches = pending.filter(item => item.name === ev.name);
        let item;
        if (matches.length) {
          item = matches[0];
          pending.splice(pending.indexOf(item), 1);
        } else {
          const phase = ev.step != null ? stepPhase.get(Number(ev.step)) : '';
          item = {name:ev.name || 'tool', step: ev.step};
          (phase && groups.has(phase) ? groups.get(phase) : loose).push(item);
        }
        const cancelledTool = ev.ok === false && /cancel|取消/i.test(ev.detail || '');
        item.status = cancelledTool ? 'cancelled' : ev.ok === false ? 'failed' : ev.ok === true ? 'done' : 'pending';
        item.detail = ev.detail || '';
      } else if (['events-dropped', 'turn', 'error', 'task-cancelled'].includes(ev.type)) {
        pending = [];
        if (ev.type === 'error') terminal = 'failed';
        if (ev.type === 'task-cancelled') terminal = 'cancelled';
        if (ev.type === 'turn') terminal = !ev.reason || ev.reason === 'done' ? 'done' : /^cancel/.test(ev.reason) ? 'cancelled' : 'failed';
      }
    }
    if (state.busy && !terminal && pending.length) pending[0].status = 'active';
    host.textContent = '';
    const hasTools = loose.length || Array.from(groups.values()).some(items => items.length);
    if (!hasTools && (!steps.length || (rv.status === 'idle' && (!task || task === '新任务') && !(boundary && boundary.type === 'user')))) {
      const empty = document.createElement('div');
      empty.className = 'task-tree-empty';
      empty.textContent = '还没有可显示的任务步骤';
      host.appendChild(empty); return;
    }
    function statusOf(value) {
      if (['failed', 'error'].includes(value)) return 'failed';
      if (['done', 'completed', 'success'].includes(value)) return 'done';
      if (['running', 'active'].includes(value)) return 'active';
      if (['cancelled', 'cancel', 'cancelled-by-user'].includes(value)) return 'cancelled';
      return 'pending';
    }
    function node(parent, key, label, status, detail, expandable) {
      const row = document.createElement('div'); row.className = 'task-tree-row ' + status;
      const children = document.createElement('div'); children.className = 'task-tree-children';
      const toggle = document.createElement(expandable ? 'button' : 'span');
      toggle.className = 'task-tree-toggle';
      if (expandable) {
        toggle.type = 'button';
        const sync = () => {
          children.hidden = taskTreeCollapsed.has(key);
          toggle.textContent = children.hidden ? '▸' : '▾';
          toggle.setAttribute('aria-expanded', String(!children.hidden));
          toggle.setAttribute('aria-label', (children.hidden ? '展开' : '折叠') + label);
        };
        toggle.onclick = () => {
          if (taskTreeCollapsed.has(key)) taskTreeCollapsed.delete(key);
          else taskTreeCollapsed.add(key);
          sync();
        };
        sync();
      }
      const button = document.createElement('button'); button.type = 'button';
      button.className = 'task-tree-node'; button.title = detail || label;
      const text = document.createElement('span'); text.textContent = label;
      const badge = document.createElement('small');
      badge.textContent = {pending:'等待', active:'进行中', done:'完成', failed:'失败', cancelled:'已取消'}[status];
      button.append(text, badge); button.onclick = openRecord;
      row.append(toggle, button); parent.appendChild(row);
      if (expandable) parent.appendChild(children);
      return children;
    }
    const rootStatus = terminal || statusOf(state.busy && rv.status !== 'waiting_approval' ? 'running' : rv.status);
    const root = node(host, 'root', task || '当前会话', rootStatus, task, true);
    function branch(key, label, status, detail, items) {
      const group = node(root, key, label, status, detail, items.length > 0);
      items.forEach(item => node(group, '', item.name, item.status, item.detail, false));
    }
    steps.forEach(s => {
      const status = s.status === 'paused' && rootStatus === 'failed' ? 'failed'
        : s.status === 'paused' && rootStatus === 'cancelled' ? 'cancelled'
        : statusOf(s.status);
      branch('step:' + s.id, s.label || s.id, status, s.detail, groups.get(s.id));
    });
    if (loose.length) {
      const status = ['failed', 'active', 'pending', 'done'].find(value => loose.some(item => item.status === value));
      branch('loose', '未归属', status, '', loose);
    }
  }
  function renderRunView(rv) {
    renderTaskTree();
    const mSteps = $('#mSteps');
    if (mSteps && rv && Array.isArray(rv.steps)) mSteps.textContent = rv.steps.filter((s) => s.status === 'done').length;
    const flow = $('#flow'); if (!flow || !rv || !rv.steps) return;
    const icons = {understand:'✓', plan:'✓', edit:'✎', verify:'✓', review:'▤'};
    flow.textContent = '';
    rv.steps.forEach((s, i) => {
      const status = s.status === 'paused' ? (rv.status === 'cancelled' ? 'cancelled' : 'active') : s.status;
      const node = document.createElement('button'); node.className = 'flow-node ' + status;
      node.title = '这一步对应一段执行记录';
      const icon = document.createElement('span'); icon.className = 'node-icon'; icon.textContent = icons[s.id] || '·';
      const text = document.createElement('span'); text.className = 'node-text';
      const b = document.createElement('b'); b.textContent = s.label || s.id;
      const sub = document.createElement('span'); sub.textContent = s.detail || '';
      text.appendChild(b); text.appendChild(sub);
      const stateEl = document.createElement('span'); stateEl.className = 'node-state';
      stateEl.textContent = status === 'done' ? '完成'
        : status === 'cancelled' ? '已取消'
        : status === 'active' ? (s.status === 'paused' ? '暂停' : '进行中')
        : '等待';
      node.appendChild(icon); node.appendChild(text); node.appendChild(stateEl);
      node.addEventListener('click', openRecord);
      flow.appendChild(node);
      if (i < rv.steps.length - 1) {
        const c = document.createElement('div');
        c.className = 'flow-connector ' + (status === 'done' ? 'done' : '');
        flow.appendChild(c);
      }
    });
  }
  function updateFlow(ev) {
    const flow = $('#flow'); if (!flow) return;
    const steps = [
      ['understand', '理解仓库', '读取相关文件'],
      ['plan', '计划', '确定修改范围'],
      ['edit', '编辑', '正在更新文件'],
      ['verify', '验证', '检查结果'],
      ['review', '审阅', '等待你确认']
    ];
    const icons = {understand:'✓', plan:'✓', edit:'✎', verify:'✓', review:'▤'};
    flow.textContent = '';
    let active = ev.type === 'idle' ? '' : 'understand';
    if (ev.type === 'tool' && /edit|write|patch/i.test(ev.name || '')) active = 'edit';
    if (ev.type === 'tool' && /shell|test|verify/i.test(ev.name || '')) active = 'verify';
    if (ev.type === 'turn') active = 'review';
    const activeIdx = active ? steps.findIndex((x) => x[0] === active) : -1;
    steps.forEach(([id, label, sub], i) => {
      const status = ev.type === 'turn' ? 'done' : (activeIdx < 0 ? 'pending' : (i < activeIdx ? 'done' : (i === activeIdx ? 'active' : 'pending')));
      const node = document.createElement('button'); node.className = 'flow-node ' + status;
      node.title = '这一步对应一段执行记录';
      const icon = document.createElement('span'); icon.className = 'node-icon'; icon.textContent = icons[id];
      const text = document.createElement('span'); text.className = 'node-text';
      const b = document.createElement('b'); b.textContent = label;
      const s = document.createElement('span'); s.textContent = sub;
      text.appendChild(b); text.appendChild(s);
      const st = document.createElement('span'); st.className = 'node-state'; st.textContent = status === 'done' ? '完成' : status === 'active' ? '进行中' : '等待';
      node.appendChild(icon); node.appendChild(text); node.appendChild(st);
      node.addEventListener('click', openRecord);
      flow.appendChild(node);
      if (i < steps.length - 1) {
        const c = document.createElement('div'); c.className = 'flow-connector ' + (status === 'done' ? 'done' : '');
        flow.appendChild(c);
      }
    });
  }

  /* ---------- actions ---------- */
  async function send() {
    const input = $('#input'); const text = input.value.trim(); if (!text) return;
    state.lastTask = text;
    rememberTask(text);
    state.failed = false; hideFailure();
    input.value = '';
    try {
      const out = await json('/api/say', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({text})});
      if (out && out.ok === false) { addSystem('发送失败：' + (out.reason || '未知')); showFailure(out.reason || '发送失败'); }
    } catch (e) { addSystem('发送失败：' + e.message); showFailure(e.message); }
  }
  async function stop() {
    try { await json('/api/cancel', {method:'POST', headers:{'content-type':'application/json'}, body:'{}'}); }
    catch (e) { toast('停止失败：' + e.message); }
  }

  /* ---------- boot ---------- */
  const sessionSearch = $('#sessionSearch');
  if (sessionSearch) {
    sessionSearch.addEventListener('input', () => {
      state.sessionQuery = sessionSearch.value || '';
      state.sessionLimit = 20;
      renderTasks();
    });
  }
  const maxSteps = $('#maxSteps');
  if (maxSteps) {
    maxSteps.addEventListener('change', async () => {
      const n = Number(maxSteps.value);
      if (!Number.isFinite(n) || n < 1 || n > 100) { toast('最大步数应在 1–100'); return; }
      try {
        await json('/api/runconfig', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({maxSteps:n})});
        toast('最大步数已设为 ' + n + '，下一轮生效');
      } catch (e) { toast('设置失败：' + e.message); }
    });
  }
  const maxTokens = $('#maxTokens');
  if (maxTokens) {
    maxTokens.addEventListener('change', async () => {
      const n = Number(maxTokens.value);
      if (!Number.isFinite(n) || n < 1000 || n > 5000000) {
        toast('token 预算应在 1000–5000000');
        maxTokens.value = state.budget || 200000;
        return;
      }
      try {
        await json('/api/runconfig', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({maxTokens:n})});
        state.budget = n;
        updateBudget();
        toast('token 预算已设为 ' + n + '，下一轮生效');
      } catch (e) {
        maxTokens.value = state.budget || 200000;
        toast('设置失败：' + e.message);
      }
    });
  }
  const requireWrite = $('#requireWrite');
  if (requireWrite) {
    requireWrite.addEventListener('change', async () => {
      try {
        await json('/api/runconfig', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({requireWrite: requireWrite.checked})});
        toast('写入验收已' + (requireWrite.checked ? '开启' : '关闭') + '，下一轮生效');
      } catch (e) { toast('设置失败：' + e.message); }
    });
  }
  const permSel = $('#permSel');
  if (permSel) {
    permSel.addEventListener('change', async () => {
      try {
        await json('/api/mode', {method:'POST', headers:{'content-type':'application/json'}, body:JSON.stringify({mode: permSel.value})});
        toast('权限模式已设置为「' + permSel.options[permSel.selectedIndex].text + '」，下一轮生效');
      } catch (e) {
        toast('模式切换失败：' + e.message);
      }
    });
  }
  $('#send').onclick = send;
  $('#stopBtn').onclick = stop;
  $('#reviewBtn').onclick = () => { if (state.changes) openReview(); else { refreshRun().then(openReview); } };
  $('#auditBtn').onclick = openRecord;
  $('#navRecord').onclick = openRecord;
  const navWorkbench = $('#navWorkbench');
  if (navWorkbench) navWorkbench.onclick = closeRecord;
  const recordBack = $('#recordBack');
  if (recordBack) recordBack.onclick = closeRecord;
  const exportRecord = $('#exportRecord');
  if (exportRecord) exportRecord.onclick = async () => {
    try {
      const d = await json('/api/audit/export');
      const blob = new Blob([JSON.stringify(d, null, 2)], {type:'application/json'});
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      a.download = 'ui-audit-' + new Date().toISOString().replace(/[:.]/g, '-') + '.json';
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      toast('已导出执行记录');
    } catch (e) { toast('导出失败：' + e.message); }
  };
  const verifyRecord = $('#verifyRecord');
  if (verifyRecord) verifyRecord.onclick = async () => {
    try {
      const d = await json('/api/verify');
      const chain = $('#recordChain'), desc = $('#recordChainDesc');
      if (d.ok) {
        if (chain) chain.textContent = '已验证';
        if (desc) desc.textContent = d.events + ' 个事件 · 序号 ' + d.firstSeq + '..' + d.lastSeq + ' · 未完成 turn=false';
        toast('哈希链与未完成调用检查通过');
      } else {
        if (chain) chain.textContent = '需要处理';
        let why = '存在未完成 turn 或工具调用';
        if (d.corrupt) why = '日志损坏：' + d.corrupt.reason;
        if (desc) desc.textContent = why;
        toast('校验未通过');
      }
    } catch (e) { toast('校验失败：' + e.message); }
  };
  const replayRecord = $('#replayRecord');
  if (replayRecord) replayRecord.onclick = () => {
    const events = state.eventLog.slice(-200);
    if (!events.length) { toast('没有可回放的事件'); return; }
    openModal('执行回放', '按时间顺序回放 · ' + events.length + ' 个事件', '', false);
    const body = $('#modalBody');
    body.textContent = '';
    const card = document.createElement('div');
    card.className = 'record-panel';
    card.style.padding = '16px';
    const meta = document.createElement('div');
    meta.className = 'hint';
    const line = document.createElement('div');
    line.style.cssText = 'font-size:15px;line-height:1.7;color:var(--ink);white-space:pre-wrap;margin-top:10px';
    card.appendChild(meta); card.appendChild(line); body.appendChild(card);
    let index = 0;
    let timer = null;
    const show = () => {
      const ev = events[index] || {};
      meta.textContent = (index + 1) + ' / ' + events.length + ' · ' + fmtTime(ev.ts) + ' · ' + (ev.type || 'event');
      line.textContent = eventSummary(ev) || ev.type || '';
    };
    const stop = () => { if (timer) { clearInterval(timer); timer = null; } };
    const go = (delta) => { index = Math.max(0, Math.min(events.length - 1, index + delta)); show(); };
    $('#modalFoot').innerHTML = '<span class="hint" id="replayHint"></span>' +
      '<button class="btn" id="replayPrev">上一步</button>' +
      '<button class="btn" id="replayPlay">播放</button>' +
      '<button class="btn" id="replayNext">下一步</button>' +
      '<button class="btn" id="mCloseReplay">关闭</button>';
    $('#replayPrev').onclick = () => { stop(); go(-1); };
    $('#replayNext').onclick = () => { stop(); go(1); };
    $('#replayPlay').onclick = () => {
      if (timer) { stop(); $('#replayPlay').textContent = '播放'; return; }
      $('#replayPlay').textContent = '暂停';
      timer = setInterval(() => {
        if (index >= events.length - 1) { stop(); $('#replayPlay').textContent = '播放'; return; }
        index += 1; show();
      }, 700);
    };
    const closeReplay = () => { stop(); closeModal(); };
    $('#mCloseReplay').onclick = closeReplay;
    const closeX = $('#closeModal'); if (closeX) closeX.onclick = closeReplay;
    show();
  };
  const retryBtn = $('#retryBtn');
  if (retryBtn) retryBtn.onclick = () => {
    if (!state.lastTask) { toast('没有可重试的任务'); return; }
    const input = $('#input'); input.value = state.lastTask; send();
  };
  $$('.welcome-prompts button').forEach((b) => b.addEventListener('click', () => {
    const input = $('#input'); if (!input) return;
    input.value = b.dataset.prompt || ''; input.focus();
    b.blur();
  }));
  $('#closeModal').onclick = closeModal;
  $('#overlay').onclick = (e) => { if (e.target === $('#overlay')) closeModal(); };
  $('#input').addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); send(); } });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (!$('#palette').hidden) closePalette();
      if (!$('#settingsMenu').hidden) $('#settingsMenu').hidden = true;
      if (!$('#overlay').hidden) closeModal();
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f' && !$('#fileViewer').hidden) {
      e.preventDefault();
      openFind();
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && !$('#fileViewer').hidden) {
      e.preventDefault();
      if (!$('#fileSaveBtn').hidden && !$('#fileSaveBtn').disabled) $('#fileSaveBtn').click();
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if ($('#palette').hidden) openPalette(); else closePalette();
    }
    if (e.key === '?' && ['INPUT', 'TEXTAREA', 'SELECT'].indexOf(document.activeElement.tagName) < 0) startTour(true);
  });
  const themeBtn = $('#themeBtn');
  if (themeBtn) themeBtn.onclick = cycleTheme;
  const cmdBtn = $('#cmdBtn');
  if (cmdBtn) cmdBtn.onclick = openPalette;
  const settingsBtn = $('#settingsBtn');
  if (settingsBtn) {
    settingsBtn.onclick = (e) => {
      e.stopPropagation();
      const m = $('#settingsMenu'); if (m) m.hidden = !m.hidden;
    };
  }
  const menuTheme = $('#menuTheme');
  if (menuTheme) menuTheme.onclick = cycleTheme;
  const menuMascot = $('#menuMascot');
  if (menuMascot) menuMascot.onclick = toggleMascot;
  const menuTour = $('#menuTour');
  if (menuTour) menuTour.onclick = () => { $('#settingsMenu').hidden = true; startTour(true); };
  const uuButton = $('#uuButton');
  if (uuButton) {
    uuButton.onclick = () => {
      const labels = {idle: '空闲', thinking: '思考中', waiting: '等待审批', happy: '完成', error: '失败'};
      toast('UU · ' + (labels[uuButton.dataset.mood || 'idle'] || '空闲'));
    };
  }
  const paletteInput = $('#paletteInput');
  if (paletteInput) {
    paletteInput.addEventListener('input', () => { paletteIndex = 0; renderPalette(); });
    paletteInput.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowDown') { e.preventDefault(); paletteIndex = Math.min(paletteIndex + 1, Math.max(0, paletteActions.length - 1)); renderPalette(); }
      if (e.key === 'ArrowUp') { e.preventDefault(); paletteIndex = Math.max(0, paletteIndex - 1); renderPalette(); }
      if (e.key === 'Enter') { e.preventDefault(); runPaletteSelection(); }
      if (e.key === 'Escape') { e.preventDefault(); closePalette(); }
    });
  }
  const palette = $('#palette');
  if (palette) palette.addEventListener('click', (e) => { if (e.target === palette) closePalette(); });
  const tourNext = $('#tourNext');
  if (tourNext) tourNext.onclick = () => {
    const total = tourStops().length;
    if (tourIndex >= total - 1) endTour(); else { tourIndex++; renderTour(); }
  };
  const tourBack = $('#tourBack');
  if (tourBack) tourBack.onclick = () => { if (tourIndex > 0) { tourIndex--; renderTour(); } };
  const tourSkip = $('#tourSkip');
  if (tourSkip) tourSkip.onclick = endTour;
  document.addEventListener('click', (e) => {
    const m = $('#settingsMenu');
    if (m && !m.hidden && !m.contains(e.target) && e.target !== $('#settingsBtn') && !$('#settingsBtn').contains(e.target)) m.hidden = true;
  });
  applyTheme(readPref('ui-theme', 'auto'));
  applyMascot(readPref('ui-mascot', 'on'));
  if (window.matchMedia) {
    matchMedia('(prefers-color-scheme: dark)').addEventListener?.('change', () => { if (themePref === 'auto') applyTheme('auto'); });
  }
  setBusy(false);
  runSplash();
  const projectBtn = $('#projectBtn');
  if (projectBtn) projectBtn.onclick = openProjectPicker;
  const workspaceCard = $('#workspaceCard');
  if (workspaceCard) {
    workspaceCard.onclick = openProjectPicker;
    workspaceCard.onkeydown = (e) => {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openProjectPicker(); }
    };
  }
  const newSessionBtn = $('#newSessionBtn');
  if (newSessionBtn) newSessionBtn.onclick = createSession;
  loadMeta().then(() => {
    connect();
    refreshRun();
    if (new URLSearchParams(location.search).get('record') === '1') setTimeout(openRecord, 700);
    if (new URLSearchParams(location.search).get('review') === '1') setTimeout(() => { refreshRun().then(openReview); }, 900);
  });
})();
