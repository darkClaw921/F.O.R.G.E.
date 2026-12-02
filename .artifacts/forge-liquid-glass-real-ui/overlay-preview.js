(() => {
    'use strict';

    const byId = (id) => document.getElementById(id);
    const bind = (id, callback) => byId(id)?.addEventListener('click', callback);
    const closeButton = '<button type="button" class="primary" data-close>Close</button>';
    let contextMenu;

    function showDialog(label, contents, cardClass = '') {
        const previous = document.activeElement;
        const dialog = document.createElement('dialog');
        dialog.className = 'modal-overlay preview-overlay';
        dialog.setAttribute('aria-label', label);
        dialog.innerHTML = '<section class="modal-card ' + cardClass + '">' + contents + '</section>';
        dialog.addEventListener('click', (event) => {
            if (event.target === dialog || event.target.closest('[data-close]')) dialog.close();
        });
        dialog.addEventListener('submit', (event) => {
            event.preventDefault();
            dialog.close();
        });
        dialog.addEventListener('close', () => {
            dialog.remove();
            previous?.focus();
        }, { once: true });
        document.body.append(dialog);
        dialog.showModal();
        return dialog;
    }

    const check = (label, checked = false) =>
        '<label class="modal-check notify-check"><input type="checkbox"' +
        (checked ? ' checked' : '') + '>' + label + '</label>';

    function themeCard(name, colors, active = false) {
        const swatches = colors.map(
            (color) => '<span class="theme-card-swatch" style="background:' + color + '"></span>'
        ).join('');
        return '<div class="theme-card' + (active ? ' active' : '') + '">' +
            '<span class="theme-card-name">' + name + '</span>' +
            (active ? '<span class="theme-card-badge">Active</span>' : '') +
            '<div class="theme-card-preview">' + swatches + '</div></div>';
    }

    const themePanel =
        '<div class="themes-content"><section class="themes-section"><h3 class="themes-section-title">Presets</h3>' +
        '<div class="theme-card-grid">' +
        themeCard('Default Dark', ['#20232c', '#e5e9f0', '#f38f88', '#9ece9a', '#83a8ff'], true) +
        themeCard('Nord', ['#2e3440', '#d8dee9', '#bf616a', '#a3be8c', '#88c0d0']) +
        themeCard('Light', ['#edf3fa', '#20354e', '#c04758', '#40704e', '#2263b8']) +
        '</div></section></div>';

    const settings = [
        ['notifications', 'Notifications', 'Уведомления по проекту',
            check('Уведомлять, когда агент ожидает ответа', true) +
            check('Уведомлять о завершении задачи', true) +
            check('Звуковой сигнал')],
        ['themes', 'Themes', '', themePanel],
        ['todo', 'TODO behavior', 'Задачи',
            check('Показывать выполненные задачи', true) + check('Сворачивать Timeline')],
        ['echo', 'Echo', 'Ассистент',
            '<label>Модель<select><option>По умолчанию</option></select></label>' + check('Уведомления Echo', true)],
        ['daily-summary', 'Сводка дня', 'Расписание',
            check('Ежедневная сводка') + '<label>Время<input type="time" value="18:00"></label>'],
        ['interface', 'Интерфейс', 'Интерфейс',
            check('Подсказки горячих клавиш', true) +
            check('Подсказка следующего шага', true) +
            check('Показывать панель команд', true) +
            '<label>Размер шрифта терминала<input type="range" min="10" max="24" value="13"></label>'],
        ['telegram', 'Telegram', 'Уведомления Telegram',
            check('Показывать счётчик непрочитанного', true)],
        ['vk', 'VK', 'Уведомления VK',
            check('Показывать счётчик непрочитанного', true)],
        ['bitrix', 'Битрикс24', 'Порталы',
            '<label>Активный портал<select><option>Демо-портал</option></select></label>'],
        ['analytics', 'Аналитика', 'Аналитика',
            check('Показывать статистику по сессиям', true)],
        ['meet', 'Встречи', 'Встречи',
            '<label>Источник записи<select><option>Демо-встреча</option></select></label>'],
        ['remotes', 'Remote servers', 'Remote servers',
            '<table class="remotes-table"><thead><tr><th>Label</th><th>URL</th><th>Status</th></tr></thead>' +
            '<tbody><tr><td>Build Mac</td><td>build-mac.example.test</td><td>Online</td></tr></tbody></table>'],
    ];

    function showSettings() {
        const tabs = settings.map(([key, label]) =>
            '<button type="button" class="modal-tab-btn" data-panel-key="' + key + '" id="preview-settings-tab-' + key +
            '" aria-controls="preview-settings-panel" role="tab">' + label + '</button>'
        ).join('');
        const dialog = showDialog('Settings',
            '<div class="modal-tabs" role="tablist" aria-label="Settings">' + tabs + '</div>' +
            '<div id="preview-settings-panel" class="modal-tab-panel" role="tabpanel"></div>' +
            '<div class="modal-actions">' + closeButton + '</div>', 'settings-modal'
        );
        const buttons = Array.from(dialog.querySelectorAll('[data-panel-key]'));
        const panel = dialog.querySelector('#preview-settings-panel');
        function select(button) {
            const [, label, group, controls] = settings.find(([key]) => key === button.dataset.panelKey);
            buttons.forEach((item) => {
                item.classList.toggle('active', item === button);
                item.setAttribute('aria-selected', String(item === button));
                item.tabIndex = item === button ? 0 : -1;
            });
            panel.setAttribute('aria-labelledby', button.id);
            panel.innerHTML = '<h2>' + label + '</h2>' + (group
                ? '<fieldset class="notify-fieldset"><legend>' + group + '</legend>' + controls + '</fieldset>'
                : controls);
        }
        buttons.forEach((button, index) => {
            button.addEventListener('click', () => select(button));
            button.addEventListener('keydown', (event) => {
                const previous = event.key === 'ArrowLeft';
                if (!previous && event.key !== 'ArrowRight') return;
                event.preventDefault();
                const next = buttons[(index + buttons.length + (previous ? -1 : 1)) % buttons.length];
                select(next);
                next.focus();
            });
        });
        select(buttons[0]);
    }

    function showMemory() {
        const dialog = showDialog('Память агентов',
            '<div class="claude-memory-header"><h2>Память агентов</h2></div>' +
            '<div class="claude-memory-provider-tabs" role="group" aria-label="Агент">' +
            '<button type="button" aria-pressed="true">Claude</button>' +
            '<button type="button" aria-pressed="false">Codex</button></div>' +
            '<p class="claude-memory-scope"></p>' +
            '<div class="claude-memory-body"><article class="claude-memory-section">' +
            '<header class="claude-memory-section-head"><h4 class="echo-md-h claude-memory-section-title">MEMORY.md (индекс)</h4></header>' +
            '<h3 class="echo-md-h">Forge · демонстрационный проект</h3>' +
            '<p>Проверки интерфейса хранятся в <code>build/verification/</code>.</p></article></div>' +
            '<div class="modal-actions"><button type="button" data-close>Закрыть</button></div>',
            'claude-memory-modal'
        );
        const buttons = dialog.querySelectorAll('.claude-memory-provider-tabs button');
        const scope = dialog.querySelector('.claude-memory-scope');
        function select(button) {
            buttons.forEach((item) => item.setAttribute('aria-pressed', String(item === button)));
            scope.textContent = button.textContent === 'Claude'
                ? 'Память Claude для текущего проекта.'
                : 'Общая память Codex и его субагентов.';
        }
        buttons.forEach((button) => button.addEventListener('click', () => select(button)));
        select(buttons[0]);
    }

    function showSessionForm(title, value = '', path = false) {
        const dialog = showDialog(title,
            '<form><h2>' + title + '</h2>' +
            '<label>Имя<input type="text" required></label>' +
            (path ? '<label>Рабочая папка<input type="text" value="~/Workspace/forge"></label>' : '') +
            '<div class="modal-actions"><button type="button" data-close>Отмена</button>' +
            '<button class="primary" type="submit">Продолжить</button></div></form>'
        );
        const field = dialog.querySelector('input');
        field.value = value;
        field.focus();
    }

    function confirmSession(name) {
        const dialog = showDialog('Завершить сессию',
            '<h2>Завершить сессию</h2><p></p><div class="modal-actions">' +
            '<button type="button" data-close>Отмена</button>' +
            '<button type="button" class="primary" data-close>Завершить</button></div>'
        );
        dialog.querySelector('p').textContent = 'Завершить демонстрационную сессию «' + name + '»?';
    }

    function sessionContext(event) {
        const row = event.target.closest('.session-item');
        if (!row) return;
        event.preventDefault();
        contextMenu?.remove();
        const name = row.dataset.session || row.querySelector('.session-name')?.textContent || 'forge';
        contextMenu = document.createElement('div');
        contextMenu.className = 'modal-card preview-session-menu';
        contextMenu.setAttribute('role', 'group');
        contextMenu.setAttribute('aria-label', 'Действия с сессией');
        contextMenu.innerHTML =
            '<button type="button" class="btn-rename">rename</button><button type="button" class="btn-kill">kill</button>';
        contextMenu.firstElementChild.addEventListener('click', () => {
            contextMenu.remove();
            showSessionForm('Переименовать сессию', name);
        });
        contextMenu.lastElementChild.addEventListener('click', () => {
            contextMenu.remove();
            confirmSession(name);
        });
        document.body.append(contextMenu);
        const bounds = row.getBoundingClientRect();
        const x = event.clientX || bounds.right;
        const y = event.clientY || bounds.bottom;
        contextMenu.style.left = Math.max(4, Math.min(x, window.innerWidth - contextMenu.offsetWidth - 4)) + 'px';
        contextMenu.style.top = Math.max(4, Math.min(y, window.innerHeight - contextMenu.offsetHeight - 4)) + 'px';
        contextMenu.firstElementChild.focus();
    }

    function showDockEditor() {
        const dock = byId('cmd-dock-body');
        if (!dock) return;
        const existing = dock.querySelector('.cmd-dock-editor');
        if (existing) {
            existing.querySelector('input').focus();
            return;
        }
        const editor = document.createElement('form');
        editor.className = 'cmd-dock-editor';
        editor.innerHTML = '<input type="text" class="cmd-dock-ed-text" placeholder="Команда или текст…" aria-label="Команда или текст">' +
            '<input type="text" class="cmd-dock-ed-label" placeholder="Подпись (необязательно)" aria-label="Подпись">' +
            '<select class="cmd-dock-ed-kind" aria-label="Тип"><option>Команда (Enter)</option><option>Просто текст</option></select>' +
            '<button type="submit" class="cmd-dock-hbtn cmd-dock-ed-save">Сохранить</button>' +
            '<button type="button" class="cmd-dock-hbtn cmd-dock-ed-cancel">Отмена</button>';
        const close = () => {
            editor.remove();
            byId('cmd-dock-add')?.focus();
        };
        editor.addEventListener('submit', (event) => {
            event.preventDefault();
            close();
        });
        editor.querySelector('.cmd-dock-ed-cancel').addEventListener('click', close);
        editor.addEventListener('keydown', (event) => {
            if (event.key === 'Escape') close();
        });
        dock.prepend(editor);
        editor.querySelector('input').focus();
    }

    function showQuickCommands() {
        showDialog('Quick commands',
            '<h2>Quick commands</h2><form class="quick-cmd-editor-add">' +
            '<input type="text" class="quick-cmd-editor-input" placeholder="Add command…" aria-label="Команда">' +
            '<button class="quick-cmd-editor-addbtn" type="submit">+ Add</button></form>' +
            '<ul class="quick-cmd-editor-list"><li class="quick-cmd-editor-item"><code>git status</code></li>' +
            '<li class="quick-cmd-editor-item"><code>cargo check</code></li></ul>' +
            '<div class="modal-actions">' + closeButton + '</div>'
        );
    }

    bind('project-settings', showSettings);
    bind('btn-new', () => showSessionForm('Новая сессия'));
    bind('btn-new-path', () => showSessionForm('Новая сессия в папке', '', true));
    bind('window-new', () => showSessionForm('Новое окно'));
    bind('window-new-worktree', () => showSessionForm('Новое окно в worktree', '', true));
    bind('claude-memory-btn', showMemory);
    bind('cmd-dock-add', showDockEditor);
    bind('quick-cmd-edit', showQuickCommands);
    byId('session-list')?.addEventListener('contextmenu', sessionContext);
    byId('session-list')?.addEventListener('click', (event) => {
        const trigger = event.target.closest('button:is(.btn-kill, .btn-rename)');
        const row = trigger?.closest('.session-item');
        if (!row) return;
        event.stopPropagation();
        const name = row.dataset.session || row.querySelector('.session-name')?.textContent || 'forge';
        if (trigger.classList.contains('btn-rename')) showSessionForm('Переименовать сессию', name);
        else confirmSession(name);
    }, true);
    document.addEventListener('click', (event) => {
        if (contextMenu && !contextMenu.contains(event.target)) contextMenu.remove();
    });
    document.addEventListener('keydown', (event) => {
        if (contextMenu?.isConnected && event.key === 'Escape') contextMenu.remove();
    });
})();
