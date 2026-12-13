/* Professional user shell: progressive disclosure over the existing page.
   Runs after the chat IIFEs; only adds context and hides developer shortcuts. */
(function () {
  'use strict';
  document.documentElement.dataset.user = '1';
  document.title = 'UI · 工作台';

  // Do not arm the developer tour.
  try { localStorage.setItem('ui.tour.v1', '1'); } catch (e) {}

  var main = document.querySelector('#shell > main');
  var masthead = main && main.querySelector('.masthead');
  if (!main || !masthead) return;

  var bar = document.createElement('div');
  bar.id = 'simpleContext';
  bar.innerHTML =
    '<div class="sc-left">' +
      '<span class="sc-dot" aria-hidden="true"></span>' +
      '<span class="sc-project" id="scProject">工作区</span>' +
      '<span class="sc-path" id="scPath"></span>' +
    '</div>' +
    '<div class="sc-right">' +
      '<span class="sc-model" id="scModel"></span>' +
      '<button type="button" class="sc-change" id="scChanges" hidden></button>' +
      '<a class="sc-link" href="/" title="打开完整审计界面">高级界面</a>' +
    '</div>';
  masthead.insertAdjacentElement('afterend', bar);

  var projectEl = bar.querySelector('#scProject');
  var pathEl = bar.querySelector('#scPath');
  var modelEl = bar.querySelector('#scModel');
  var changesEl = bar.querySelector('#scChanges');

  function text(el, value) {
    if (el) el.textContent = value || '';
  }

  function shortPath(p) {
    if (!p) return '';
    var parts = String(p).replace(/\\/g, '/').split('/').filter(Boolean);
    return parts.length > 3 ? '…/' + parts.slice(-2).join('/') : String(p);
  }

  fetch('/api/meta')
    .then(function (r) { return r.json(); })
    .then(function (meta) {
      text(modelEl, meta.model || '');
      text(pathEl, shortPath(meta.workspace || ''));
      var name = String(meta.workspace || '').replace(/\\/g, '/').split('/').filter(Boolean).pop();
      text(projectEl, name || '工作区');
    })
    .catch(function () {});

  var input = document.getElementById('input');
  if (input) {
    input.setAttribute('aria-label', '描述你希望 Agent 完成的任务');
    input.placeholder = '描述你想让 Agent 完成的事，例如：把 README 的安装步骤补全';
  }

  var diff = document.getElementById('diffBtn');
  if (diff) {
    var label = diff.querySelector('span');
    if (label) label.textContent = '查看修改';
    diff.title = '查看本轮修改，并决定接受或撤销';
  }

  if (changesEl) {
    changesEl.addEventListener('click', function () {
      if (diff) diff.click();
    });
  }

  async function refreshChanges() {
    if (!changesEl) return;
    try {
      var state = await (await fetch('/api/state')).json();
      if (!state.checkpoint) {
        changesEl.hidden = true;
        return;
      }
      var report = await (await fetch('/api/diff?checkpoint=' + encodeURIComponent(state.checkpoint))).json();
      var n = (report.changes || []).length;
      if (!n) {
        changesEl.hidden = true;
        return;
      }
      changesEl.hidden = false;
      changesEl.textContent = n + ' 个文件待审阅';
    } catch (e) {
      // Keep the last known state; a transient fetch failure must not hide the
      // only path to review.
    }
  }
  refreshChanges();
  setInterval(refreshChanges, 2500);

  // Developer shortcuts should not switch to hidden workbenches.
  window.addEventListener('keydown', function (e) {
    if (e.ctrlKey && (/^[1-4]$/.test(e.key) || e.key.toLowerCase() === 'k')) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);
})();
