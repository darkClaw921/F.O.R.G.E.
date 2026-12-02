const paths = /(?:^|[\s([{<=>":'\x60│║])(?<path>(?:\.\/)?(?<root>\.artifacts|build\/verification)\/(?<file>[^\s<>"'\x60()[\]{}│║\\]+?\.html?))(?=$|[\s)\]}>":',;!?\x60│║]|\.(?:$|\s))/giu;
const maxWrappedRows = 32;

// The string indices from RegExp count UTF-16 units; xterm coordinates count cells.
function cellAt(rows, offset) {
    for (const { line, index, length } of rows) {
        if (offset >= length) {
            offset -= length;
            continue;
        }
        for (let column = 0; column < line.length; column++) {
            const cell = line.getCell(column);
            const width = cell.getWidth();
            if (!width) continue;
            offset -= cell.getChars().length || 1;
            if (offset < 0) return { x: column + width, y: index + 1 };
        }
    }
    return undefined;
}

export function findArtifactLinks(buffer, row) {
    let first = row;
    while (first > 0 && row - first < maxWrappedRows && buffer.getLine(first)?.isWrapped) first--;

    let text = '';
    let last = first;
    const rows = [];
    for (let index = first; index < buffer.length && index <= row + maxWrappedRows; index++) {
        const line = buffer.getLine(index);
        if (!line || (index > first && !line.isWrapped)) break;
        const part = line.translateToString(true);
        rows.push({ line, index, length: part.length });
        text += part;
        last = index;
    }

    const links = [];
    for (const match of text.matchAll(paths)) {
        const { path, root, file } = match.groups;
        if (root !== '.artifacts' && root !== 'build/verification') continue;
        if (file.split('/').some((segment) => !segment || segment.startsWith('.'))) continue;
        const startOffset = match.index + match[0].length - path.length;
        const start = cellAt(rows, startOffset);
        const end = cellAt(rows, startOffset + path.length - 1);
        if (start && end) links.push({ path: `${root}/${file}`, range: { start, end } });
    }
    return { links, last };
}

export async function openArtifactPreview(apiFetch, { session, origin }, path) {
    // This must run before awaiting the API so that mobile popup blockers allow the tab.
    const tab = window.open('about:blank', '_blank');
    if (!tab) {
        window.alert('Разрешите открытие новой вкладки для просмотра отчёта.');
        return;
    }
    tab.opener = null;
    try {
        const response = await apiFetch('/api/terminal/artifacts/preview', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ session, path }),
        }, origin);
        if (!response.ok) {
            throw new Error(response.status === 404 ? 'файл не найден' : `HTTP ${response.status}`);
        }
        const { url } = await response.json();
        const target = new URL(url, window.location.origin);
        if (target.origin !== window.location.origin || !target.pathname.startsWith('/terminal-preview/')) {
            throw new Error('некорректный адрес отчёта');
        }
        tab.location.replace(target.href);
    } catch (error) {
        tab.close();
        window.alert(`Не удалось открыть отчёт: ${error.message}`);
    }
}

export function registerArtifactLinks(term, getContext, open) {
    const screen = term.element.querySelector('.xterm-screen');
    const overlay = document.createElement('div');
    overlay.style.cssText = 'position:absolute;inset:0;z-index:6;pointer-events:none;overflow:hidden;';
    screen.append(overlay);

    const activate = (context, path) => {
        const active = getContext();
        if (active?.session === context.session && active.origin === context.origin) open(context, path);
    };

    term.registerLinkProvider({
        provideLinks(row, callback) {
            const context = getContext();
            if (!context) return callback(undefined);
            const { links } = findArtifactLinks(term.buffer.active, row - 1);
            const matching = links.filter(({ range }) => range.start.y <= row && range.end.y >= row)
                .map(({ path, range }) => ({
                    text: path,
                    range,
                    activate: () => activate(context, path),
                }));
            callback(matching.length ? matching : undefined);
        },
    });

    const icons = new Map();
    let frame;
    function updateIcons() {
        frame = undefined;
        const context = getContext();
        const buffer = term.buffer.active;
        const top = buffer.viewportY;
        const bottom = top + term.rows;
        const visible = new Set();
        const width = screen.clientWidth / term.cols;
        const height = screen.clientHeight / term.rows;
        if (context && width > 0 && height > 0) {
            for (let row = top; row < bottom;) {
                const { links, last } = findArtifactLinks(buffer, row);
                row = last + 1;
                for (const { path, range: { end } } of links) {
                    const y = end.y - 1;
                    if (y < top || y >= bottom) continue;
                    const key = JSON.stringify([context.session, context.origin, path, end.x, y - top]);
                    visible.add(key);
                    let icon = icons.get(key);
                    if (!icon) {
                        icon = document.createElement('button');
                        icon.type = 'button';
                        icon.textContent = '↗';
                        icon.title = `Открыть в браузере: ${path}`;
                        icon.setAttribute('aria-label', icon.title);
                        icon.style.cssText = 'position:absolute;pointer-events:auto;cursor:pointer;border:0;'
                            + 'padding:0;color:#93c5fd;background:#1e293b;border-radius:3px;'
                            + 'font-family:system-ui,sans-serif;font-weight:700;';
                        for (const event of ['mousedown', 'mouseup', 'dblclick']) {
                            icon.addEventListener(event, (event) => event.stopPropagation());
                        }
                        icon.addEventListener('click', () => activate(context, path));
                        icons.set(key, icon);
                        overlay.append(icon);
                    }
                    const cell = buffer.getLine(y)?.getCell(end.x);
                    const adjacent = end.x < term.cols && !cell?.getChars().trim();
                    const left = adjacent ? end.x * width : end.x * width - width / 2;
                    icon.style.left = `${Math.min(left, screen.clientWidth - width)}px`;
                    icon.style.top = `${(y - top) * height + (adjacent ? 0 : -height / 4)}px`;
                    icon.style.width = `${width}px`;
                    icon.style.height = `${adjacent ? height : height * 0.75}px`;
                    icon.style.lineHeight = icon.style.height;
                    icon.style.fontSize = `${Math.min(width * 1.25, height * 0.82)}px`;
                }
            }
        }
        for (const [key, icon] of icons) {
            if (visible.has(key)) continue;
            icon.remove();
            icons.delete(key);
        }
    }

    function scheduleIcons() {
        if (frame === undefined) frame = requestAnimationFrame(updateIcons);
    }
    term.onRender(scheduleIcons);
    term.onScroll(scheduleIcons);
    term.onResize(scheduleIcons);
    term.buffer.onBufferChange(scheduleIcons);
    scheduleIcons();

    // xterm prioritizes OSC 8 HTTP links. Give a report path painted as the
    // visible text of such a link the same behavior as a plain-text path.
    return (range) => {
        const context = getContext();
        if (!context || !range) return false;
        const position = ({ x, y }) => y * term.cols + x;
        const { links } = findArtifactLinks(term.buffer.active, range.start.y - 1);
        const match = links.find(({ range: artifact }) =>
            position(artifact.start) <= position(range.start) && position(artifact.end) >= position(range.end));
        if (!match) return false;
        activate(context, match.path);
        return true;
    };
}
