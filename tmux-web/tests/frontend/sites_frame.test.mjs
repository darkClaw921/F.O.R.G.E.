import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
const source = await readFile(new URL('../../static/js/sites/frame.js', import.meta.url), 'utf8');
const { createFramePresenter } = await import(`data:text/javascript;base64,${Buffer.from(source).toString('base64')}`);
const flush = () => new Promise((resolve) => setImmediate(resolve));
const decodes = [], delivered = [], errors = [];
function makeCanvas() {
    let width=1280,height=800;
    const surface={draws:[],resizes:[],contextCalls:0,content:null,replaceWith(){throw new Error('Visible frame must never be replaced');},cloneNode(){throw new Error('Visible frame must never be cloned');}};
    Object.defineProperties(surface,{width:{get:()=>width,set:(v)=>{surface.resizes.push(['width',v]);width=v;surface.content=null;}},height:{get:()=>height,set:(v)=>{surface.resizes.push(['height',v]);height=v;surface.content=null;}},src:{set(){throw new Error('Visible canvas must not receive image src');}}});
    const context={drawImage(image,x,y,w,h){surface.draws.push([image.src,x,y,w,h]);surface.content=image.src;},clearRect(){throw new Error('Same-sized frame updates must not clear last good pixels');}};
    surface.getContext=(kind,options)=>{assert.equal(kind,'2d');assert.deepEqual(options,{alpha:false});surface.contextCalls++;return context;};
    return surface;
}
function makeImage({decode=true}={}) {
    const image={src:'',naturalWidth:1280,naturalHeight:800,onload:null,onerror:null,removeAttribute(name){if(name==='src')this.src='';}};
    if(decode) image.decode=function(){return new Promise((resolve,reject)=>decodes.push({image:this,source:this.src,resolve,reject}));};
    return image;
}
const surface=makeCanvas();
let generation=1,active='p';
const presenter=createFramePresenter(surface,{createImage:()=>makeImage(),onFrame(frame,target){delivered.push(frame);assert.equal(target,surface,'persistent geometry surface');},onError(frame,error){errors.push({frame,error});},isCurrent(frame){return frame.generation===generation&&frame.id===active;}});
const frame=(sequence,extra={})=>({id:'p',generation,sequence,source:`data:frame-${sequence}`,...extra});

// New frames coalesce without cancelling the active decode or exposing undecoded pixels.
const first=presenter.show(frame(1)); const pending=[];
for(let i=2;i<=100;i++)pending.push(presenter.show(frame(i)));
assert.equal(surface.content,null); assert.equal(surface.draws.length,0); assert.equal(decodes.length,1);
assert.equal(decodes[0].image.src,'data:frame-1'); assert.equal(await pending[0],false);
decodes[0].resolve(); assert.equal(await first,true); await flush();
assert.equal(surface.content,'data:frame-1');assert.equal(delivered[0].sequence,1);
assert.equal(decodes.length,2);assert.equal(decodes[1].source,'data:frame-100');
const next=presenter.show(frame(101));decodes[1].resolve();assert.equal(await pending.at(-1),true);await flush();
assert.equal(surface.content,'data:frame-100');decodes[2].resolve();assert.equal(await next,true);await flush();
assert.equal(surface.content,'data:frame-101');assert.deepEqual(surface.resizes,[],'same-sized frames never reset canvas pixels/context');assert.equal(surface.contextCalls,1);

// Continued stream: stable DOM surface and backing store, no replaceWith/src/clearRect calls.
for(let i=110;i<170;i++) {const shown=presenter.show(frame(i));decodes.at(-1).resolve();assert.equal(await shown,true);await flush();}
assert.equal(surface.draws.length,63);assert.deepEqual(surface.resizes,[]);assert.equal(surface.contextCalls,1);
const drawsBeforeError=surface.draws.length,lastGood=surface.content;
const bad=presenter.show(frame(170));decodes.at(-1).reject(new Error('EncodingError'));assert.equal(await bad,false);await flush();
assert.equal(errors.length,1);assert.equal(surface.content,lastGood);assert.equal(surface.draws.length,drawsBeforeError);
const invalidSize=presenter.show(frame(171));decodes.at(-1).image.naturalWidth=0;decodes.at(-1).resolve();assert.equal(await invalidSize,false);await flush();
assert.equal(surface.content,lastGood);assert.deepEqual(surface.resizes,[],'bad frame cannot clear good pixels');assert.equal(errors.length,2);

// Resize only when a successfully decoded actual frame changes dimensions.
const resized=presenter.show(frame(172));decodes.at(-1).image.naturalWidth=390;decodes.at(-1).image.naturalHeight=844;decodes.at(-1).resolve();assert.equal(await resized,true);await flush();
assert.deepEqual(surface.resizes,[['width',390],['height',844]]);assert.deepEqual(surface.draws.at(-1),['data:frame-172',0,0,390,844]);
const sameSize=presenter.show(frame(173));decodes.at(-1).image.naturalWidth=390;decodes.at(-1).image.naturalHeight=844;decodes.at(-1).resolve();assert.equal(await sameSize,true);await flush();assert.equal(surface.resizes.length,2);

// Ownership/completion clear invalidate queue without changing the current bitmap or blocking new owners.
const oldGeneration=presenter.show(frame(174));generation=2;decodes.at(-1).resolve();assert.equal(await oldGeneration,false);await flush();
const oldPreview=presenter.show(frame(175));active='other';decodes.at(-1).resolve();assert.equal(await oldPreview,false);await flush();active='p';
const beforeClear=presenter.show(frame(176)),oldDecode=decodes.at(-1),queuedBeforeClear=presenter.show(frame(177));presenter.clear();assert.equal(await beforeClear,false);assert.equal(await queuedBeforeClear,false);
const afterClear=presenter.show(frame(178));assert.equal(decodes.at(-1).source,'data:frame-178');oldDecode.resolve();await flush();assert.equal(surface.content,'data:frame-173');
decodes.at(-1).resolve();assert.equal(await afterClear,true);await flush();assert.equal(surface.content,'data:frame-178');
const beforeDestroy=presenter.show(frame(179)),destroyedDecode=decodes.at(-1);presenter.destroy();assert.equal(await beforeDestroy,false);destroyedDecode.resolve();await flush();
assert.equal(await presenter.show(frame(180)),false);assert.equal(surface.content,'data:frame-178');

// Legacy load/error path without decode() paints the same persistent canvas and retains last-good on failure.
const fallbackSurface=makeCanvas();let fallbackDecoder,fallbackDelivered=0,fallbackErrors=0;
const fallback=createFramePresenter(fallbackSurface,{createImage:()=>fallbackDecoder=makeImage({decode:false}),onFrame(){fallbackDelivered++;},onError(){fallbackErrors++;}});
const loaded=fallback.show(frame(1));fallbackDecoder.onload();assert.equal(await loaded,true);await flush();assert.equal(fallbackDelivered,1);assert.equal(fallbackSurface.content,'data:frame-1');
const failed=fallback.show(frame(2));fallbackDecoder.onerror();assert.equal(await failed,false);await flush();assert.equal(fallbackErrors,1);assert.equal(fallbackSurface.content,'data:frame-1');fallback.destroy();
console.log('sites_frame: persistent canvas no DOM/src swaps or same-size resets, serial decode/latest queue, 60frame paint stability, dimension changes, last-good/errors/load fallback, ownership/completion clear/destroy PASS');
