const root = document.documentElement;
const styleButtons = [...document.querySelectorAll('[data-theme-option]')];
const demoLayout = document.getElementById('layout');
const sidebarToggle = document.getElementById('btn-sidebar-toggle');
const dock = document.getElementById('cmd-dock');
const dockToggle = document.getElementById('cmd-dock-collapse');
const terminalMount = document.getElementById('demo-xterm');
const reportDialog = document.getElementById('terminal-report-demo');
const sessionList = document.getElementById('session-list');
const windowTabs = document.getElementById('window-tabs');
const windowButtons = [...windowTabs.querySelectorAll('.window-tab')];
const originTabs = document.getElementById('origin-tabs');
const commandBar = document.getElementById('quick-cmd-bar');
const reportPath = 'build/verification/isometric-comparison/comparison.html';
const reportHref = new URL('#terminal-report-demo', location.href).href;

const terminalTheme = () => ({
    background: '#00000000',
    foreground: root.dataset.appearance === 'smoke' ? '#f4efff' : '#d8dee9',
    cursor: '#e8e2f5',
    selectionBackground: '#b5a2f05e'
});

let terminal;
let activeSession = 'forge-main';
let activeWindow = windowButtons[0];
for (const button of styleButtons) {
    button.addEventListener('click', () => {
        root.dataset.appearance = button.dataset.themeOption;
        for (const option of styleButtons) option.setAttribute('aria-pressed', String(option === button));
        if (terminal) terminal.options.theme = terminalTheme();
    });
}
sidebarToggle.addEventListener('click', () => {
    const closed = demoLayout.classList.toggle('sidebar-collapsed');
    sidebarToggle.setAttribute('aria-expanded', String(!closed));
    document.getElementById('sidebar').inert = closed;
});
dockToggle.addEventListener('click', () => {
    const closed = dock.classList.toggle('collapsed');
    dockToggle.setAttribute('aria-expanded', String(!closed));
});
originTabs.addEventListener('click', event => {
    const selected = event.target.closest('.origin-tab');
    if (!selected) return;
    for (const option of originTabs.querySelectorAll('.origin-tab')) {
        option.classList.toggle('active', selected === option);
        option.setAttribute('aria-pressed', String(selected === option));
    }
});
sessionList.addEventListener('click', event => {
    const selected = event.target.closest('[data-session]');
    if (!selected || event.target.closest('button')) return;
    activeSession = selected.dataset.session;
    for (const item of sessionList.querySelectorAll('[data-session]')) item.classList.toggle('active', item === selected);
    document.getElementById('tab-terminal').click();
    renderTerminal();
});
windowTabs.addEventListener('click', event => {
    const selected = event.target.closest('.window-tab');
    if (!selected) return;
    activeWindow = selected;
    for (const option of windowButtons) {
        option.classList.toggle('active', selected === option);
        if (selected === option) option.setAttribute('aria-current', 'page');
        else option.removeAttribute('aria-current');
    }
    renderTerminal();
});

const narrowScreen = matchMedia('(max-width: 768px)');
const updateCommandBar = () => { commandBar.hidden = !narrowScreen.matches; };
narrowScreen.addEventListener('change', updateCommandBar);
updateCommandBar();

function loadLocalScript(path) {
    return new Promise((resolve, reject) => {
        const script = document.createElement('script');
        script.src = assetRoot + path;
        script.onload = resolve;
        script.onerror = reject;
        document.head.append(script);
    });
}

async function showTerminal() {
    await loadLocalScript('vendor/xterm/xterm.min.js');
    await loadLocalScript('vendor/xterm/xterm-addon-fit.min.js');
    const fit = new window.FitAddon.FitAddon();
    terminal = new window.Terminal({
        allowTransparency: true,
        disableStdin: true,
        minimumContrastRatio: 4.5,
        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
        fontSize: 13,
        scrollback: 5000,
        screenReaderMode: true,
        theme: terminalTheme(),
        linkHandler: {
            allowNonHttpProtocols: true,
            activate(_event, uri) {
                if (uri === reportHref) reportDialog.showModal();
            }
        }
    });
    terminal.loadAddon(fit);
    terminal.open(terminalMount);
    fit.fit();
    const refit = () => {
        if (terminalMount.clientWidth && terminalMount.clientHeight) fit.fit();
    };
    new ResizeObserver(refit).observe(terminalMount);
    document.addEventListener('forge-preview-tab', refit);
    renderTerminal();
}

function renderTerminal() {
    if (!terminal) return;
    const ansi = (rgb, value) => '\x1b[38;2;' + rgb + 'm' + value + '\x1b[0m';
    const directory = activeSession.startsWith('forge-') ? '~/forge' : '~/' + activeSession;
    const prompt = ansi('192;169;255', directory) + ' % ';
    terminal.reset();
    if (activeWindow === windowButtons[1]) {
        terminal.write([prompt + 'pwd', directory, '', prompt].join('\r\n'));
        return;
    }
    const done = ansi('154;234;195', '✓');
    const report = '\x1b]8;;' + reportHref + '\x1b\\' +
        '\x1b[4m' + ansi('205;229;255', reportPath + ' ↗') + '\x1b]8;;\x1b\\';

    const lines = [
        prompt + 'git status --short',
        ansi('239;205;148', ' M') + ' tmux-web/static/css/layout.css',
        ansi('154;234;195', '??') + ' build/verification/isometric-comparison/',
        '',
        prompt + 'codex',
        ansi('192;169;255', '╭──────────────────────────────────────────╮'),
        ansi('192;169;255', '│') + '  Codex                                  ' + ansi('192;169;255', '│'),
        ansi('192;169;255', '│') + ('  directory: ' + directory).padEnd(42) + ansi('192;169;255', '│'),
        ansi('192;169;255', '╰──────────────────────────────────────────╯'),
        '',
        ansi('192;169;255', '›') + ' Проверь изометрическую сцену и собери HTML-отчёт.',
        '',
        done + '  Сцена загружена',
        done + '  Кадры сопоставлены',
        done + '  HTML-отчёт готов',
        '',
        '   ' + report,
        '',
        prompt
    ];
    terminal.write(lines.join('\r\n'));
}

showTerminal().catch(() => {
    document.getElementById('terminal-unavailable').hidden = false;
});


document.addEventListener('submit', event => {
    if (event.target.getAttribute('method') !== 'dialog') event.preventDefault();
});
