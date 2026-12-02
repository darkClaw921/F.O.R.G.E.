import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const data = (source) => `data:text/javascript;base64,${Buffer.from(source).toString('base64')}`;
const model = data(await readFile(new URL('../../static/js/sites/model.js', import.meta.url), 'utf8'));
const address = data((await readFile(new URL('../../static/js/sites/address.js', import.meta.url), 'utf8')).replace("'./model.js'", JSON.stringify(model)));
const sources = {
    './api.js': 'export const unused = true;',
    './motion.js': 'export const createSiteMotion = () => ({update(){},frame(){},activate(){},invalidate(){},visible(){},fail(){},destroy(){}}); export async function resumeSitesVisibility({load,mayResume,resume}) { await load(); if(mayResume()) resume(); }',
    './frame.js': 'export const createFramePresenter = (image, options) => { globalThis.__sitesFrameFixture = {image,options,clears:0}; return {clear(){globalThis.__sitesFrameFixture.clears++;},destroy(){},show(){}}; };',
    './address.js': null,
    '../core/state.js': 'export const state = {sessions:[],remoteSessions:new Map()};',
    '../core/api.js': 'export const withServerParam = (path, origin) => origin && origin !== "local" ? `${path}?server=${origin}` : path; export function parseGlobalId(s){ if(!s)return {id:"",origin:"local"}; const at=s.indexOf("::"); return at<0?{id:s,origin:"local"}:{id:s.slice(at+2),origin:s.slice(0,at)}; }',
    '../core/auth.js': 'export const withWsToken = (url) => url;',
    './model.js': null,
};
let source = await readFile(new URL('../../static/js/sites/main.js', import.meta.url), 'utf8');
for (const [path, body] of Object.entries(sources)) source = source.replace(JSON.stringify(path).replaceAll('"', "'"), JSON.stringify(path === './model.js' ? model : path === './address.js' ? address : data(body)));

class Element extends EventTarget {
    constructor(tag) { super(); this.tagName = tag.toUpperCase(); this.children = []; this.dataset = {}; this.style = {}; this.attributes = new Map(); this.value = ''; this.disabled = false; this.hidden = false; this._text = ''; const classes = new Set(); this.classList = { add: (...s) => s.forEach((x) => classes.add(x)), remove: (...s) => s.forEach((x) => classes.delete(x)), toggle: (s, value) => value ? classes.add(s) : classes.delete(s) }; }
    append(...children) { this.children.push(...children); }
    replaceChildren(...children) { this.children = children; this._text = ''; }
    set textContent(value) { this._text = value; this.children = []; }
    get textContent() { return this._text + this.children.map((c) => c.textContent).join(''); }
    setAttribute(name, value) { this.attributes.set(name, value); }
    getAttribute(name) { return this.attributes.get(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    contains(target) { return target === this || this.children.some((c) => c.contains(target)); }
    focus() { document.activeElement = this; }
    querySelectorAll(selector) { const all = this.children.flatMap((c) => [c, ...c.querySelectorAll(selector)]); return selector === '[data-mode]' ? all.filter((c) => c.dataset.mode) : all; }
}
const body = new Element('body');
globalThis.document = Object.assign(new EventTarget(), { hidden: false, activeElement: body, body, createElement: (tag) => new Element(tag) });
globalThis.window = new EventTarget();
globalThis.location = { href: 'http://forge.test/', protocol: 'http:' };
globalThis.sessionStorage = {getItem(){return null;},setItem(){},removeItem(){}};
class Socket { static instances=[]; constructor(){this.readyState=0;Socket.instances.push(this);} send(){} close(){this.readyState=3;} }
const {createSitesView} = await import(data(source));
const find = (root, predicate) => [root, ...root.children.flatMap((c) => all(c))].find(predicate);
const all = (root) => [root, ...root.children.flatMap((c) => all(c))];
const labelled = (root, label) => find(root, (el) => el.getAttribute('aria-label') === label);
const button = (root, text) => find(root, (el) => el.tagName === 'BUTTON' && el.textContent === text);
const flush = () => new Promise((resolve) => setImmediate(resolve));
const submit = (form) => { const event = new Event('submit', {cancelable: true}); form.dispatchEvent(event); assert.equal(event.defaultPrevented, true); };
const click = (el) => { assert.equal(el.disabled, false); el.dispatchEvent(new Event('click')); };

// Manual opening has no terminal context. Merely submitting a URL must never choose an agent.
const root = new Element('section');
const opened = [];
let selectedContext = {};
const api = { async action(){}, async listPreviews(){return [];}, async openPreview(body){opened.push({...body}); return {id:'preview-1',url:body.url,origin:{session:body.session,pane_id:'%4'},history:[],changes:[]};} };
const view = createSitesView(root, {api, Socket, wsToken:(url)=>url, getContext:()=>selectedContext, getContexts:()=>[{session:'11',origin:'local'},{session:'11',origin:'remote-b'},{session:'11',origin:'local'},{}]});
await view.show();
const input = labelled(root, 'Адрес сайта');
const form = find(root, (el)=>el.className === 'sites-address');
assert.equal(document.activeElement, input);
assert.equal(input.disabled, false);
assert.equal(form.noValidate, true, 'scheme-less addresses must reach production URL normalizer before browser constraint validation');
input.value = 'localhost:3000/path';
submit(form); await flush();
assert.equal(opened.length, 0, 'no automatic first-session selection');
assert.equal(input.value, 'localhost:3000/path');
const sessions = labelled(root, 'Сессия агента для сайта');
assert.equal(sessions.children.length, 3, 'placeholder + local11 + remote11; duplicate and invalid sessions omitted');
const confirmOpen = button(root, 'Открыть сайт');
assert.equal(confirmOpen.disabled, true);
assert.equal(document.activeElement, sessions);
// Changing the terminal context while the chooser is visible cannot redirect the explicit choice.
selectedContext = {session:'unrelated',origin:'other-server'};
sessions.value = '1'; sessions.dispatchEvent(new Event('change')); click(confirmOpen); await flush();
assert.deepEqual(opened, [{url:'http://localhost:3000/path',session:'11',server:'remote-b'}]);
view.destroy();

// Existing exact-pane ambiguity remains a second explicit choice; no request drops the chosen origin.
const paneRoot = new Element('section');
const paneCalls = [];
const paneApi = { async action(){}, async listPreviews(){return [];}, async openPreview(body){paneCalls.push({...body}); if(!body.pane_id) throw Object.assign(new Error('ambiguous'), {status:409,panes:[{pane_id:'%20',label:'Codex20'},{pane_id:'%21',label:'Codex21'}]}); return {id:'p2',url:body.url,origin:{session:body.session,pane_id:body.pane_id},history:[],changes:[]};} };
const paneView = createSitesView(paneRoot,{api:paneApi,Socket,wsToken:(url)=>url,getContext:()=>({}),getContexts:()=>[{session:'remote::11',origin:'remote'}]});
await paneView.show(); labelled(paneRoot,'Адрес сайта').value='example.test'; submit(find(paneRoot,(el)=>el.className==='sites-address')); await flush();
const paneSession=labelled(paneRoot,'Сессия агента для сайта'); paneSession.value='0'; paneSession.dispatchEvent(new Event('change')); click(button(paneRoot,'Открыть сайт')); await flush();
assert.equal(paneCalls.length,1); assert.equal(button(paneRoot,'Codex21').disabled,false);
click(button(paneRoot,'Codex21')); await flush();
assert.deepEqual(paneCalls,[{url:'http://example.test/',session:'11',server:'remote'},{url:'http://example.test/',session:'11',server:'remote',pane_id:'%21'}]);
paneView.destroy();

// No session is a clear recoverable state, and the pasted address survives.
const emptyRoot = new Element('section'); const emptyView=createSitesView(emptyRoot,{api:{listPreviews:async()=>[]},Socket}); await emptyView.show();
labelled(emptyRoot,'Адрес сайта').value='localhost:1234'; submit(find(emptyRoot,(el)=>el.className==='sites-address')); await flush();
assert.match(emptyRoot.textContent,/Нет доступных сессий/); assert.equal(labelled(emptyRoot,'Адрес сайта').value,'localhost:1234'); emptyView.destroy();
// A transport connection is not a displayed image. Missing/failed first image gets manual recovery.
const originalSetTimeout=globalThis.setTimeout, originalClearTimeout=globalThis.clearTimeout;
const deadlines=[];
globalThis.setTimeout=(callback,delay)=>{const timer={callback,delay,cancelled:false};deadlines.push(timer);return timer;};
globalThis.clearTimeout=(timer)=>{if(timer)timer.cancelled=true;};
const frameRoot=new Element('section');
const frameView=createSitesView(frameRoot,{api:{listPreviews:async()=>[],action:async()=>{},openPreview:async(body)=>({id:'frames',url:body.url,origin:{session:'11',pane_id:'%3'},history:[],changes:[]})},Socket,wsToken:(url)=>url});
await frameView.show(); await frameView.openSite('http://example.test/',{session:'11'});
const stage=find(frameRoot,(el)=>el.className==='sites-stage');
assert.equal(__sitesFrameFixture.image.tagName,'CANVAS','frame geometry uses a persistent canvas surface');
assert.equal(stage.hidden,true,'no broken-img alt strip before a decoded image');
let currentSocket=Socket.instances.at(-1); currentSocket.onopen();
assert.match(frameRoot.textContent,/Получаю изображение/); assert.doesNotMatch(frameRoot.textContent,/Сайт подключён/);
assert.equal(deadlines.at(-1).delay,8000);
__sitesFrameFixture.options.onError();
assert.equal(deadlines.at(-1).cancelled,true,'decode error cancels handshake timer');
assert.equal(stage.hidden,true); assert.ok(button(frameRoot,'Повторить подключение'));
click(button(frameRoot,'Повторить подключение')); currentSocket=Socket.instances.at(-1); currentSocket.onopen();
deadlines.at(-1).callback(); assert.match(frameRoot.textContent,/Сайт не прислал изображение/);
click(button(frameRoot,'Повторить подключение')); currentSocket=Socket.instances.at(-1); currentSocket.onopen();
const imageBefore=__sitesFrameFixture.image;
__sitesFrameFixture.options.onFrame({id:'frames',sequence:1},imageBefore);
assert.equal(stage.hidden,false); assert.match(frameRoot.textContent,/Сайт подключён/); assert.equal(deadlines.at(-1).cancelled,true);
const beforeCompletionClears=__sitesFrameFixture.clears;
currentSocket.onmessage({data:JSON.stringify({type:'state',preview:{id:'frames',url:'http://example.test/',origin:{session:'11'},history:[{id:'done',status:'completed'}],changes:[]}})});
assert.equal(__sitesFrameFixture.clears,beforeCompletionClears+1,'completed state discards queued frames received before the completion fence');
assert.equal(stage.hidden,false,'completion clear retains displayed good image');
__sitesFrameFixture.options.onError(); assert.equal(stage.hidden,false,'later corrupt frames retain last good content');
frameView.hide(); assert.equal(deadlines.at(-1).cancelled,true); frameView.destroy();
globalThis.setTimeout=originalSetTimeout;globalThis.clearTimeout=originalClearTimeout;
console.log('sites_manual_open: real view manual URL form, focus, normalized scheme-less address, explicit local/remote session selection, immutable routing,409 physical-pane picker no-session recovery, first-frame status/deadline/manual reconnect and completion queue fence PASS');
