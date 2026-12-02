// Pure coordinate, URL and change helpers shared by the Sites UI and fixtures.
export function siteUrl(value) {
    const raw = String(value || '').trim();
    const isHostPort = /^[^/\s:]+:\d+(?:[/?#]|$)/.test(raw);
    const url = new URL(!isHostPort && /^[a-z][a-z\d+.-]*:/i.test(raw) ? raw : `http://${raw}`);
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) throw new Error('Введите HTTP или HTTPS адрес без пароля в ссылке.');
    return url.href;
}

export function pagePoint(event, rect, width, height) {
    if (!rect.width || !rect.height) return null;
    return {
        x: Math.max(0, Math.min(width - 1, (event.clientX - rect.left) * width / rect.width)),
        y: Math.max(0, Math.min(height - 1, (event.clientY - rect.top) * height / rect.height)),
    };
}

export function regionBetween(a, b) {
    return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.max(1, Math.abs(a.x - b.x)), height: Math.max(1, Math.abs(a.y - b.y)) };
}

export function changeLabel(change) {
    const labels = { edit: 'Изменение', text: 'Текст', style: 'Стиль', move: 'Перемещение', free: 'Свободное перемещение', reorder: 'Перестановка', region: 'Область' };
    const kind = labels[change.kind] || (change.kind?.startsWith('style:') ? `Стиль ${change.kind.slice(6)}` : change.kind?.startsWith('move:') ? labels[change.kind.slice(5)] : change.kind) || 'Правка';
    const subject = change.element?.selector || change.element?.tag || '';
    return `${kind}${subject ? `: ${subject}` : ''}`;
}

export function dirtyPreview(preview, comment) {
    return !!(preview?.changes?.length || String(comment || '').trim());
}

export function originLabel(origin) {
    return origin ? `${origin.session || 'Сессия'} · ${origin.pane_id || ''}${origin.label ? ` · ${origin.label}` : ''}` : 'Панель агента ещё не выбрана';
}

export const EDIT_FIELDS = [
    ['text', 'Текст', 'textarea'], ['width', 'Ширина', 'text'], ['height', 'Высота', 'text'],
    ['margin', 'Внешний отступ', 'text'], ['padding', 'Внутренний отступ', 'text'],
    ['color', 'Цвет текста', 'text'], ['backgroundColor', 'Цвет фона', 'text'],
    ['fontSize', 'Размер шрифта', 'text'], ['borderRadius', 'Скругление', 'text'],
];
