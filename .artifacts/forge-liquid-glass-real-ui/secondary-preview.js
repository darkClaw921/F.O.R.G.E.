(() => {
    'use strict';

    const get = (id) => document.getElementById(id);
    const on = (id, handler) => get(id)?.addEventListener('click', handler);
    const show = (id, visible = true) => { const element = get(id); if (element) element.hidden = !visible; };
    const set = (id, value) => { const element = get(id); if (element) element.textContent = value; };
    function el(tag, classes = '', text = '') {
        const element = document.createElement(tag);
        element.className = classes;
        element.textContent = text;
        return element;
    }
    function button(text, classes, action) {
        const element = el('button', classes, text);
        element.type = 'button';
        if (action) element.addEventListener('click', action);
        return element;
    }

    const panels = {
        terminal: 'tab-terminal', tasks: 'tab-tasks', git: 'tab-git', docker: 'tab-docker',
        telescope: 'tab-telescope', echo: 'tab-echo', telegram: 'telegram-toggle',
        vk: 'vk-toggle', bitrix: 'bitrix-toggle', 'sites-view': 'sites-toggle',
        tracker: 'tracker-toggle', screensaver: 'screensaver-toggle',
        home: 'preview-home', 'daily-summary': 'preview-daily-summary', analytics: 'preview-analytics',
    };
    const overlayPanels = ['screensaver', 'home', 'daily-summary', 'analytics'];
    const terminalDetails = ['window-bar', 'cmd-dock'].filter((id) => get(id) && !get(id).hidden);
    let active = 'terminal';
    function switchPanel(current) {
        if (!get(current)) return;
        if (active === 'terminal' && current !== 'terminal') {
            for (const id of terminalDetails) show(id, false);
        }
        for (const [id, trigger] of Object.entries(panels)) {
            show(id, id === current);
            const control = get(trigger);
            control?.classList.toggle('active', id === current);
            control?.setAttribute('aria-pressed', String(id === current));
        }
        for (const id of overlayPanels) if (get(id)) get(id).style.display = id === current ? 'flex' : 'none';
        if (current === 'terminal') for (const id of terminalDetails) show(id);
        active = current;
        document.dispatchEvent(new CustomEvent('forge-preview-tab', { detail: current }));
    }
    for (const [id, trigger] of Object.entries(panels)) {
        if (!get(id)) continue;
        show(trigger);
        get(trigger)?.setAttribute('aria-controls', id);
        get(trigger)?.setAttribute('aria-pressed', String(id === active));
        on(trigger, () => switchPanel(id));
    }
    on('screensaver-back', () => switchPanel('terminal'));
    on('daily-summary-back', () => switchPanel('terminal'));
    on('analytics-back', () => switchPanel('terminal'));
    on('home-restore-all', () => switchPanel('terminal'));
    on('home-restore-selected', () => switchPanel('terminal'));

    for (const [name, folder, count] of [['forge-main', 'F.O.R.G.E.', 3], ['family', 'family', 2], ['sandbox', 'sandbox', 1]]) {
        const card = el('article', 'home-card');
        const windows = el('div', 'home-card-windows-list');
        for (const title of ['codex', 'shell', 'review'].slice(0, count)) windows.append(el('span', 'home-card-window-tag', title));
        const actions = el('div', 'home-card-actions');
        actions.append(button('Открыть', 'home-card-restore', () => switchPanel('terminal')));
        card.append(el('strong', 'home-card-name', name), el('span', 'home-card-folder', folder), windows, actions);
        get('home-cards')?.append(card);
    }
    let dayOffset = 0;
    function summaryDay(offset) {
        dayOffset = offset;
        const date = new Date();
        date.setDate(date.getDate() + offset);
        set('daily-summary-day', new Intl.DateTimeFormat('ru', { dateStyle: 'full' }).format(date));
        show('daily-summary-content', offset === 0);
        show('daily-summary-empty', offset !== 0);
    }
    for (const [key, move] of [['prev', -1], ['next', 1]]) on('daily-summary-' + key, () => summaryDay(dayOffset + move));
    on('daily-summary-today', () => summaryDay(0));
    on('daily-summary-generate', () => summaryDay(0));
    get('daily-summary-content')?.append(el('h2', '', 'Терминал Forge'), el('p', '', 'Сопоставлены кадры изометрической сцены. HTML-отчёт готов к просмотру.'), el('h2', '', 'Что дальше'), el('p', '', 'Проверить оформление вкладок, терминала и панелей.'));
    summaryDay(0);

    set('analytics-meta', 'Демонстрационные данные · 30 дней');
    get('analytics-project')?.append(el('option', '', 'forge-main'));
    for (const [label, value] of [['Сессии', '24'], ['Время', '12 ч 40 м'], ['Задачи', '18'], ['Токены', '42,8 K']]) {
        const tile = el('div', 'analytics-tile');
        tile.append(el('div', 'analytics-tile-label', label), el('div', 'analytics-tile-value', value));
        get('analytics-kpi')?.append(tile);
    }
    for (const label of ['Активность по дням', 'Время по проектам']) {
        const card = el('div', 'analytics-card');
        card.append(el('h3', 'analytics-card-title', label));
        const bars = el('div', 'demo-analytics-bars');
        for (const height of [24, 51, 37, 66, 89, 54, 75]) {
            const bar = el('span');
            bar.style.blockSize = height + '%';
            bars.append(bar);
        }
        bars.setAttribute('aria-hidden', 'true');
        card.append(bars);
        get('analytics-grid')?.append(card);
    }
    {
        const card = el('div', 'analytics-card');
        card.append(el('h3', 'analytics-card-title', 'Активность агентов'), el('p', '', 'Codex · 8 сессий'), el('p', '', 'Claude · 6 сессий'));
        get('analytics-agents')?.append(card);
    }
    for (const mode of ['agents', 'claude']) {
        on('analytics-mode-' + mode, () => {
            for (const panel of ['agents', 'claude']) {
                show('analytics-' + panel, mode === panel);
                get('analytics-mode-' + panel)?.setAttribute('aria-selected', String(mode === panel));
            }
        });
    }

    const demoTitles = ['Проверить изометрическую сцену', 'Уточнить кромку стекла', 'Сравнить фон терминала', 'Собрать HTML-отчёт'];
    function taskCard(index) {
        const card = el('article', 'kanban-card');
        const meta = el('div', 'meta-row');
        meta.append(el('span', 'p-pill p2', 'P2'), el('span', 'type-tag', 'task'));
        const labels = el('div', 'labels');
        labels.append(el('span', 'label-tag', index % 2 ? 'ui' : 'verification'));
        card.append(el('div', 'id', 'forge-demo-' + String(index + 1).padStart(2, '0')), el('div', 'title', demoTitles[index]), meta, labels);
        return card;
    }
    function taskColumn(name, status, indices) {
        const column = el('section', 'kanban-col');
        const header = el('div', 'kanban-col-header', name);
        header.dataset.status = status;
        const indicator = el('div', 'col-meta');
        indicator.append(el('span', 'col-count', String(indices.length)));
        header.append(indicator);
        const body = el('div', 'kanban-col-body');
        indices.forEach((index) => body.append(taskCard(index)));
        column.append(header, body);
        return column;
    }
    get('tasks-board')?.append(
        taskColumn('TODO', 'todo', [0]), taskColumn('OPEN', 'open', [1]),
        taskColumn('IN PROGRESS', 'in_progress', [2]), taskColumn('DONE', 'closed', [3]),
    );
    set('tasks-meta', 'forge-main · 4 задачи');
    on('gantt-toggle', () => {
        const expanded = !get('tasks-gantt').classList.toggle('collapsed');
        get('gantt-toggle').setAttribute('aria-expanded', String(expanded));
    });
    function timeline() {
        const list = el('div', 'demo-timeline');
        for (const [index, title] of demoTitles.entries()) {
            const lane = el('div', 'demo-timeline-lane');
            lane.append(el('span', '', title), el('span', 'demo-timeline-bar demo-timeline-bar-' + index));
            list.append(lane);
        }
        return list;
    }
    get('gantt-canvas')?.append(timeline());
    get('gantt-range')?.addEventListener('click', (event) => {
        if (!event.target.matches('button')) return;
        for (const item of get('gantt-range').children) item.classList.toggle('active', item === event.target);
    });

    const samples = {
        git: [
            ['Status', 'Repository  forge-main\nBranch      main\nRemote      origin/main\n\n● Working tree'],
            ['Files', 'M  static/css/tab-bar.css\nM  static/index.html\n?  .artifacts/forge-liquid-glass-preview/'],
            ['Commits', '●  Update web terminal links\n│  Preserve xterm wrapping\n●  Polish command dock'],
        ],
        docker: [
            ['Containers', '● forge-web       running\n● forge-cache     running\n○ forge-worker    stopped'],
            ['Logs', ' forge-web  │  embedded assets ready\n forge-web  │  terminal preview available\n forge-cache│  ready to accept connections'],
            ['Images', 'forge/web     local\nforge/worker  local'],
        ],
        files: [
            ['Files', '› tmux-web/static/index.html\n  tmux-web/static/css/tab-bar.css\n  tmux-web/static/js/terminal/xterm.js'],
            ['Preview', '<div id="tab-bar">\n  <button id="tab-terminal">Terminal</button>\n</div>'],
        ],
        text: [
            ['Content', 'tab-bar  index.html:79\nTerminal xterm.js:36\nwindow-bar layout.css:54'],
            ['Preview', 'Search through file contents'],
        ],
        dirs: [['Directories', '› .artifacts/\n  tmux-web/\n  plugins/'], ['Preview', '.artifacts contains generated reports.']],
        'git-log': [['Git log', '› Update web terminal links\n  Preserve xterm wrapping\n  Polish command dock'], ['Preview', 'Branch main']],
    };
    function mountTui(target, sample) {
        const host = get(target + '-term');
        if (!host) return;
        show(target + '-placeholder', false);
        const grid = el('div', 'demo-tui-grid');
        for (const [title, content] of samples[sample]) {
            const pane = el('section', 'demo-tui-panel');
            pane.append(el('h3', '', title), el('pre', '', content));
            grid.append(pane);
        }
        host.replaceChildren(grid);
        const bar = get(target + '-quick-bar');
        if (bar && !bar.children.length) {
            for (const key of ['↑', '↓', 'Enter', 'Esc', '?']) bar.append(button(key, 'demo-tui-key'));
            bar.hidden = false;
        }
    }
    for (const target of ['git', 'docker']) mountTui(target, target);
    mountTui('telescope', 'files');
    get('telescope-channel-bar')?.addEventListener('click', (event) => {
        const trigger = event.target.closest('[data-channel]');
        if (!trigger || !samples[trigger.dataset.channel]) return;
        for (const item of get('telescope-channel-bar').children) item.classList.toggle('active', item === trigger);
        mountTui('telescope', trigger.dataset.channel);
    });

    const echoPanels = { chats: 'echo-conversations', auto: 'echo-autonomous', memory: 'echo-memory' };
    for (const [tab, id] of Object.entries(echoPanels)) {
        on('echo-sidebar-tab-' + tab, () => {
            for (const [key, pane] of Object.entries(echoPanels)) {
                show(pane, pane === id);
                get('echo-sidebar-tab-' + key)?.classList.toggle('active', key === tab);
            }
        });
    }
    function echoEntry(title, meta, selected = false) {
        const row = el('li', 'echo-conv-item' + (selected ? ' active' : ''));
        row.append(el('div', 'echo-conv-title', title), el('div', 'echo-conv-meta', meta));
        return row;
    }
    get('echo-conversations-list')?.append(echoEntry('Проверка сцены', 'Сегодня · Демо', true), echoEntry('Стили терминала', 'Вчера'));
    get('echo-autonomous-list')?.append(echoEntry('Проверить артефакты', 'Приостановлена'));
    get('echo-memory-list')?.append(echoEntry('forge-main', 'Контекст проекта'));
    get('echo-model-picker')?.append(el('option', '', 'Claude · Демо'), el('option', '', 'Codex · Демо'));
    set('echo-status', 'Демо');
    set('echo-stats-text', '1.4K tokens');
    function echoMessage(role, label, body) {
        const message = el('article', 'echo-msg echo-msg-' + role);
        message.append(el('div', 'echo-msg-head', label), el('div', 'echo-msg-content', body));
        get('echo-messages')?.append(message);
    }
    echoMessage('user', 'Вы', 'Проверь изометрическую сцену и создай HTML-отчёт.');
    echoMessage('assistant', 'Э.Х.О', 'Сцена загружена. Сравнение кадров завершено. HTML-отчёт доступен в терминале.');
    on('echo-send', () => {
        const field = get('echo-input');
        if (!field.value.trim()) return;
        echoMessage('user', 'Вы', field.value.trim());
        field.value = '';
        echoMessage('assistant', 'Э.Х.О · Демо', 'Сообщение показано локально.');
    });

    const chatTitles = ['Команда проекта', 'Проверка артефактов', 'Дизайн и интерфейс'];
    const messages = [
        ['10:42', 'Анна', 'Сравнение готово. Проверь, как читается вывод на стеклянном фоне.'],
        ['10:44', 'Илья', 'Верхняя панель, список сессий и окно терминала теперь в одном стиле.'],
        ['10:45', 'Анна', 'Посмотрим вместе на встрече?'],
    ];
    for (const [badge, count] of [['tg-unread-badge', '2'], ['vk-unread-badge', '1'], ['b24-unread-badge', '3'], ['trk-running-badge', '1']]) {
        set(badge, count);
        show(badge);
    }
    for (const prefix of ['tg', 'vk', 'b24']) {
        const log = get(prefix + '-log');
        if (!log) continue;
        const list = get(prefix + '-dialog-list');
        set(prefix + '-self-user', 'demo.user');
        set(prefix + '-nodes-title', '// 3 DIALOGS');
        set(prefix + '-mode', 'DEMO');
        set(prefix + '-lat', '18ms');
        set(prefix + '-status-right', 'Демонстрация');
        const rows = chatTitles.map((title, index) => {
            const row = el('li', prefix + '-dialog');
            row.tabIndex = 0;
            row.setAttribute('role', 'button');
            const name = el('span', prefix + '-dialog-name');
            name.append(el('span', prefix + '-dialog-title', title));
            row.append(name);
            if (index === 0) row.append(el('span', prefix + '-dialog-unread', '2'));
            row.addEventListener('click', () => selectChat(index));
            row.addEventListener('keydown', (event) => {
                if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); selectChat(index); }
            });
            list?.append(row);
            return row;
        });
        const lineTag = log.tagName === 'UL' ? 'li' : 'div';
        function appendLine(time, name, content, meeting = false) {
            const line = el(lineTag, prefix + '-line');
            const body = el('span', prefix + '-line-body');
            body.append(el('span', prefix + '-line-text', content));
            line.append(el('span', prefix + '-line-time', '[' + time + '] '), el('span', prefix + '-line-nick', name + ' '), body);
            if (meeting) {
                const actionClass = prefix === 'b24' ? 'b24-line-btn' : prefix + '-meet-btn';
                const open = button('↗ Встреча', 'meet-btn ' + actionClass, () => openMeeting());
                const actions = el('span', prefix + '-line-actions');
                actions.append(open);
                line.dataset.meetPinned = '';
                line.append(actions);
            }
            log.append(line);
        }
        function selectChat(index) {
            rows.forEach((row, i) => {
                row.classList.toggle('active', i === index);
                row.setAttribute('aria-pressed', String(i === index));
            });
            set(prefix + '-session-head', 'SESSION ▸ ' + chatTitles[index]);
            set(prefix + '-analysis-target', chatTitles[index]);
            const spacer = el(lineTag, prefix + '-log-spacer');
            spacer.setAttribute('aria-hidden', 'true');
            log.replaceChildren(spacer);
            messages.forEach((message, i) => appendLine(...message, i === messages.length - 1));
        }
        selectChat(0);
        const form = get(prefix + '-prompt');
        form?.addEventListener('submit', (event) => {
            event.preventDefault();
            const field = get(prefix + '-input');
            if (!field?.value.trim()) return;
            appendLine('10:46', 'Вы · демо', field.value.trim());
            field.value = '';
            log.scrollTop = log.scrollHeight;
        });
        on(prefix + '-analysis-toggle', () => show(prefix + '-analysis'));
        on(prefix + '-analysis-close', () => show(prefix + '-analysis', false));
        on(prefix + '-analysis-start', () => set(prefix + '-analysis-out', 'Демонстрация · 3 сообщения, 1 встреча. Отправка агенту отключена.'));
        for (const selected of ['run', 'ctx']) {
            on(prefix + '-analysis-tab-' + selected, () => {
                for (const tab of ['run', 'ctx']) {
                    show(prefix + '-analysis-pane-' + tab, selected === tab);
                    get(prefix + '-analysis-tab-' + tab)?.setAttribute('aria-selected', String(selected === tab));
                }
            });
        }
    }
    const meeting = el('dialog', 'demo-meeting');
    meeting.setAttribute('aria-labelledby', 'demo-meeting-title');
    const meetingTitle = el('h2', '', 'Встреча');
    meetingTitle.id = 'demo-meeting-title';
    meeting.append(meetingTitle, el('p', '', 'Проверка оформления терминала · 10:45'), el('p', '', 'Ссылка и запись показаны для примера.'), button('Закрыть', '', () => meeting.close()));
    document.body.append(meeting);
    function openMeeting() { meeting.showModal(); }

    get('trk-lists')?.append(el('li', 'trk-nav', '~/forge-main'));
    get('trk-tags')?.append(button('#glass', 'trk-tag'), button('#verification', 'trk-tag'));
    set('trk-dir-today-count', '4');
    set('trk-conn', 'DEMO');
    set('trk-store', '● 1 TIMER · GLOBAL STORE');
    function trackerList() {
        const section = el('div', 'demo-tracker-list');
        demoTitles.forEach((title, index) => {
            const row = el('div', 'trk-item' + (index === 3 ? ' done' : ''));
            const open = button(title, 'trk-item-title', () => {
                set('trk-modal-node', title);
                set('trk-modal-body', 'Проверка оформления · #glass #verification');
                show('trk-modal');
            });
            row.append(el('span', 'trk-item-box', index === 3 ? '✓' : '□'), open, el('span', 'trk-item-when', 'Сегодня'), el('span', 'trk-item-time', '00:12'));
            section.append(row);
        });
        return section;
    }
    const trackerContent = get('trk-content');
    trackerContent?.append(trackerList());
    function trackerMode(mode) {
        if (!trackerContent) return;
        const cards = el('div', 'demo-tracker-board');
        if (mode === 'kanban') cards.append(taskColumn('OPEN', 'open', [0, 1]), taskColumn('DOING', 'in_progress', [2]), taskColumn('DONE', 'closed', [3]));
        const report = el('div', 'demo-tracker-list', 'forge-main · 4 задачи · 48 минут');
        const views = { list: trackerList, kanban: () => cards, gantt: timeline, report: () => report };
        if (!views[mode]) return;
        trackerContent.replaceChildren(views[mode]());
        show('trk-gantt-nav', mode === 'gantt');
        show('trk-report-nav', mode === 'report');
        for (const control of get('trk-modes').children) control.classList.toggle('active', control.dataset.mode === mode);
    }
    get('trk-modes')?.addEventListener('click', (event) => trackerMode(event.target.dataset.mode));
    get('trk-sidebar')?.querySelector('[data-mode="report"]')?.addEventListener('click', () => trackerMode('report'));
    for (const id of ['trk-modal-close', 'trk-modal-save', 'trk-modal-delete', 'trk-modal-done']) on(id, () => show('trk-modal', false));
    on('trk-modal-push', () => { set('trk-push-node', 'Проверить изометрическую сцену'); show('trk-push'); });
    for (const id of ['trk-push-close', 'trk-push-cancel', 'trk-push-ok']) on(id, () => show('trk-push', false));

    const sites = get('sites-view');
    if (sites) {
        sites.classList.add('sites-workbench');
        const tabs = el('div', 'sites-tabs');
        tabs.append(button('Forge preview', 'active'), button('+', ''));
        const address = el('form', 'sites-address');
        const field = el('input');
        field.type = 'url';
        field.value = 'http://localhost:3000/';
        field.setAttribute('aria-label', 'Адрес сайта');
        address.append(button('←', ''), button('→', ''), button('↻', ''), field, button('Открыть', ''));
        const tools = el('div', 'sites-tools');
        const modes = ['Просмотр', 'Выбрать', 'Переместить', 'Переставить', 'Область'];
        for (const label of modes) tools.append(button(label, label === 'Просмотр' ? 'active' : '', (event) => {
            for (const item of tools.querySelectorAll('button')) item.classList.toggle('active', item === event.currentTarget);
        }));
        tools.append(button('↶', ''), button('↷', ''), button('Сбросить макет', ''), button('Сохранённые задания', ''));
        const layout = el('div', 'sites-layout');
        const canvas = el('div', 'sites-canvas');
        const sample = el('div', 'demo-sites-sample');
        sample.append(el('small', '', 'FORGE PREVIEW'), el('h2', '', 'Проверка сцены'), el('p', '', 'Предпросмотр сайта в рабочей области Forge.'));
        canvas.append(sample);
        const inspector = el('aside', 'sites-inspector');
        const comment = el('textarea', 'sites-comment');
        comment.placeholder = 'Что агент должен сделать с выбранным элементом?';
        comment.setAttribute('aria-label', 'Задание агенту');
        inspector.append(el('h3', '', 'Элемент не выбран'), el('p', 'sites-selection-detail', 'Выберите элемент на сайте или отметьте область.'), comment,
            button('Отправить агенту', 'sites-send'), el('h3', '', 'Правки'), el('h3', '', 'История заданий'));
        layout.append(canvas, inspector);
        sites.append(tabs, address, tools, el('div', 'sites-origin', 'Локальная сессия · forge-main'), layout);
    }

    const screensaver = get('ss-stage');
    if (screensaver) {
        const scene = el('pre', 'ss-screen demo-tavern-scene', [
            '╔════════════════════════════════════════════════════════════╗',
            '║  ┌──────────┐      .      ТАВЕРНА       .       ┌──────┐  ║',
            '║  │    ☾     │      |   СЛОМАННЫЙ БИЛД    |       │      │  ║',
            '║  │  ⋆    ⋆  │     [*]                  [*]      │      │  ║',
            '║  └──────────┘                                  ├──────┤  ║',
            '║       __                                __      │  /\\  │  ║',
            '║      [__]   .-.          .-.           [__]     │ /  \\ │  ║',
            '║       ||   (o o)        (o o)           ||      │  ^^  │  ║',
            '║           /( v )\\      /( v )\\    __            ├──────┤  ║',
            '║        ___\\___/________\\___/____[__]___         └──────┘  ║',
            '║       /________________________________\\                   ║',
            '║          |  |              |  |              __            ║',
            '╚════════════════════════════════════════════════════════════╝',
        ].join('\n'));
        scene.setAttribute('aria-label', 'Демонстрационная ASCII-сцена таверны');
        const note = el('span', 'demo-screensaver-note', 'За зелёный билд!');
        note.setAttribute('aria-live', 'polite');
        const toast = button('Поднять кружку', 'ss-back', () => { note.textContent = '🍺 За читаемый терминал!'; });
        screensaver.append(note, scene, toast);
        const hint = get('screensaver')?.querySelector('.ss-hint');
        if (hint) hint.textContent = 'Демо-сцена';
    }
    for (const id of Object.keys(panels)) {
        if (id === 'terminal') continue;
        get(id)?.addEventListener('submit', (event) => event.preventDefault());
    }
})();
