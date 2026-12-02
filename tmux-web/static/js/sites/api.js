import { apiFetch, withServerParam, parseGlobalId } from '../core/api.js';

// Same-origin fetch uses the existing FORGE auth wrapper; no page URL is proxied.
async function request(method, path, body, origin) {
    const response = await apiFetch(withServerParam(path, origin), { method, headers: { Accept: 'application/json', ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
    const text = await response.text();
    let value;
    try { value = text ? JSON.parse(text) : null; } catch { value = null; }
    if (!response.ok) {
        const error = new Error(value?.error?.message || value?.message || (typeof value?.error === 'string' ? value.error : '') || text || `HTTP ${response.status}`);
        error.status = response.status;
        error.panes = value?.panes || [];
        throw error;
    }
    return value;
}
const base = '/api/sites/previews';
export async function getStatus(origin) {
    try { return await request('GET', '/api/sites/status', undefined, origin); } catch { return null; }
}
export const listPreviews = (origin) => request('GET', base, undefined, origin);
export const openPreview = ({ server, ...body }) => request('POST', base, body, server);
export const getPreview = (id, origin) => request('GET', `${base}/${encodeURIComponent(parseGlobalId(id).id)}`, undefined, origin);
export const closePreview = (id, origin) => request('DELETE', `${base}/${encodeURIComponent(parseGlobalId(id).id)}`, undefined, origin);
export const action = (id, body, origin) => request('POST', `${base}/${encodeURIComponent(parseGlobalId(id).id)}/action`, body, origin);
export const sendBatch = (id, comment, origin, batchId) => request('POST', `${base}/${encodeURIComponent(parseGlobalId(id).id)}/send`, { comment, ...(batchId ? { batch_id: batchId } : {}) }, origin);

export const listHistory = (origin) => request('GET', '/api/sites/history', undefined, origin);
