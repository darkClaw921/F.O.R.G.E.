// Link context is captured before any asynchronous work; tab changes cannot
// redirect an annotation to another terminal session.
import { state } from '../core/state.js';
import { parseGlobalId, withServerParam } from '../core/api.js';

const capabilities = new Map();
export async function initSitesGate() {
    const origins = ['local', ...(state.remoteMode ? state.remoteServers.map((s) => s.id) : [])];
    await Promise.all(origins.map(async (origin) => {
        try {
            const response = await fetch(withServerParam('/api/sites/status', origin));
            capabilities.set(origin, response.ok && (await response.json()).enabled === true);
        } catch (_) { capabilities.set(origin, false); }
    }));
    const enabled = [...capabilities.values()].some(Boolean);
    const toggle = document.getElementById('sites-toggle');
    if (toggle) toggle.hidden = !enabled;
    return enabled;
}

export function createSiteLinkHandler({getContext, isEnabled, load, external, report}) {
    return function activate(event, uri) {
    let url;
    try { url = new URL(uri); } catch (_) { return; }
    if (!['http:', 'https:'].includes(url.protocol)) return;
    const context = {...getContext()};
    if (!isEnabled(context) || event?.ctrlKey || event?.metaKey || event?.shiftKey || event?.altKey) {
        external(url.href);
        return;
    }
    event?.preventDefault();
    void (async () => {
        const {switchTab, openSite} = await load();
        switchTab('sites');
        await openSite(url.href, context);
    })().catch((error) => {
        report(error);
    });
}

}

export const activateSiteLink = createSiteLinkHandler({
    getContext: () => {
        const parsed = parseGlobalId(state.currentSession);
        return {session: parsed.id, origin: state.attachWsOrigin || parsed.origin};
    },
    isEnabled: (context) => capabilities.get(context.origin || 'local') === true,
    load: async () => {
        const [tabs, sites] = await Promise.all([import('../tabs/tabs.js'), import('../sites/main.js')]);
        return {switchTab: tabs.switchTab, openSite: sites.openSite};
    },
    external: (url) => window.open(url, '_blank', 'noopener,noreferrer'),
    report: (error) => window.alert(`Не удалось открыть сайт: ${error.message || error}`),
});
