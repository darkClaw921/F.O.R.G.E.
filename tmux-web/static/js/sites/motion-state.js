// Batch-bound geometry and lifecycle. No browser globals or invented task duration.
export const MAX_MOTION_RECTS = 6;
const valid = (n) => typeof n === 'number' && Number.isFinite(n);

/** Capture immutable, clipped Chromium CSS rectangles from selected/changed DTOs. */
export function captureMotionRects(subject, viewport) {
    if (!viewport || !valid(viewport.width) || !valid(viewport.height) || viewport.width <= 0 || viewport.height <= 0) return [];
    const identityOf = (element) => !element?.region && element?.selector ? `${element.frame_url || ''}\n${element.selector}` : null;
    const changes = [...(subject?.changes || [])].reverse();
    const moved = (change) => ['move', 'free', 'reorder'].includes(change.kind) || String(change.kind || '').startsWith('move:');
    // Before-move DTOs are not current geometry. Only current selected can prove it.
    const movedIdentities = new Set(changes.filter(moved).map((change) => identityOf(change.element)).filter(Boolean));
    const candidates = [subject?.element || subject?.selected, ...changes.filter((change) => !moved(change) && !movedIdentities.has(identityOf(change.element))).map((change) => change.element)];
    const result = [], seen = new Set(), elements = new Set();
    for (const element of candidates) {
        const identity = identityOf(element);
        if (identity && elements.has(identity)) continue;
        if (identity) elements.add(identity);
        const r = element?.rect;
        if (!r || ![r.x, r.y, r.width, r.height].every(valid) || r.width <= 0 || r.height <= 0) continue;
        const x = Math.max(0, r.x), y = Math.max(0, r.y);
        const width = Math.min(viewport.width, r.x + r.width) - x, height = Math.min(viewport.height, r.y + r.height) - y;
        if (width <= 0 || height <= 0) continue;
        const key = [x, y, width, height].map((n) => Math.round(n * 10)).join(':');
        if (seen.has(key)) continue;
        seen.add(key);
        // Keep the union disjoint: overlapping edits must not accumulate alpha.
        let parts = [{ x, y, width, height }];
        for (const cover of result) parts = parts.flatMap((part) => {
            const left = Math.max(part.x, cover.x), top = Math.max(part.y, cover.y);
            const right = Math.min(part.x + part.width, cover.x + cover.width), bottom = Math.min(part.y + part.height, cover.y + cover.height);
            if (right <= left || bottom <= top) return [part];
            return [
                { x: part.x, y: part.y, width: part.width, height: top - part.y },
                { x: part.x, y: bottom, width: part.width, height: part.y + part.height - bottom },
                { x: part.x, y: top, width: left - part.x, height: bottom - top },
                { x: right, y: top, width: part.x + part.width - right, height: bottom - top },
            ].filter((piece) => piece.width > 0 && piece.height > 0);
        });
        result.push(...parts.slice(0, MAX_MOTION_RECTS - result.length));
        if (result.length >= MAX_MOTION_RECTS) break;
    }
    return result;
}

/** Project captured CSS coordinates through the same screenshot scaling as selection. */
export function projectMotionRects(rects, viewport, size) {
    if (!size || !valid(size.width) || !valid(size.height) || size.width <= 0 || size.height <= 0) return [];
    return captureMotionRects({ changes: rects.map((rect) => ({ element: { rect } })) }, viewport).map((r) => ({
        x: r.x / viewport.width * size.width, y: r.y / viewport.height * size.height,
        width: r.width / viewport.width * size.width, height: r.height / viewport.height * size.height,
    }));
}

/** Latest submission per preview wins; old replies/completions cannot affect a new batch. */
export function createMotionState() {
    const records = new Map(); let sequence = 0;
    return {
        get: (id) => records.get(id),
        begin(id, subject, viewport, frameKey, url) {
            const record = { id, request: ++sequence, batchId: null, phase: 'sending', rects: captureMotionRects(subject, viewport), viewport: { ...viewport }, frameKey, lastDecoded: frameKey, frameFence: frameKey, url, stale: false };
            records.delete(id); records.set(id, record);
            if (records.size > 24) records.delete(records.keys().next().value);
            return record;
        },
        sent(record, batch) {
            if (records.get(record.id) !== record) return false;
            if (!batch?.id || batch.status !== 'sent') { records.delete(record.id); return false; }
            record.batchId = batch.id; record.phase = 'working'; return true;
        },
        observe(preview) {
            const record = records.get(preview?.id); if (!record) return;
            if (preview.url !== record.url) { record.stale = true; record.rects = []; }
            if (preview.error) { records.delete(preview.id); return; }
            const batch = preview.history?.find((b) => b.id === record.batchId);
            if (!batch || record.phase === 'sending') return;
            if (batch.status === 'completed') {
                if (record.phase === 'working' || (record.phase === 'reload-blocked' && !preview.pending_reload)) {
                    record.frameFence = record.lastDecoded;
                    record.phase = preview.pending_reload ? 'reload-blocked' : 'awaiting-frame';
                }
            } else if (batch.status !== 'sent') records.delete(preview.id);
        },
        frame(id, key) {
            const record = records.get(id); if (!record || !Number.isFinite(key) || key <= record.lastDecoded) return;
            record.lastDecoded = key;
            if (record.phase === 'awaiting-frame' && key > record.frameFence) record.phase = 'ready';
        },
        invalidate(id) { const record = records.get(id); if (record) { record.stale = true; record.rects = []; } },
        remove(id, expected) { if (!expected || records.get(id) === expected) records.delete(id); },
        clear() { records.clear(); },
    };
}

/** Pure E material shared by the CPU fallback and numerical regression checks. */
export function interferenceAt(x, y, time, aspect) {
    const a = Math.hypot((x - .28) * aspect, y - .35), b = Math.hypot((x - .74) * aspect, y - .67);
    return Math.max(0, Math.min(1, .48 + .24 * Math.sin(a * 10 - time * 1.8) + .24 * Math.sin(b * 11 + time * 1.25)));
}
