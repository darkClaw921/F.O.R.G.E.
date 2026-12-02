import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';

import { state } from '../../static/js/core/state.js';
import { applyTuiGlassPalette } from '../../static/js/terminal/theme-mapper.js';
import { applyTheme, loadActiveThemeOrNull, switchTheme } from '../../static/js/themes/api.js';

const defaultTheme = {
    id: 'default',
    ui: { bg: '#111111' },
    term: { background: '#000000', foreground: '#ffffff' },
};
const smokyTheme = {
    id: 'smoky-glass',
    ui: { bg: '#161527' },
    term: { background: '#221c32', foreground: '#f4efff', selection: '#564674' },
};
const customTheme = {
    id: 'custom',
    ui: { bg: '#e8e8e8' },
    term: { background: '#ffffff', foreground: '#111111' },
};

function testRoot(t) {
    const style = new Map();
    const root = { dataset: {}, style: { setProperty: style.set.bind(style) } };
    globalThis.document = { documentElement: root };
    t.after(() => { delete globalThis.document; });
    return { root, style };
}

afterEach(() => {
    state.activeTheme = null;
    state.term = null;
    state.gitTerm = null;
    state.dockerTerm = null;
    state.telescopeTerm = null;
});

test('loading a persisted Smoky Glass theme gates CSS and retains opaque logical xterm colors', async (t) => {
    const { root, style } = testRoot(t);
    t.mock.method(globalThis, 'fetch', async () => new Response(JSON.stringify(smokyTheme)));
    const initial = await loadActiveThemeOrNull();

    assert.equal(root.dataset.forgeTheme, smokyTheme.id);
    assert.equal(style.get('--bg'), smokyTheme.ui.bg);
    assert.equal(initial.background, smokyTheme.term.background);
    assert.equal(initial.selectionBackground, smokyTheme.term.selection);
});

test('selection toggles glass and restores every existing TUI palette on exit', async (t) => {
    const { root, style } = testRoot(t);
    state.term = { options: {} };
    const tabs = ['gitTerm', 'dockerTerm', 'telescopeTerm'];
    const originalPalettes = [];
    for (const [index, tab] of tabs.entries()) {
        const palette = { background: '#00000' + index };
        originalPalettes.push(palette);
        state[tab] = { term: { options: { theme: palette } } };
    }
    let selected = defaultTheme;
    t.mock.method(globalThis, 'fetch', async (url, options) => {
        assert.equal(url, '/api/themes/active');
        if (options?.method === 'PATCH') {
            const id = JSON.parse(options.body).id;
            selected = [defaultTheme, smokyTheme, customTheme].find((theme) => theme.id === id);
            return new Response(null, { status: 204 });
        }
        return new Response(JSON.stringify(selected));
    });

    applyTheme(defaultTheme);
    assert.equal(root.dataset.forgeTheme, undefined);
    assert.equal(state.term.options.theme.background, defaultTheme.term.background);

    await switchTheme(smokyTheme.id);
    assert.equal(root.dataset.forgeTheme, smokyTheme.id);
    for (const tab of tabs) assert.equal(state[tab].term.options.theme.background, smokyTheme.term.background);

    await switchTheme(customTheme.id);
    assert.equal(root.dataset.forgeTheme, undefined);
    assert.equal(style.get('--bg'), customTheme.ui.bg);
    assert.equal(state.term.options.theme.background, customTheme.term.background);
    for (const [index, tab] of tabs.entries()) {
        assert.equal(state[tab].term.options.theme, originalPalettes[index]);
    }
});

test('a TUI opened on Smoky Glass also keeps its original palette for one undo', () => {
    const legacyPalette = { background: '#000000' };
    const term = { options: { theme: legacyPalette } };
    applyTuiGlassPalette(term, smokyTheme);
    applyTuiGlassPalette(term, smokyTheme);
    assert.equal(term.options.theme.background, smokyTheme.term.background);

    applyTuiGlassPalette(term, customTheme);
    assert.equal(term.options.theme, legacyPalette);
    const applicationPalette = { background: '#212121' };
    term.options.theme = applicationPalette;
    applyTuiGlassPalette(term, defaultTheme);
    assert.equal(term.options.theme, applicationPalette);
});
