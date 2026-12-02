// Decode one JPEG off-DOM, then paint the same canvas without DOM swaps or per-frame buffer resets.
export function createFramePresenter(surface, { onFrame, onError = () => {}, isCurrent = () => true, createImage = () => document.createElement('img') }) {
    let epoch = 0, destroyed = false, active = null, pending = null, context = null;
    const valid = (request) => !destroyed && request.epoch === epoch && !request.cancelled && isCurrent(request.frame);
    function finish(request, error) {
        if (active !== request) return;
        active = null;
        if (request.decoder) request.decoder.onload = request.decoder.onerror = null;
        if (valid(request) && error) onError(request.frame, error);
        request.resolve(false);
        const next = pending; pending = null;
        if (next) run(next);
    }
    function run(request) {
        if (!valid(request)) { request.resolve(false); return; }
        active = request;
        try {
            const decoder = request.decoder = createImage();
            const loaded = new Promise((resolve, reject) => {
                decoder.onload = () => resolve();
                decoder.onerror = () => reject(new Error('Не удалось загрузить кадр сайта.'));
            });
            decoder.src = request.frame.source;
            const ready = typeof decoder.decode === 'function' ? decoder.decode() : loaded;
            // decode() owns readiness on modern browsers; avoid an unhandled load rejection.
            if (ready !== loaded) void loaded.catch(() => {});
            Promise.resolve(ready).then(() => {
                if (active !== request) return;
                if (valid(request)) {
                    decoder.onload = decoder.onerror = null;
                    const width = decoder.naturalWidth, height = decoder.naturalHeight;
                    if (!(width > 0 && height > 0)) throw new Error('Кадр сайта имеет неверный размер.');
                    context ||= surface.getContext('2d', { alpha: false });
                    if (!context) throw new Error('Не удалось показать изображение сайта.');
                    // Assigning even the same canvas size clears its pixels. Resize only on real changes.
                    if (surface.width !== width) surface.width = width;
                    if (surface.height !== height) surface.height = height;
                    context.drawImage(decoder, 0, 0, width, height);
                    request.resolve(true); onFrame(request.frame, surface);
                }
                finish(request);
            }).catch((error) => finish(request, error));
        } catch (error) { finish(request, error); }
    }
    function clear() {
        ++epoch;
        if (pending) { pending.resolve(false); pending = null; }
        if (active) {
            const request = active; active = null; request.cancelled = true; request.resolve(false);
            if (request.decoder) { request.decoder.onload = request.decoder.onerror = null; request.decoder.removeAttribute('src'); }
        }
    }
    return {
        show(frame) {
            if (destroyed) return Promise.resolve(false);
            return new Promise((resolve) => {
                const request = { frame: { ...frame }, epoch, resolve };
                if (active) { if (pending) pending.resolve(false); pending = request; }
                else run(request);
            });
        },
        clear,
        destroy() { destroyed = true; clear(); },
    };
}
