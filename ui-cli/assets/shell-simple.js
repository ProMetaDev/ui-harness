/* Guided mode: keep the full professional client, add a short first-run strip
   and rename the one developer-facing action (diff) to a user action. */
(function () {
  'use strict';
  document.documentElement.dataset.user = '1';
  document.title = 'UI · 工作台';

  var diff = document.getElementById('diffBtn');
  if (diff) {
    var label = diff.querySelector('span');
    if (label) label.textContent = '审阅修改';
    diff.title = '查看本轮修改，并决定接受或撤销';
  }

  var input = document.getElementById('input');
  if (input) {
    input.setAttribute('aria-label', '描述你希望 Agent 完成的任务');
    input.placeholder = '描述你想让 Agent 完成的事，例如：把 README 的安装步骤补全';
  }

  var main = document.querySelector('#shell > main');
  var masthead = main && main.querySelector('.masthead');
  if (!main || !masthead) return;

  var dismissed = false;
  try { dismissed = localStorage.getItem('ui.guide.v1') === '1'; } catch (e) {}
  if (dismissed) return;

  var bar = document.createElement('div');
  bar.id = 'guideBar';
  bar.setAttribute('role', 'region');
  bar.setAttribute('aria-label', '使用引导');
  bar.innerHTML =
    '<div class="gb-steps">' +
      '<span class="gb-title">开始使用</span>' +
      '<span class="gb-step"><span class="gb-num">1</span>左侧选择项目</span>' +
      '<span class="gb-step"><span class="gb-num">2</span>下方描述任务</span>' +
      '<span class="gb-step"><span class="gb-num">3</span>完成后审阅修改</span>' +
    '</div>' +
    '<div class="gb-right">' +
      '<a class="gb-link" href="/">高级界面</a>' +
      '<button type="button" class="gb-close" aria-label="关闭引导">×</button>' +
    '</div>';
  masthead.insertAdjacentElement('afterend', bar);

  var close = bar.querySelector('.gb-close');
  if (close) {
    close.addEventListener('click', function () {
      bar.remove();
      try { localStorage.setItem('ui.guide.v1', '1'); } catch (e) {}
    });
  }
})();
