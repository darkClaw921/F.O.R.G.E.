// Managed-browser workbench. Site content remains pixels, never HTML in FORGE.
import * as defaultApi from './api.js';
import { createSiteMotion, resumeSitesVisibility } from './motion.js';
import { createFramePresenter } from './frame.js';
import { submitSiteAddress } from './address.js';
import { state } from '../core/state.js';
import { withServerParam, parseGlobalId } from '../core/api.js';
import { withWsToken } from '../core/auth.js';
import { EDIT_FIELDS, siteUrl, pagePoint, regionBetween, changeLabel, dirtyPreview, originLabel } from './model.js';

function node(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
}
function button(text, title, click) {
    const el = node('button', '', text); el.type = 'button'; el.title = title || text;
    el.addEventListener('click', click); return el;
}

/** Mount an isolated editor instance. Dependencies are injectable for real DOM fixtures. */
export function createSitesView(container, { api = defaultApi, Socket = WebSocket, confirm = (message) => window.confirm(message), wsToken = withWsToken, getContext = () => ({}), getContexts = () => [] } = {}) {
    if (!container) throw new Error('Не найден контейнер вкладки «Сайты».');
    const local = { previews: new Map(), origins: new Map(), comments: new Map(), active: null, visible: false, destroyed: false, socket: null, reconnect: null, generation: 0, mode: 'browse', width: 1280, height: 800, pointer: null, selectedRevision: 0, opening: false, pressedKeys: new Map(), dirtyFlags: new Map(), frameSequence: 0, frameReady: false, awaitingFrame: false, frameDeadline: null, frameError: '' };
    container.classList.add('sites-workbench');
    const tabs = node('div', 'sites-tabs'); tabs.setAttribute('aria-label', 'Открытые сайты');
    const addressForm = node('form', 'sites-address');
    // siteUrl accepts host:port and supplies the scheme; native URL validation runs before submit.
    addressForm.noValidate = true;
    const address = node('input'); address.type = 'url'; address.placeholder = 'http://localhost:3000'; address.setAttribute('aria-label', 'Адрес сайта');
    const back = button('←', 'Назад', () => navigateAction('back'));
    const forward = button('→', 'Вперёд', () => navigateAction('forward'));
    const reload = button('↻', 'Обновить сайт', () => navigateAction('reload'));
    const go = button('Открыть', 'Перейти по адресу', () => {}); go.type = 'submit';
    addressForm.append(back, forward, reload, address, go);
    const toolbar = node('div', 'sites-tools');
    const modeButtons = new Map();
    for (const [key, label] of [['browse', 'Просмотр'], ['select', 'Выбрать'], ['free', 'Переместить'], ['reorder', 'Переставить'], ['region', 'Область']]) {
        const b = button(label, label, () => setMode(key)); b.dataset.mode = key; modeButtons.set(key, b); toolbar.append(b);
    }
    const undo = button('↶', 'Отменить правку', () => act({ type: 'undo' }));
    const redo = button('↷', 'Повторить правку', () => act({ type: 'redo' }));
    const reset = button('Сбросить макет', '', async () => { if (confirm('Сбросить визуальные правки? Комментарий останется.')) await act({ type: 'reset' }); });
    toolbar.append(undo, redo, reset);
    const viewport = node('select'); viewport.setAttribute('aria-label', 'Размер сайта');
    for (const [value, text] of [['1280x800', '1280 × 800'], ['1440x900', '1440 × 900'], ['390x844', '390 × 844']]) { const option = node('option', '', text); option.value = value; viewport.append(option); }
    viewport.addEventListener('change', () => { [local.width, local.height] = viewport.value.split('x').map(Number); void act({ type: 'viewport', width: local.width, height: local.height }); });
    toolbar.append(viewport);
    const archive = node('section', 'sites-archive'); archive.hidden = true;
    toolbar.append(button('Сохранённые задания', '', async () => {
        if (!archive.hidden) { archive.hidden = true; return; }
        archive.hidden = false; archive.textContent = 'Загрузка истории…';
        try {
            const data = await api.listHistory(local.origins.get(local.active));
            if (local.destroyed) return; archive.replaceChildren(node('h3', '', 'Сохранённые задания'));
            for (const p of Array.isArray(data) ? data : data?.previews || []) {
                const item = node('article', 'sites-history-item'); item.append(node('strong', '', p.title || p.url || 'Сайт'), node('p', 'sites-muted', originLabel(p.origin)));
                for (const batch of p.history || []) item.append(node('p', '', batch.comment || `${batch.changes?.length || 0} визуальных правок`));
                if (p.changes?.length) item.append(node('p', '', `Несохранённый макет: ${p.changes.length} правок`));
                archive.append(item);
            }
            if (archive.children.length === 1) archive.append(node('p', 'sites-muted', 'Сохранённых заданий пока нет.'));
        } catch (error) { archive.textContent = error.message; }
    }));
    const origin = node('div', 'sites-origin');
    const message = node('div', 'sites-message'); message.setAttribute('role', 'status');
    const pending = node('div', 'sites-pending'); pending.hidden = true;
    pending.append(node('span', '', 'Агент завершил задачу. Обновление отложено, чтобы сохранить ваш макет.'), button('Показать результат', '', () => navigateAction('reload')));
    const layout = node('div', 'sites-layout');
    const canvas = node('div', 'sites-canvas');
    const empty = node('div', 'sites-empty', 'Откройте ссылку из терминала агента. Выберите элемент, покажите нужные изменения и отправьте задание.');
    const stage = node('div', 'sites-stage'); stage.tabIndex = 0; stage.setAttribute('role', 'application'); stage.setAttribute('aria-label', 'Сайт: клавиатура, мышь и выбор элементов'); stage.hidden = true;
    const image = node('canvas', 'sites-frame'); image.width = local.width; image.height = local.height; image.setAttribute('role', 'img'); image.setAttribute('aria-label', 'Предпросмотр сайта');
    const overlay = node('div', 'sites-selection'); overlay.hidden = true;
    const dragBox = node('div', 'sites-drag-box'); dragBox.hidden = true; const dragLabel = node('span', 'sites-drag-label'); dragBox.append(dragLabel);
    stage.append(image, overlay, dragBox); canvas.append(empty, stage);
    const motionStatus = node('div', 'sites-motion-status'); motionStatus.setAttribute('role', 'status'); motionStatus.setAttribute('aria-live', 'polite'); motionStatus.hidden = true;
    const motion = createSiteMotion(stage, { onStatus(text, phase) { motionStatus.textContent = text; motionStatus.dataset.phase = phase; motionStatus.hidden = !text; } });
    const framePresenter = createFramePresenter(image, {
        onFrame(frame) {
            motion.frame(frame.id, frame.sequence);
            if (!local.frameReady || local.awaitingFrame || local.frameError) {
                local.frameReady = true; local.awaitingFrame = false; local.frameError = ''; clearTimeout(local.frameDeadline); local.frameDeadline = null;
                renderPreview(); say('Сайт подключён.');
            }
        },
        onError() { frameUnavailable('Не удалось показать изображение сайта.'); },
        isCurrent(frame) { return !local.destroyed && frame.id === local.active && frame.generation === local.generation; },
    });
    const inspector = node('aside', 'sites-inspector');
    const selectionTitle = node('h3', '', 'Элемент не выбран');
    const selectionDetail = node('p', 'sites-selection-detail', 'Нажмите «Выбрать», затем укажите элемент на сайте. Для canvas и недоступных элементов используйте «Область».');
    const properties = node('form', 'sites-properties');
    const fields = new Map();
    for (const [key, label, type] of EDIT_FIELDS) {
        const row = node('label', 'sites-property'); row.append(node('span', '', label));
        const input = node(type === 'textarea' ? 'textarea' : 'input'); input.name = key; input.setAttribute('aria-label', label); input.disabled = true;
        if (type !== 'textarea') input.type = 'text';
        const apply = button('✓', `Применить: ${label}`, () => applyProperty(key)); apply.disabled = true; row.append(input, apply); properties.append(row); fields.set(key, { input, apply });
    }
    properties.addEventListener('submit', (event) => event.preventDefault());
    const changeTitle = node('h3', '', 'Правки');
    const changes = node('div', 'sites-changes');
    const comment = node('textarea', 'sites-comment'); comment.placeholder = 'Что агент должен сделать с выбранным элементом?'; comment.setAttribute('aria-label', 'Задание агенту'); comment.maxLength = 12000;
    const send = button('Отправить агенту', '', sendCurrent); send.className = 'sites-send';
    const historyTitle = node('h3', '', 'История заданий');
    const history = node('div', 'sites-history');
    inspector.append(selectionTitle, selectionDetail, comment, send, motionStatus, properties, changeTitle, changes, historyTitle, history);
    layout.append(canvas, inspector);
    container.replaceChildren(tabs, addressForm, toolbar, origin, message, pending, archive, layout);
    let loadingList = null;

    const preview = () => local.previews.get(local.active);
    const commentOf = (id = local.active) => local.comments.get(id) || '';
    const say = (text, error = false) => { message.textContent = text || ''; message.classList.toggle('is-error', error); };
    function stashComment(id, text) {
        local.comments.set(id, text);
        try { sessionStorage.setItem(`forge.sites.comment.${id}`, text); } catch { /* storage can be disabled */ }
    }
    function remember(p) {
        if (!p?.id) return;
        local.previews.set(p.id, p);
        if (!local.comments.has(p.id)) { try { local.comments.set(p.id, sessionStorage.getItem(`forge.sites.comment.${p.id}`) || ''); } catch { local.comments.set(p.id, ''); } }
    }
    function update(p) {
        const previous = local.previews.get(p?.id);
        // Frames received before completion must not satisfy the post-completion image fence.
        if (p?.id === local.active && p.history?.some((batch) => batch.status === 'completed' && previous?.history?.find((old) => old.id === batch.id)?.status !== 'completed')) framePresenter.clear();
        remember(p); motion.update(p); renderTabs(); if (p?.id === local.active) renderPreview();
    }
    function setMode(mode) {
        local.mode = mode; modeButtons.forEach((b, key) => b.setAttribute('aria-pressed', String(key === mode)));
        stage.dataset.mode = mode; paintSelection();
        if (mode !== 'browse') say(mode === 'region' ? 'Обведите область сайта и добавьте комментарий.' : ['free', 'reorder'].includes(mode) ? 'Перетащите элемент. Изменения пока действуют только в макете.' : 'Нажмите на элемент сайта.');
    }
    function renderTabs() {
        tabs.replaceChildren();
        for (const p of local.previews.values()) {
            const item = node('div', 'sites-tab'); item.classList.toggle('is-active', p.id === local.active);
            const tab = button(p.title || p.url || 'Сайт', originLabel(p.origin), () => activate(p.id));
            const close = button('×', 'Закрыть предпросмотр', () => closeSite(p.id));
            item.append(tab, close); tabs.append(item);
        }
    }
    function paintSelection() {
        const rect = preview()?.selected?.rect;
        overlay.hidden = !rect || local.mode === 'browse';
        if (rect) Object.assign(overlay.style, { left: `${rect.x / local.width * 100}%`, top: `${rect.y / local.height * 100}%`, width: `${rect.width / local.width * 100}%`, height: `${rect.height / local.height * 100}%` });
    }
    function renderPreview() {
        const p = preview();
        address.disabled = false; back.disabled = !p; forward.disabled = !p; reload.disabled = !p; viewport.disabled = !p;
        toolbar.querySelectorAll('[data-mode]').forEach((b) => { b.disabled = !p; });
        origin.textContent = originLabel(p?.origin);
        pending.hidden = !p?.pending_reload;
        empty.hidden = !!p && local.frameReady; stage.hidden = !p || !local.frameReady;
        empty.textContent = p ? (local.frameError || 'Загружаю изображение сайта…') : 'Вставьте адрес сайта сверху и нажмите «Открыть». Выберите элемент, покажите нужные изменения и отправьте задание.';
        undo.disabled = !p?.changes?.length; redo.disabled = !p; reset.disabled = !p?.changes?.length;
        if (!p) { changes.replaceChildren(); history.replaceChildren(); }
        if (p && document.activeElement !== address) address.value = p.url || '';
        if (document.activeElement !== comment) comment.value = commentOf();
        comment.disabled = !p; send.disabled = !p || (!p.selected && !dirtyPreview(p, commentOf()));
        const selected = p?.selected;
        selectionTitle.textContent = selected ? (selected.region ? 'Область сайта' : selected.tag || 'Элемент') : 'Элемент не выбран';
        selectionDetail.textContent = selected ? `${selected.selector || 'Выделенная область'}${selected.frame_url ? `\n${selected.frame_url}` : ''}` : 'Нажмите «Выбрать», затем укажите элемент на сайте. Для canvas и недоступных элементов используйте «Область».';
        for (const [key, field] of fields) {
            field.input.disabled = !selected || !!selected.region; field.apply.disabled = field.input.disabled;
            if (document.activeElement !== field.input) field.input.value = selected ? (key === 'text' ? selected.text || '' : selected.styles?.[key] || '') : '';
        }
        changes.replaceChildren();
        for (const change of p?.changes || []) {
            const row = node('div', 'sites-change'); row.append(node('span', '', changeLabel(change)));
            row.append(button('×', 'Удалить правку', () => act({ type: 'remove_change', id: change.id }))); changes.append(row);
        }
        if (!p?.changes?.length) changes.append(node('p', 'sites-muted', 'Визуальных правок пока нет. Можно отправить только выбранный элемент и комментарий.'));
        history.replaceChildren();
        for (const batch of [...(p?.history || [])].reverse()) {
            const row = node('div', 'sites-history-item');
            const labels = { pending: 'Ожидает отправки', sent: 'Передано агенту', completed: 'Завершено' };
            row.append(node('strong', '', labels[batch.status] || batch.status), node('p', '', batch.comment || 'Визуальные правки'));
            if (batch.reason) row.append(node('p', 'sites-muted', batch.reason));
            if (batch.status === 'pending') row.append(button('Повторить отправку', '', () => sendCurrent({ retry: batch })));
            history.append(row);
        }
        if (p?.error) say(p.error, true);
        paintSelection();
    }
    async function act(action, id = local.active) {
        if (!id || local.destroyed) return null;
        if (['navigate', 'back', 'forward', 'viewport', 'edit', 'move', 'undo', 'redo', 'reset'].includes(action.type)) motion.invalidate(id);
        try {
            const result = await api.action(parseGlobalId(id).id, action, local.origins.get(id));
            if (local.destroyed) return null;
            if (result?.id && result?.origin) update({ ...result, id });
            else if (result?.selector || result?.region) { const p = local.previews.get(id); if (p) update({ ...p, selected: result }); }
            return result;
        } catch (error) { if (id === local.active) say(error.message, true); return null; }
    }
    async function applyProperty(key) {
        const p = preview(); if (!p?.selected || p.selected.region) return;
        await act({ type: 'edit', property: key, value: fields.get(key).input.value }, p.id);
    }
    function socketAction(action) {
        if (local.socket?.readyState === 1) { local.socket.send(JSON.stringify(action)); return true; }
        say('Соединение с сайтом восстанавливается. Действие не отправлено.', true); return false;
    }
    function disconnect() {
        if (local.socket?.readyState === 1) for (const [code, key] of local.pressedKeys) local.socket.send(JSON.stringify({ type: 'key', key, code, event: 'keyUp' }));
        local.pressedKeys.clear();
        ++local.generation; framePresenter.clear(); clearTimeout(local.frameDeadline); local.frameDeadline = null; clearTimeout(local.reconnect); local.reconnect = null;
        if (local.socket) { local.socket.onclose = null; local.socket.close(); local.socket = null; }
    }
    function frameUnavailable(text) {
        if (local.frameError || !local.visible || local.destroyed || document.hidden) return;
        clearTimeout(local.frameDeadline); local.frameDeadline = null;
        local.frameError = text; renderPreview(); say(`${text} `, true);
        message.append(button('Повторить подключение', '', () => connect()));
    }
    function connect() {
        disconnect();
        const id = local.active;
        if (!id || !local.visible || local.destroyed || document.hidden) return;
        const generation = local.generation;
        local.awaitingFrame = true; local.frameError = ''; renderPreview();
        const url = new URL(withServerParam(`/ws/sites/${encodeURIComponent(parseGlobalId(id).id)}`, local.origins.get(id)), location.href); url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
        const ws = new Socket(wsToken(url.href)); local.socket = ws;
        ws.onopen = () => { if (generation === local.generation) {
            ws.send(JSON.stringify({ type: 'visible', visible: true })); say('Получаю изображение сайта…');
            local.frameDeadline = setTimeout(() => { if (generation === local.generation && local.awaitingFrame) frameUnavailable('Сайт не прислал изображение.'); }, 8000);
        } };
        ws.onmessage = (event) => {
            if (generation !== local.generation || local.active !== id) return;
            let data; try { data = JSON.parse(event.data); } catch { return; }
            if (data.type === 'frame' && typeof data.data === 'string' && data.data.length < 12000000) {
                if (data.width > 0 && data.height > 0) { if (local.width !== data.width || local.height !== data.height) motion.invalidate(id); local.width = data.width; local.height = data.height; }
                void framePresenter.show({ id, generation, sequence: ++local.frameSequence, source: `data:image/jpeg;base64,${data.data}` }); paintSelection();
            } else if (data.type === 'state') update({ ...data.preview, id });
            else if (data.type === 'selection') { const p = preview(); if (p) update({ ...p, selected: data.element }); }
            else if (data.type === 'error') { motion.fail(id); say(data.message || 'Не удалось выполнить действие.', true); }
        };
        ws.onclose = () => {
            if (generation !== local.generation) return;
            clearTimeout(local.frameDeadline); local.frameDeadline = null;
            local.socket = null; motion.invalidate(id); say('Связь с сайтом потеряна. Переподключение…', true);
            if (local.visible && !document.hidden && !local.destroyed) local.reconnect = setTimeout(connect, 1500);
        };
        ws.onerror = () => say('Не удалось подключиться к сайту.', true);
    }
    async function activate(id) {
        if (id === local.active) return;
        const old = local.active;
        if (old) void act({ type: 'visible', visible: false }, old);
        disconnect(); local.active = id; local.frameReady = false; local.awaitingFrame = false; local.frameError = ''; framePresenter.clear(); motion.activate(id); setMode('browse'); renderTabs(); renderPreview(); connect();
    }
    async function load() {
        if (loadingList) return loadingList;
        loadingList = (async () => {
            try {
                const list = await api.listPreviews(); if (local.destroyed) return;
                for (const p of Array.isArray(list) ? list : list?.previews || []) { remember(p); motion.update(p); }
                renderTabs(); if (!local.active && local.previews.size) await activate(local.previews.keys().next().value); else renderPreview();
            } catch (error) { say(error.message, true); }
        })().finally(() => { loadingList = null; });
        return loadingList;
    }
    async function open(url, options = {}) {
        const session = parseGlobalId(options.session).id;
        const server = options.origin && options.origin !== 'local' ? options.origin : undefined;
        if (!session) throw new Error('Сначала выберите сессию агента в терминале.');
        const body = { url: siteUrl(url), session, ...(server ? { server } : {}), ...(options.pane_id ? { pane_id: options.pane_id } : {}) };
        if (local.opening) return null;
        local.opening = true; say('Открываю сайт…');
        try {
            let p;
            try { p = await api.openPreview(body); } catch (error) {
                if (error.status === 409 && error.panes?.length) { choosePane(body, error.panes); return null; }
                throw error;
            }
            if (server) p = { ...p, id: `${server}::${p.id}` }; local.origins.set(p.id, server || 'local'); remember(p); await activate(p.id); if (p.id === local.active && !local.socket) connect(); return p;
        } catch (error) { say(error.message, true); throw error; }
        finally { local.opening = false; }
    }
    function choosePane(body, panes) {
        message.replaceChildren(node('span', '', 'Выберите панель агента, которой принадлежит ссылка: '));
        for (const pane of panes) message.append(button(pane.label || pane.pane_id, originLabel(pane), () => open(body.url, { session: body.session, origin: body.server || 'local', pane_id: pane.pane_id }).catch(() => {})));
    }
    function chooseSession(url) {
        const choices = new Map();
        for (const candidate of getContexts() || []) {
            if (!candidate?.session) continue;
            const context = { session: candidate.session, origin: candidate.origin || 'local' };
            choices.set(JSON.stringify([context.origin, context.session]), { ...context, label: candidate.label });
        }
        if (!choices.size) throw new Error('Нет доступных сессий. Создайте сессию агента слева, затем откройте сайт.');
        message.classList.remove('is-error');
        const select = node('select'); select.setAttribute('aria-label', 'Сессия агента для сайта');
        const placeholder = node('option', '', 'Выберите сессию агента'); placeholder.value = ''; placeholder.disabled = true; placeholder.selected = true; select.append(placeholder);
        const contexts = [...choices.values()];
        for (const [index, context] of contexts.entries()) {
            const option = node('option', '', context.label || `${context.session} · ${context.origin === 'local' ? 'Этот компьютер' : context.origin}`); option.value = String(index); select.append(option);
        }
        const openSelected = button('Открыть сайт', '', () => {
            if (!select.value) return;
            const context = contexts[Number(select.value)];
            if (context) void open(url, context).catch(() => {});
        }); openSelected.disabled = true;
        select.addEventListener('change', () => { openSelected.disabled = !select.value; });
        message.replaceChildren(node('span', '', 'К какому агенту отправлять изменения? '), select, openSelected);
        select.focus();
        return null;
    }
    async function closeSite(id) {
        const p = local.previews.get(id);
        if (dirtyPreview(p, commentOf(id)) && !confirm('Закрыть сайт и удалить несохранённый макет и комментарий?')) return;
        try {
            await api.closePreview(parseGlobalId(id).id, local.origins.get(id)); motion.fail(id); local.previews.delete(id); local.comments.delete(id); local.origins.delete(id); local.dirtyFlags.delete(id);
            try { sessionStorage.removeItem(`forge.sites.comment.${id}`); } catch { /* no storage */ }
            if (id === local.active) { disconnect(); local.active = null; await activate(local.previews.keys().next().value || null); }
            renderTabs(); renderPreview();
        } catch (error) { say(error.message, true); }
    }
    async function navigateAction(type, extra = {}) {
        const p = preview(); if (!p) return;
        if (dirtyPreview(p, commentOf()) && !confirm('Обновление страницы сбросит временный макет. Комментарий сохранится. Продолжить?')) return;
        if (type !== 'reload') motion.invalidate(p.id);
        await act({ type, ...extra });
    }
    async function sendCurrent(override) {
        const id = local.active; if (!id) return;
        const retry = override?.retry;
        const text = retry ? retry.comment : commentOf();
        const source = retry || preview();
        const operation = motion.start(id, retry ? null : source, { width: local.width, height: local.height }, local.frameSequence, source?.url || preview()?.url);
        send.disabled = true;
        try {
            const batch = await api.sendBatch(parseGlobalId(id).id, text, local.origins.get(id), retry?.id);
            if (local.destroyed) return;
            motion.sent(operation, batch);
            if (batch.status !== 'pending' && commentOf(id) === text) stashComment(id, '');
            const dirty = !!commentOf(id).trim(); local.dirtyFlags.set(id, dirty); void act({ type: 'draft', dirty }, id);
            const p = await api.getPreview(parseGlobalId(id).id, local.origins.get(id)); update({ ...p, id });
            if (id === local.active) say(batch.status === 'pending' ? batch.reason || 'Задание сохранено и ожидает безопасной отправки.' : 'Задание передано исходной панели агента.');
        } catch (error) { motion.fail(id, operation); if (id === local.active) say(error.message, true); }
        finally { if (!local.destroyed) renderPreview(); }
    }
    addressForm.addEventListener('submit', (event) => { event.preventDefault(); void submitSiteAddress(address.value, { hasPreview: () => !!preview(), getContext, chooseContext: chooseSession, open, navigate: navigateAction }).catch((error) => say(error.message, true)); });
    comment.addEventListener('input', () => { if (!local.active) return; stashComment(local.active, comment.value); send.disabled = !preview(); const dirty = !!comment.value.trim(); if (local.dirtyFlags.get(local.active) !== dirty) { local.dirtyFlags.set(local.active, dirty); void act({ type: 'draft', dirty }); } });
    function point(event) { return pagePoint(event, image.getBoundingClientRect(), local.width, local.height); }
    function inputModifiers(event, fallback = 0) {
        if (!['altKey', 'ctrlKey', 'metaKey', 'shiftKey'].some((key) => typeof event?.[key] === 'boolean')) return fallback;
        return (event.altKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.metaKey ? 4 : 0) | (event.shiftKey ? 8 : 0);
    }
    stage.addEventListener('pointerdown', (event) => {
        if (!preview() || !local.frameReady) return;
        const start = point(event); if (!start) return;
        event.preventDefault(); stage.focus(); try { stage.setPointerCapture?.(event.pointerId); } catch { /* Pointer may have ended during a browser/frame transition. */ }
        const selection = local.mode !== 'browse' && local.mode !== 'region' ? act({ type: 'select', ...start }) : Promise.resolve();
        local.pointer = { start, id: local.active, mode: local.mode, selection, button: event.button === 2 ? 'right' : 'left', modifiers: inputModifiers(event) };
        if (local.mode === 'browse') { motion.invalidate(local.active); socketAction({ type: 'mouse', event: 'mousePressed', ...start, button: local.pointer.button, click_count: event.detail || 1, modifiers: local.pointer.modifiers }); }
    });
    stage.addEventListener('pointermove', (event) => {
        const end = point(event); if (!end) return;
        const drag = local.pointer;
        const modifiers = inputModifiers(event, drag?.modifiers || 0); if (drag) drag.modifiers = modifiers;
        if (local.mode === 'browse') socketAction({ type: 'mouse', event: 'mouseMoved', ...end, button: drag?.button || 'none', modifiers });
        else if (drag && drag.mode === 'region') {
            const rect = regionBetween(drag.start, end); dragBox.hidden = false; dragLabel.textContent = `${Math.round(rect.width)} × ${Math.round(rect.height)}`;
            Object.assign(dragBox.style, { left: `${rect.x / local.width * 100}%`, top: `${rect.y / local.height * 100}%`, width: `${rect.width / local.width * 100}%`, height: `${rect.height / local.height * 100}%` });
        } else if (drag && ['free', 'reorder'].includes(drag.mode)) {
            dragBox.hidden = false; dragLabel.textContent = drag.mode === 'free' ? `${Math.round(end.x-drag.start.x)} / ${Math.round(end.y-drag.start.y)} px` : 'Вставить здесь';
            Object.assign(dragBox.style, { left: `${end.x / local.width * 100}%`, top: `${end.y / local.height * 100}%`, width: '16px', height: drag.mode === 'reorder' ? '3px' : '16px' });
        }
    });
    stage.addEventListener('pointerup', async (event) => {
        const drag = local.pointer; local.pointer = null; dragBox.hidden = true;
        if (!drag) return; const end = point(event); if (!end) return;
        if (drag.mode === 'browse') socketAction({ type: 'mouse', event: 'mouseReleased', ...end, button: drag.button, click_count: event.detail || 1, modifiers: inputModifiers(event, drag.modifiers) });
        else if (drag.mode === 'region') await act({ type: 'region', ...regionBetween(drag.start, end) }, drag.id);
        else if (['free', 'reorder'].includes(drag.mode) && Math.hypot(end.x - drag.start.x, end.y - drag.start.y) > 4) { await drag.selection; if (drag.id === local.active) await act({ type: 'move', x: drag.mode === 'free' ? end.x - drag.start.x : end.x, y: drag.mode === 'free' ? end.y - drag.start.y : end.y, mode: drag.mode }, drag.id); }
    });
    stage.addEventListener('pointercancel', (event) => { if (local.pointer?.mode === 'browse') socketAction({ type: 'mouse', event: 'mouseReleased', ...local.pointer.start, button: local.pointer.button, modifiers: inputModifiers(event, local.pointer.modifiers) }); local.pointer = null; dragBox.hidden = true; });
    stage.addEventListener('contextmenu', (event) => event.preventDefault());
    stage.addEventListener('wheel', (event) => { motion.invalidate(local.active); event.preventDefault(); const p = point(event); if (p) socketAction({ type: 'mouse', event: 'mouseWheel', ...p, button: 'none', delta_x: event.deltaX, delta_y: event.deltaY, modifiers: inputModifiers(event) }); }, { passive: false });
    stage.addEventListener('keydown', (event) => {
        if (local.mode !== 'browse' || event.isComposing) return;
        if ((event.metaKey || event.ctrlKey) && ['v', 'c', 'x'].includes(event.key.toLowerCase())) return;
        motion.invalidate(local.active); event.preventDefault();
        if (event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey) socketAction({ type: 'text', text: event.key });
        else { local.pressedKeys.set(event.code || event.key, event.key); socketAction({ type: 'key', key: event.key, code: event.code, event: 'keyDown', modifiers: (event.altKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.metaKey ? 4 : 0) | (event.shiftKey ? 8 : 0) }); }
    });
    stage.addEventListener('keyup', (event) => { if (local.pressedKeys.delete(event.code || event.key)) socketAction({ type: 'key', key: event.key, code: event.code, event: 'keyUp' }); });
    stage.addEventListener('paste', (event) => { if (local.mode !== 'browse') return; motion.invalidate(local.active); event.preventDefault(); socketAction({ type: 'text', text: (event.clipboardData?.getData('text/plain') || '').slice(0, 12000) }); });
    stage.addEventListener('compositionend', (event) => { if (local.mode === 'browse' && event.data) { motion.invalidate(local.active); socketAction({ type: 'text', text: event.data }); } });
    const resumeVisible = () => resumeSitesVisibility({ load, mayResume: () => local.visible && !document.hidden && !local.destroyed, resume: () => { motion.visible(true); if (!local.socket) connect(); } });
    const onVisibility = () => { if (document.hidden) { motion.visible(false); if (local.active) void act({ type: 'visible', visible: false }); disconnect(); } else if (local.visible) void resumeVisible(); };
    const beforeUnload = (event) => { if ([...local.previews.values()].some((p) => dirtyPreview(p, commentOf(p.id)))) { event.preventDefault(); event.returnValue = ''; } };
    document.addEventListener('visibilitychange', onVisibility); window.addEventListener('beforeunload', beforeUnload);
    setMode('browse'); renderPreview();
    return {
        openSite: open,
        async show() { local.visible = true; await resumeVisible(); if (!preview() && local.visible && !document.hidden && !local.destroyed && !container.contains(document.activeElement)) address.focus(); },
        hide() { local.visible = false; motion.visible(false); if (local.active) void act({ type: 'visible', visible: false }); disconnect(); },
        destroy() { local.destroyed = true; framePresenter.destroy(); motion.destroy(); if (local.active) void api.action(parseGlobalId(local.active).id, { type: 'visible', visible: false }, local.origins.get(local.active)).catch(() => {}); disconnect(); document.removeEventListener('visibilitychange', onVisibility); window.removeEventListener('beforeunload', beforeUnload); container.replaceChildren(); },
    };
}

let singleton;
export function initSites(container = document.getElementById('sites-view')) {
    if (!singleton) { singleton = createSitesView(container, {
        getContext: () => { const parsed = parseGlobalId(state.currentSession); return { session: parsed.id, origin: state.attachWsOrigin || parsed.origin }; },
        getContexts: () => [
            ...(state.sessions || []).map((s) => ({ session: s.name, origin: s.origin || 'local' })),
            ...[...state.remoteSessions].flatMap(([origin, sessions]) => (sessions || []).map((s) => ({ session: s.name, origin }))),
        ],
    }); const destroy = singleton.destroy; singleton.destroy = () => { destroy(); singleton = null; }; }
    return singleton;
}
export async function openSite(url, options = {}) {
    const view = initSites(); await view.show(); return view.openSite(url, options);
}
