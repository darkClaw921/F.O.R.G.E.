import { createMotionState, projectMotionRects, interferenceAt } from './motion-state.js';

const VERTEX = 'attribute vec2 position;void main(){gl_Position=vec4(position,0.,1.);}';
const FRAGMENT = `precision mediump float;
uniform vec2 size;uniform vec2 pixels;uniform float time;uniform float opacity;
void main(){
 vec2 pixel=vec2(gl_FragCoord.x, pixels.y-gl_FragCoord.y);
 // Coordinates are local to the current rectangle viewport.
 vec2 css=pixel*size/pixels;
 vec2 center=(floor(css/5.4)+.5)*5.4;vec2 p=center/size;
 float aspect=size.x/size.y;
 float a=length((p-vec2(.28,.35))*vec2(aspect,1.));
 float b=length((p-vec2(.74,.67))*vec2(aspect,1.));
 float f=clamp(.48+.24*sin(a*10.-time*1.8)+.24*sin(b*11.+time*1.25),0.,1.);
 float radius=.43+1.72*pow(f,1.12);
 float mask=1.-smoothstep(radius-.28,radius+.28,length(css-center));
 float alpha=mask*(.12+.12*f)*opacity;
 vec3 blue=vec3(.176,.490,.902);
 gl_FragColor=vec4(blue*alpha,alpha);
}`;
// Fragment coordinates include viewport origin; translate before sampling.
const SHADER = FRAGMENT.replace('uniform vec2 size;', 'uniform vec2 origin;uniform vec2 size;').replace('gl_FragCoord.x, pixels.y-gl_FragCoord.y', 'gl_FragCoord.x-origin.x, pixels.y-(gl_FragCoord.y-origin.y)');

/** One lazily-owned GPU surface, with transparent Canvas2D compatibility fallback. */
export function createInterferenceRenderer(canvas, { makeCanvas = () => document.createElement('canvas') } = {}) {
    let surface = canvas, gl, program, buffer, vertex, fragment, ctx, disposed = false;
    const shader = (type, source) => {
        const item = gl.createShader(type); gl.shaderSource(item, source); gl.compileShader(item);
        if (!gl.getShaderParameter(item, gl.COMPILE_STATUS)) { const error = gl.getShaderInfoLog(item); gl.deleteShader(item); throw Error(error || 'Sites shader compilation failed'); }
        return item;
    };
    const releaseGpu = () => { if (!gl) return; if (buffer) gl.deleteBuffer(buffer); if (program) gl.deleteProgram(program); if (vertex) gl.deleteShader(vertex); if (fragment) gl.deleteShader(fragment); buffer = program = vertex = fragment = null; };
    const fallback = () => {
        releaseGpu(); gl = null;
        const replacement = makeCanvas(); replacement.className = surface.className; replacement.setAttribute('aria-hidden', 'true'); surface.replaceWith(replacement); surface = replacement;
        ctx = surface.getContext('2d', { alpha: true }); surface.dataset.renderer = 'canvas';
    };
    let uniforms;
    const onLost = (event) => { event.preventDefault(); if (!disposed) fallback(); };
    try {
        gl = surface.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, preserveDrawingBuffer: true, powerPreference: 'low-power' });
        if (!gl) throw Error('WebGL unavailable');
        vertex = shader(gl.VERTEX_SHADER, VERTEX); fragment = shader(gl.FRAGMENT_SHADER, SHADER);
        program = gl.createProgram(); gl.attachShader(program, vertex); gl.attachShader(program, fragment); gl.linkProgram(program);
        if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program) || 'Sites shader linking failed');
        buffer = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buffer); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
        gl.useProgram(program); const position = gl.getAttribLocation(program, 'position'); gl.enableVertexAttribArray(position); gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
        uniforms = Object.fromEntries(['size', 'pixels', 'origin', 'time', 'opacity'].map((name) => [name, gl.getUniformLocation(program, name)]));
        gl.clearColor(0, 0, 0, 0); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); surface.dataset.renderer = 'webgl';
        surface.addEventListener('webglcontextlost', onLost);
    } catch { fallback(); }
    return {
        draw(rects, size, seconds, opacity = 1) {
            if (disposed || !(size.width > 0 && size.height > 0)) return;
            // A single surface is capped to 900k pixels, independently of monitor DPR.
            const ratio = Math.min(1.25, globalThis.devicePixelRatio || 1, Math.sqrt(900000 / (size.width * size.height)));
            const width = Math.max(1, Math.round(size.width * ratio)), height = Math.max(1, Math.round(size.height * ratio));
            if (surface.width !== width || surface.height !== height) { surface.width = width; surface.height = height; }
            if (gl) {
                gl.disable(gl.SCISSOR_TEST); gl.clear(gl.COLOR_BUFFER_BIT); gl.useProgram(program); gl.enable(gl.SCISSOR_TEST);
                for (const r of rects) {
                    const x = Math.round(r.x * ratio), y = Math.round((size.height - r.y - r.height) * ratio), w = Math.max(1, Math.round((r.x + r.width) * ratio) - x), h = Math.max(1, Math.round((size.height - r.y) * ratio) - y);
                    gl.viewport(x, y, w, h); gl.scissor(x, y, w, h); gl.uniform2f(uniforms.origin, x, y); gl.uniform2f(uniforms.size, r.width, r.height); gl.uniform2f(uniforms.pixels, w, h); gl.uniform1f(uniforms.time, seconds); gl.uniform1f(uniforms.opacity, opacity); gl.drawArrays(gl.TRIANGLES, 0, 3);
                }
            } else if (ctx) {
                ctx.setTransform(ratio, 0, 0, ratio, 0, 0); ctx.clearRect(0, 0, size.width, size.height);
                const area = rects.reduce((sum, r) => sum + r.width * r.height, 0), pitch = Math.max(5.4, Math.sqrt(area / 7000));
                for (const r of rects) {
                    ctx.save(); ctx.beginPath(); ctx.rect(r.x, r.y, r.width, r.height); ctx.clip();
                    for (let y = pitch / 2; y < r.height; y += pitch) for (let x = pitch / 2; x < r.width; x += pitch) {
                        const f = interferenceAt(x / r.width, y / r.height, seconds, r.width / r.height), radius = .43 + 1.72 * f ** 1.12;
                        ctx.fillStyle = `rgba(45,125,230,${(.12 + .12 * f) * opacity})`; ctx.beginPath(); ctx.arc(r.x + x, r.y + y, radius, 0, Math.PI * 2); ctx.fill();
                    }
                    ctx.restore();
                }
            }
        },
        dispose() { disposed = true; surface.removeEventListener('webglcontextlost', onLost); releaseGpu(); surface.remove(); },
    };
}

/** Batch-bound activity, one 30fps clock, no task-duration timers. */
export function createSiteMotion(stage, { onStatus = () => {}, rendererFactory = createInterferenceRenderer, requestFrame = (fn) => requestAnimationFrame(fn), cancelFrame = (id) => cancelAnimationFrame(id), media = globalThis.matchMedia?.('(prefers-reduced-motion: reduce)'), observeSize = globalThis.ResizeObserver } = {}) {
    const state = createMotionState(); let active = null, visible = false, destroyed = false, renderer = null, raf = null, last = null, painted = null, elapsed = 0, current = null, fade = null, wantAnimation = false, statusKey = null;
    const publishStatus = (text, phase) => { const key = `${phase}\n${text}`; if (key !== statusKey) { statusKey = key; onStatus(text, phase); } };
    const statuses = { sending: 'Передаю элемент агенту…', working: 'Агент работает над элементом', 'reload-blocked': 'Готово. Результат ждёт обновления страницы.', 'awaiting-frame': 'Готово. Ожидаю новый кадр сайта.', ready: 'Применяю результат', fading: 'Применяю результат' };
    const stop = () => { if (raf !== null) cancelFrame(raf); raf = null; last = null; painted = null; };
    const release = () => { wantAnimation = false; stop(); renderer?.dispose(); renderer = null; };
    function render(force = false, time = null) {
        const record = state.get(active);
        publishStatus(record ? statuses[record.phase] || '' : '', record?.phase || 'idle');
        if (record?.phase === 'ready' && (record.stale || !record.rects.length)) { state.remove(active, record); release(); publishStatus('', 'idle'); return; }
        if (destroyed || !visible || !record || record.stale || !record.rects.length) { release(); return; }
        if (current !== record) { release(); current = record; elapsed = 0; fade = null; force = true; }
        if (record.phase === 'ready') { record.phase = 'fading'; fade = elapsed; }
        const opacity = fade === null ? 1 : Math.max(0, 1 - (elapsed - fade) / 650);
        if (fade !== null && opacity <= 0) { state.remove(active, record); release(); publishStatus('', 'idle'); return; }
        // Lifecycle/frame events reconcile state only. All ordinary paints share this gate.
        if (force || !renderer || (time !== null && (painted === null || time - painted >= 1000 / 30))) {
            const bounds = stage.getBoundingClientRect(), size = { width: bounds.width, height: bounds.height };
            if (!(size.width > 0 && size.height > 0)) { release(); return; }
            if (!renderer) { const canvas = document.createElement('canvas'); canvas.className = 'sites-agent-motion'; canvas.setAttribute('aria-hidden', 'true'); stage.append(canvas); renderer = rendererFactory(canvas); }
            renderer.draw(projectMotionRects(record.rects, record.viewport, size), size, media?.matches ? .8 : elapsed / 1000, opacity);
            painted = time ?? last ?? 0;
        }
        const animate = wantAnimation = ['sending', 'working', 'fading'].includes(record.phase) && (!media?.matches || record.phase === 'fading');
        if (animate && raf === null) raf = requestFrame(tick); else if (!animate) stop();
    }
    function tick(time) {
        raf = null;
        if (destroyed || !visible) return;
        if (last !== null) elapsed += Math.max(0, time - last); last = time;
        render(false, time);
    }
    const resize = observeSize ? new observeSize(() => render(true)) : null; resize?.observe(stage);
    const onMotion = () => { stop(); render(true); }; media?.addEventListener('change', onMotion);
    return {
        start(id, subject, viewport, frameKey, url) { const record = state.begin(id, subject, viewport, frameKey, url); if (id === active) render(); return record; },
        sent(record, batch) { state.sent(record, batch); render(); },
        update(preview) { state.observe(preview); render(); },
        frame(id, key) { state.frame(id, key); render(); },
        fail(id, record) { state.remove(id, record); render(); },
        invalidate(id) { state.invalidate(id); render(); },
        activate(id) { if (state.get(active)?.phase === 'fading') state.remove(active); release(); active = id; current = null; render(); },
        visible(value) { visible = value; if (!visible) { if (state.get(active)?.phase === 'fading') state.remove(active); release(); } else render(); },
        destroy() { destroyed = true; release(); state.clear(); resize?.disconnect(); media?.removeEventListener('change', onMotion); },
    };
}

/** Revalidate hidden work before restoring graphics; caller supplies current visibility. */
export async function resumeSitesVisibility({ load, mayResume, resume }) {
    await load();
    if (!mayResume()) return false;
    resume(); return true;
}
