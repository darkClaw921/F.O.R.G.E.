import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
const dataModule = (source) => `data:text/javascript;base64,${Buffer.from(source).toString('base64')}`;
const stateSource = await readFile(new URL('../../static/js/sites/motion-state.js', import.meta.url), 'utf8');
const stateUrl = dataModule(stateSource), m = await import(stateUrl);
const motionSource = await readFile(new URL('../../static/js/sites/motion.js', import.meta.url), 'utf8');
const { createSiteMotion, createInterferenceRenderer, resumeSitesVisibility } = await import(dataModule(motionSource.replace("'./motion-state.js'", JSON.stringify(stateUrl))));
const viewport = { width: 1280, height: 800 }, rect = { x: 100, y: 120, width: 420, height: 90 }, subject = { selected: { rect }, changes: [{ element: { rect: { ...rect } } }] };
assert.deepEqual(m.captureMotionRects(subject, viewport), [rect]);
const moved = m.captureMotionRects({ selected: { selector: '#card', frame_url: '/', rect: { x: 300, y: 20, width: 100, height: 50 } }, changes: [{ element: { selector: '#card', frame_url: '/', rect: { x: 100, y: 20, width: 100, height: 50 } } }] }, viewport);
assert.deepEqual(moved, [{ x: 300, y: 20, width: 100, height: 50 }]);
const differentFrames = m.captureMotionRects({ selected: { selector: '#card', frame_url: '/one', rect }, changes: [{ element: { selector: '#card', frame_url: '/two', rect: { ...rect, y: 400 } } }] }, viewport);
assert.equal(differentFrames.length, 2);
const afterOtherSelection = m.captureMotionRects({ selected: { selector: '#B', frame_url: '/', rect }, changes: [{ kind: 'style:color', element: { selector: '#A', frame_url: '/', rect: { ...rect, x: 10 } } }, { kind: 'move:free', element: { selector: '#A', frame_url: '/', rect: { ...rect, x: 10 } } }] }, viewport);
assert.deepEqual(afterOtherSelection, [rect], 'Selecting B after moving A must never animate historical A coordinates');


assert.deepEqual(m.captureMotionRects({ selected: { rect: { x: -20, y: 750, width: 100, height: 90 } } }, viewport), [{ x: 0, y: 750, width: 80, height: 50 }]);
assert.deepEqual(m.captureMotionRects({ selected: { rect: { ...rect, width: NaN } } }, viewport), []);
assert.equal(m.captureMotionRects({ changes: Array.from({ length: 100 }, (_, x) => ({ element: { rect: { x: x * 10, y: 0, width: 5, height: 5 } } })) }, viewport).length, 6);
assert.deepEqual(m.projectMotionRects([rect], viewport, { width: 640, height: 400 }), [{ x: 50, y: 60, width: 210, height: 45 }]);
assert.deepEqual(m.projectMotionRects([rect], viewport, { width: 0, height: 0 }), []);
const pieces = m.captureMotionRects({ selected: { rect: { x: 0, y: 0, width: 100, height: 100 } }, changes: [{ element: { rect: { x: 50, y: 50, width: 100, height: 100 } } }] }, viewport);
assert.equal(pieces.reduce((area, r) => area + r.width * r.height, 0), 17500);
for (let a = 0; a < pieces.length; a++) for (let b = a + 1; b < pieces.length; b++) { const x = pieces[a], y = pieces[b]; assert(x.x + x.width <= y.x || y.x + y.width <= x.x || x.y + x.height <= y.y || y.y + y.height <= x.y); }

const state = m.createMotionState(), old = state.begin('p', subject, viewport, 1, '/');
rect.x = 101; assert.equal(old.rects[0].x, 100); rect.x = 100;
const newer = state.begin('p', subject, viewport, 2, '/');
assert.equal(state.sent(old, { id: 'old', status: 'sent' }), false);
state.sent(newer, { id: 'new', status: 'sent' });
state.observe({ id: 'p', url: '/', history: [{ id: 'old', status: 'completed' }] }); assert.equal(newer.phase, 'working');
state.observe({ id: 'p', url: '/', history: [{ id: 'new', status: 'completed' }], pending_reload: true }); assert.equal(newer.phase, 'reload-blocked');
state.frame('p', 3); assert.equal(newer.phase, 'reload-blocked');
state.observe({ id: 'p', url: '/', history: [{ id: 'new', status: 'completed' }], pending_reload: false }); assert.equal(newer.phase, 'awaiting-frame');
state.frame('p', 3); assert.equal(newer.phase, 'awaiting-frame', 'A pre-completion decoded sequence cannot cross the fence twice');
state.frame('p', 4); assert.equal(newer.phase, 'ready');
state.invalidate('p'); assert.equal(newer.stale, true); assert.deepEqual(newer.rects, []);
state.observe({ id: 'p', url: '/', error: 'failed' }); assert.equal(state.get('p'), undefined);
const pending = state.begin('p', subject, viewport, 0, '/'); state.sent(pending, { id: 'queued', status: 'pending' }); assert.equal(state.get('p'), undefined);
const fenceState = m.createMotionState(), fenced = fenceState.begin('p', subject, viewport, 1, '/'); fenceState.sent(fenced, { id: 'f', status: 'sent' }); fenceState.frame('p', 2);
fenceState.observe({ id: 'p', url: '/', history: [{ id: 'f', status: 'completed' }] }); fenceState.frame('p', 2); assert.equal(fenced.phase, 'awaiting-frame'); fenceState.frame('p', 3); assert.equal(fenced.phase, 'ready');
for (let time = 0; time < 100; time += .7) { const f = m.interferenceAt(.2, .7, time, 3); assert(f >= 0 && f <= 1); assert(Math.abs(f - m.interferenceAt(.2, .7, time + .001, 3)) < .002); }

// Real controller with deterministic browser clock and renderer dependency.
const frames = new Map(), draws = [], statuses = []; let seq = 0, disposed = 0, created = 0, resized;
const media = { matches: false, addEventListener(_, fn) { this.change = fn; }, removeEventListener() { this.change = null; } };
const stage = { append() {}, getBoundingClientRect: () => ({ width: 640, height: 400 }) };
globalThis.document = { createElement: () => ({ setAttribute() {} }) };
class SizeObserver { constructor(fn) { resized = fn; } observe() {} disconnect() { this.stopped = true; } }
const ui = createSiteMotion(stage, { media, observeSize: SizeObserver, onStatus: (text, phase) => statuses.push({ text, phase }), requestFrame(fn) { const id = ++seq; frames.set(id, fn); return id; }, cancelFrame(id) { frames.delete(id); }, rendererFactory() { created++; return { draw(...args) { draws.push(args); }, dispose() { disposed++; } }; } });
const step = (time) => { const pending = [...frames.values()]; frames.clear(); pending.forEach((fn) => fn(time)); };
ui.activate('p'); ui.visible(true); const op = ui.start('p', subject, viewport, 1, '/'); ui.sent(op, { id: 'batch', status: 'sent' });
assert.equal(frames.size, 1); assert.deepEqual(draws.at(-1)[0], [{ x: 50, y: 60, width: 210, height: 45 }]);
const base = draws.length;
for (let index = 0; index < 100; index++) { ui.frame('p', 100 + index); ui.update({ id: 'p', url: '/', history: [{ id: 'batch', status: 'sent' }] }); }
assert.equal(draws.length, base, 'Frame/state bursts never bypass the shared paint gate');
for (let t = 0; t <= 1000; t += 16) { for (let n = 0; n < 10; n++) ui.frame('p', 300 + t + n); step(t); }
assert(draws.length - base <= 31, 'Mixed frame events and animation callbacks remain capped');
ui.visible(false); assert.equal(frames.size, 0); assert.equal(disposed, 1);
ui.visible(true); assert.equal(created, 2); assert.equal(frames.size, 1);
ui.invalidate('p'); assert.equal(frames.size, 0); assert.equal(disposed, 2); step(3000); assert.equal(frames.size, 0);
const op2 = ui.start('p', subject, viewport, 3, '/'); ui.sent(op2, { id: 'batch2', status: 'sent' });
ui.update({ id: 'p', url: '/', history: [{ id: 'batch2', status: 'completed' }], pending_reload: true }); assert.equal(frames.size, 0); assert.equal(statuses.at(-1).phase, 'reload-blocked');
ui.frame('p', 4); assert.equal(frames.size, 0);
ui.update({ id: 'p', url: '/', history: [{ id: 'batch2', status: 'completed' }], pending_reload: false });
assert.equal(statuses.at(-1).phase, 'awaiting-frame'); ui.frame('p', 5);
for (let t = 4000; t <= 4800; t += 40) step(t);
assert.equal(frames.size, 0); assert.equal(statuses.at(-1).phase, 'idle'); assert(draws.some((d) => d[3] > 0 && d[3] < 1));
media.matches = true; const op3 = ui.start('p', subject, viewport, 5, '/'); ui.sent(op3, { id: 'batch3', status: 'sent' }); assert.equal(frames.size, 0); assert.equal(draws.at(-1)[2], .8);
resized(); assert.equal(frames.size, 0); ui.fail('p', op3); assert.equal(statuses.at(-1).phase, 'idle');
ui.start('p', {}, viewport, 6, '/'); assert.equal(frames.size, 0); ui.destroy(); assert.equal(frames.size, 0); assert.equal(media.change, null);

// Both Sites-tab and document visibility restoration wait for authoritative load.
let releaseLoad, mayResume = true, resumed = 0;
const restore = resumeSitesVisibility({ load: () => new Promise((resolve) => { releaseLoad = resolve; }), mayResume: () => mayResume, resume: () => resumed++ });
assert.equal(resumed, 0); releaseLoad(); assert.equal(await restore, true); assert.equal(resumed, 1);
const cancelledRestore = resumeSitesVisibility({ load: () => new Promise((resolve) => { releaseLoad = resolve; }), mayResume: () => mayResume, resume: () => resumed++ });
mayResume = false; releaseLoad(); assert.equal(await cancelledRestore, false); assert.equal(resumed, 1, 'Hidden/destroyed again during load cannot resume graphics');

// Execute actual Canvas fallback: transparent clears, bounded circle alpha, blue ink.
const colors = []; let cleared = 0, removed = 0;
const ctx = { setTransform() {}, clearRect() { cleared++; }, save() {}, restore() {}, beginPath() {}, rect() {}, clip() {}, arc() {}, fill() { colors.push(this.fillStyle); } };
const canvas = { className: 'motion', getContext() { return null; }, replaceWith() {} };
const fallback = { className: '', dataset: {}, setAttribute() {}, getContext: () => ctx, removeEventListener() {}, remove() { removed++; } };
const renderer = createInterferenceRenderer(canvas, { makeCanvas: () => fallback }); renderer.draw([{ x: 0, y: 0, width: 300, height: 100 }], { width: 640, height: 400 }, .5);
assert.equal(cleared, 1); assert(colors.length > 100); assert(colors.every((color) => /^rgba\(45,125,230,/.test(color) && +color.split(',').at(-1).slice(0, -1) <= .24));
renderer.dispose(); assert.equal(removed, 1); renderer.draw([], { width: 1, height: 1 }, 1); assert.equal(cleared, 1);
assert.match(motionSource, /gl\.clearColor\(0, 0, 0, 0\)/); assert.match(motionSource, /gl_FragColor=vec4\(blue\*alpha,alpha\)/);
assert.match(motionSource, /premultipliedAlpha: true/); assert.match(motionSource, /gl\.blendFunc\(gl.ONE, gl.ONE_MINUS_SRC_ALPHA\)/);
assert(!motionSource.includes('setTimeout') && !motionSource.includes('setInterval'));
console.log('sites_motion: immutable batch geometry, projection, stale isolation, completion/draft guard, 30fps lifecycle, reduced motion, disposal and transparent blue fallback PASS');
