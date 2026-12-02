import { siteUrl } from './model.js';

/** Open an empty workbench in the submit-time terminal, or navigate its pinned preview. */
export async function submitSiteAddress(value, { hasPreview, getContext, chooseContext, open, navigate }) {
    const url = siteUrl(value);
    if (hasPreview()) return navigate('navigate', { url });
    const context = { ...getContext() };
    if (!context.session) {
        if (chooseContext) return chooseContext(url);
        throw new Error('Сначала выберите сессию агента в терминале, затем откройте сайт.');
    }
    return open(url, context);
}
