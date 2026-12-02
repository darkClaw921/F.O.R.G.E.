import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findArtifactLinks, openArtifactPreview } from '../../static/js/terminal/artifact-links.js';

function buffer(rows) {
    return {
        length: rows.length,
        getLine(index) {
            const row = rows[index];
            if (!row) return undefined;
            const cells = [...row.text].flatMap((char) =>
                char === '界' ? [{ char, width: 2 }, { char: '', width: 0 }] : [{ char, width: 1 }],
            );
            return {
                isWrapped: row.wrapped ?? false,
                length: cells.length,
                translateToString: () => row.text,
                getCell: (column) => ({
                    getChars: () => cells[column].char,
                    getWidth: () => cells[column].width,
                }),
            };
        },
    };
}

test('finds multiple relative HTML paths and excludes URLs, traversal and non-HTML files', () => {
    const terminal = buffer([{
        text: '界: `.artifacts/a/index.html` (./.artifacts/b/report.htm). https://example.org/.artifacts/c/index.html /tmp/.artifacts/d/index.html .artifacts/../secret.html .artifacts/a/logo.png .artifacts/x/index.html.png',
    }]);
    const { links } = findArtifactLinks(terminal, 0);
    assert.deepEqual(links.map(({ path }) => path), ['.artifacts/a/index.html', '.artifacts/b/report.htm']);
    assert.equal(links[0].range.start.x, 6);
    assert.equal(links[0].range.end.x, 28);
});

test('maps a wrapped report path to both terminal rows', () => {
    const terminal = buffer([{ text: 'Open .artifacts/ookk-031/' }, { text: 'report/index.html', wrapped: true }]);
    for (const row of [0, 1]) {
        assert.deepEqual(findArtifactLinks(terminal, row), {
            links: [{
                path: '.artifacts/ookk-031/report/index.html',
                range: { start: { x: 6, y: 1 }, end: { x: 17, y: 2 } },
            }],
            last: 1,
        });
    }
});

test('recognizes relative build verification reports with the same path restrictions', () => {
    const terminal = buffer([{
        text: [
            'build/verification/run/summary.html',
            '(`./build/verification/index.htm`)',
            'https://example.org/build/verification/index.html',
            '/tmp/build/verification/index.html',
            'build/verification/../private/index.html',
            'build/verification/.hidden/index.html',
            'build/verification//index.html',
            'build/verification/index.html.png',
            'build/verification-old/index.html',
            'build/index.html',
        ].join(' '),
    }]);
    const { links } = findArtifactLinks(terminal, 0);
    assert.deepEqual(links.map(({ path }) => path), [
        'build/verification/run/summary.html',
        'build/verification/index.htm',
    ]);
    assert.equal(links[1].range.end.x - links[1].range.start.x + 1, './build/verification/index.htm'.length);
});

test('opens an authenticated preview in a detached tab and rejects other origins', async () => {
    const calls = [];
    const tab = {
        opener: {},
        location: { replace: (url) => calls.push(['navigate', url]) },
        close: () => calls.push(['close']),
    };
    globalThis.window = {
        open: (...args) => { calls.push(['open', ...args]); return tab; },
        alert: (message) => calls.push(['alert', message]),
        location: { origin: 'https://forge.example' },
    };
    const context = { session: 'forge', origin: 'remote-a' };
    const path = '.artifacts/ookk-031/report/index.html';
    const apiFetch = async (url, init, origin) => {
        assert.equal(tab.opener, null);
        calls.push(['request', url, init.method, JSON.parse(init.body), origin]);
        return { ok: true, json: async () => ({ url: '/terminal-preview/ticket/index.html' }) };
    };
    try {
        await openArtifactPreview(apiFetch, context, path);
        assert.deepEqual(calls, [
            ['open', 'about:blank', '_blank'],
            ['request', '/api/terminal/artifacts/preview', 'POST', { session: 'forge', path }, 'remote-a'],
            ['navigate', 'https://forge.example/terminal-preview/ticket/index.html'],
        ]);
        calls.length = 0;
        await openArtifactPreview(async () => ({
            ok: true, json: async () => ({ url: '//other.example/terminal-preview/ticket/index.html' }),
        }), context, path);
        assert.deepEqual(calls.map(([action]) => action), ['open', 'close', 'alert']);
    } finally {
        delete globalThis.window;
    }
});
