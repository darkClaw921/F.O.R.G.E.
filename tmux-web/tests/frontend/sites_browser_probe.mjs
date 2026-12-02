// Runs the production Sites UI with fixture-only APIs and browser frames.
const report = { checks: [], failures: [], errors: [], width: innerWidth };
const out = document.getElementById('sites-probe-result');
const ok = (condition, label) => { report.checks.push(label); if (!condition) report.failures.push(label); };
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const wait = async (fn) => { for (let i=0;i<150;i++) { if(fn())return; await sleep(20); } throw new Error('Sites fixture timed out'); };
window.addEventListener('error', (e) => report.errors.push(e.message));
window.addEventListener('unhandledrejection', (e) => report.errors.push(String(e.reason)));
try {
    const nativeFetch = window.fetch.bind(window);
    window.fetch = (input, init) => {
        const path = new URL(typeof input === 'string' ? input : input.url, location.href).pathname;
        if (path === '/api/sites/status') return Promise.resolve(new Response(JSON.stringify({enabled:true})));
        if (path === '/api/sites/previews' || path === '/api/sites/history') return Promise.resolve(new Response('[]'));
        return nativeFetch(input, init);
    };
    const { createSitesView, initSites } = await import('/js/sites/main.js');
    const { switchTab } = await import('/js/tabs/tabs.js');
    const { state } = await import('/js/core/state.js');
    switchTab('sites'); await wait(() => document.querySelector('#sites-view .sites-address'));
    ok(state.activeTab === 'sites' && !document.getElementById('sites-view').hidden && document.getElementById('sites-toggle').classList.contains('active'), 'Production tab switch mounts Sites and highlights top navigation');
    switchTab('terminal'); await sleep(40);
    ok(document.getElementById('sites-view').hidden && state.activeTab === 'terminal', 'Production terminal return hides Sites');
    ok(getComputedStyle(document.getElementById('sites-view')).display === 'none' && document.getElementById('sites-view').getClientRects().length === 0, 'Hidden Sites root leaves the layout after returning to Terminal');
    ok(document.getElementById('terminal').getBoundingClientRect().height > 0, 'Returning to Terminal restores a nonzero terminal viewport');
    initSites().destroy(); window.fetch = nativeFetch;
    const host = document.createElement('div'); host.style.cssText = 'position:fixed;inset:0;z-index:10000;height:100vh;width:100vw;'; document.body.append(host);
    if (new URLSearchParams(location.search).get('theme') === 'light') {
        const vars = {'--bg':'#f6f8fa','--bg-elev':'#fff','--fg':'#24292f','--fg-dim':'#57606a','--bg-input':'#f6f8fa','--border-input':'#d0d7de','--accent':'#0969da','--fg-on-accent':'#fff'};
        for(const [k,v]of Object.entries(vars))document.documentElement.style.setProperty(k,v);
    }
    const calls = [], sockets = [], records = new Map(); let seq = 0, ambiguous = false, pending = false, confirmed = true;
    const clone = (v) => structuredClone(v);
    const element = {selector:'#hero',tag:'h1',text:'Example title',frame_url:'http://localhost:3000/',rect:{x:100,y:120,width:420,height:90},styles:{color:'rgb(30, 45, 70)',width:'420px'}};
    const cv = document.createElement('canvas');cv.width=1280;cv.height=800;const ctx=cv.getContext('2d');ctx.fillStyle='#f1f5fa';ctx.fillRect(0,0,1280,800);ctx.fillStyle='#132b50';ctx.font='48px sans-serif';ctx.fillText('Your website, with clear feedback',100,180);ctx.font='24px sans-serif';ctx.fillText('Choose an element and show the change you need.',100,245);ctx.fillStyle='#315fbb';ctx.fillRect(100,300,260,65);ctx.fillStyle='#fff';ctx.fillText('Start working',140,342);
    const jpeg=cv.toDataURL('image/jpeg').split(',')[1];
    class Socket {
        constructor(url){this.url=url;this.readyState=0;sockets.push(this);queueMicrotask(()=>{this.readyState=1;this.onopen?.();this.emit({type:'frame',data:jpeg,width:1280,height:800});});}
        send(raw){calls.push({socket:JSON.parse(raw),url:this.url});}
        emit(value){this.onmessage?.({data:JSON.stringify(value)});}
        close(){this.readyState=3;}
    }
    const api = {
        async listPreviews(){return [];}, async listHistory(){return [...records.values()].map(clone);},
        async openPreview(body){calls.push({open:clone(body)});if(ambiguous&&!body.pane_id){const e=new Error('choose');e.status=409;e.panes=[{session:body.session,pane_id:'%11',label:'Codex'},{session:body.session,pane_id:'%22',label:'Claude'}];throw e;}const p={id:`preview-${++seq}`,url:body.url,title:`Website ${seq}`,origin:{session:body.session,pane_id:body.pane_id||'%11',pane_pid:100,fingerprint:'fixed'},selected:null,changes:[],history:[],visible:true,pending_reload:false};records.set(p.id,p);return clone(p);},
        async action(id,action,origin){calls.push({id,action:clone(action),origin});const p=records.get(id);if(action.type==='select'){p.selected=clone(element);return clone(element);}if(action.type==='region'){p.selected={...clone(element),selector:'',region:true,rect:action};}if(action.type==='edit'){p.changes.push({id:`change-${p.changes.length}`,kind:'edit',element:clone(p.selected),before:{},after:{[action.property]:action.value}});p.selected.styles[action.property]=action.value;}if(action.type==='move')p.changes.push({id:'move',kind:action.mode,element:clone(p.selected),before:{},after:action});if(action.type==='undo')p.changes.pop();if(action.type==='remove_change')p.changes=p.changes.filter(x=>x.id!==action.id);if(action.type==='reset')p.changes=[];if(action.type==='navigate'){p.url=action.url;p.changes=[];}return clone(p);},
        async sendBatch(id,comment,origin,batchId){calls.push({send:id,comment,origin,batchId});const p=records.get(id);if(batchId){const old=p.history.find(x=>x.id===batchId);old.status=pending?'pending':'sent';return clone(old);}const b={id:`batch-${p.history.length}`,comment,changes:clone(p.changes),status:pending?'pending':'sent',reason:pending?'Панель занята':'',created_at:'2026-10-29'};p.history.push(b);if(!pending)p.changes=[];return clone(b);},
        async getPreview(id){return clone(records.get(id));},async closePreview(id){calls.push({close:id});records.delete(id);},
    };
    const ui=createSitesView(host,{api,Socket,confirm:()=>confirmed,wsToken:(u)=>u});await ui.show();
    const q=(selector)=>host.querySelector(selector);const byText=(text)=>[...host.querySelectorAll('button')].find(b=>b.textContent===text);
    await ui.openSite('http://localhost:3000',{session:'agent-session',origin:'local'});
    await wait(()=>!q('.sites-stage').hidden&&q('.sites-frame').width>0&&q('.sites-frame').height>0);
    ok(calls.find(x=>x.open)?.open.session==='agent-session','Opening pins originating session');
    ok(q('.sites-origin').textContent.includes('%11'),'Pinned physical pane is visible');
    ok(sockets[0].url.endsWith('/ws/sites/preview-1'),'Browser frames use target-specific websocket');
    byText('Выбрать').click();
    const stage=q('.sites-stage');const r=q('.sites-frame').getBoundingClientRect();
    stage.dispatchEvent(new PointerEvent('pointerdown',{clientX:r.left+r.width/4,clientY:r.top+r.height/4,pointerId:1,bubbles:true}));
    stage.dispatchEvent(new PointerEvent('pointerup',{clientX:r.left+r.width/4,clientY:r.top+r.height/4,pointerId:1,bubbles:true}));
    await wait(()=>q('input[name="color"]').disabled===false);
    ok(q('.sites-selection-detail').textContent.includes('#hero'),'Inspection renders selector using text nodes');
    const selected=calls.find(x=>x.action?.type==='select');ok(Math.abs(selected.action.x-320)<1,'Pointer coordinates scale to browser viewport');
    q('input[name="color"]').value='#ff0000';host.querySelector('button[title="Применить: Цвет текста"]').click();await wait(()=>q('.sites-change'));
    ok(calls.some(x=>x.action?.type==='edit'&&x.action.value==='#ff0000'),'Property edits send typed backend command');
    byText('↶').click();await wait(()=>!q('.sites-change'));ok(calls.some(x=>x.action?.type==='undo'),'Undo reaches page editor');
    q('input[name="width"]').value='500px';host.querySelector('button[title="Применить: Ширина"]').click();await wait(()=>q('.sites-change'));
    q('.sites-change button').click();await wait(()=>!q('.sites-change'));ok(calls.some(x=>x.action?.type==='remove_change'),'Individual change removal reaches editor');
    for(const mode of ['free','reorder']){host.querySelector(`[data-mode="${mode}"]`).click();stage.dispatchEvent(new PointerEvent('pointerdown',{clientX:r.left+r.width/4,clientY:r.top+r.height/4,pointerId:2,bubbles:true}));stage.dispatchEvent(new PointerEvent('pointerup',{clientX:r.left+r.width/2,clientY:r.top+r.height/2,pointerId:2,bubbles:true}));await wait(()=>calls.some(x=>x.action?.type==='move'&&x.action.mode===mode));}
    ok(calls.some(x=>x.action?.type==='move'&&x.action.mode==='free'&&Math.abs(x.action.x-320)<1)&&calls.some(x=>x.action?.type==='move'&&x.action.mode==='reorder'&&Math.abs(x.action.x-640)<1),'Both drag tools send distinct delta vs viewport placement intents');
    q('.sites-comment').value='Move this heading above the button';q('.sites-comment').dispatchEvent(new Event('input',{bubbles:true}));await sleep(20);byText('Отправить агенту').click();await wait(()=>calls.some(x=>x.send));await wait(()=>q('.sites-comment').value==='');
    ok(calls.find(x=>x.send).send==='preview-1'&&calls.find(x=>x.send).comment.includes('heading'),'Batch goes to original preview with human instruction');
    ok(q('.sites-history').textContent.includes('Передано агенту'),'Sent batch appears in history');
    ok(!!q('.sites-agent-motion') && q('.sites-motion-status').dataset.phase === 'working', 'Sent element owns the transparent working material');
    records.get('preview-1').history[0].status='completed'; sockets[0].emit({type:'state',preview:clone(records.get('preview-1'))});
    await sleep(80); ok(q('.sites-motion-status').dataset.phase === 'awaiting-frame' && !!q('.sites-agent-motion'), 'Completion waits for a subsequently decoded browser frame');
    sockets[0].emit({type:'frame',data:jpeg,width:1280,height:800}); await wait(()=>!q('.sites-agent-motion'));
    ok(q('.sites-motion-status').hidden, 'New result frame fades and cleans up the material');

    pending=true;q('.sites-comment').value='Second request';q('.sites-comment').dispatchEvent(new Event('input',{bubbles:true}));byText('Отправить агенту').click();await wait(()=>q('.sites-history').textContent.includes('Ожидает отправки'));
    ok(q('.sites-comment').value==='Second request'&&q('.sites-history').textContent.includes('Панель занята'),'Blocked delivery preserves comment and pending reason');
    ok(!q('.sites-agent-motion') && q('.sites-motion-status').hidden, 'Pending delivery never leaves a working animation');
    q('.sites-comment').value='New draft while old batch is pending';q('.sites-comment').dispatchEvent(new Event('input',{bubbles:true}));pending=false;byText('Повторить отправку').click();await wait(()=>calls.some(x=>x.batchId==='batch-1'));await sleep(30);ok(calls.find(x=>x.batchId==='batch-1').comment==='Second request'&&q('.sites-comment').value==='New draft while old batch is pending','History retry pins original batch id and preserves newer comment');
    confirmed=false;byText('↻').click();await sleep(30);ok(!calls.some(x=>x.action?.type==='reload'),'Draft protects manual reload when user cancels');confirmed=true;
    ambiguous=true;await ui.openSite('https://example.com/',{session:'second-session',origin:'remote-a'});await wait(()=>byText('Claude'));byText('Claude').click();await wait(()=>records.size===2);
    ok(calls.filter(x=>x.open).at(-1).open.pane_id==='%22','Ambiguous source requires explicit physical pane choice');
    await wait(()=>sockets.length===2);ok(sockets.at(-1).url.includes('server=remote-a'),'Remote preview websocket retains original server');
    await wait(()=>!stage.hidden&&q('.sites-frame').width>0&&q('.sites-frame').height>0);
    byText('Выбрать').click();const r2=q('.sites-frame').getBoundingClientRect();stage.dispatchEvent(new PointerEvent('pointerdown',{clientX:r2.left+10,clientY:r2.top+10,pointerId:3,bubbles:true}));await wait(()=>calls.some(x=>x.id==='preview-2'&&x.action?.type==='select'));
    ok(calls.find(x=>x.id==='preview-2'&&x.action?.type==='select').origin==='remote-a','Remote edit REST retains original server');
    byText('Просмотр').click();
    const mouseStart=calls.length, mousePoint={clientX:r2.left+10,clientY:r2.top+10,pointerId:4,bubbles:true,cancelable:true};
    stage.dispatchEvent(new PointerEvent('pointerdown',{...mousePoint,ctrlKey:true,metaKey:true,shiftKey:true}));
    stage.dispatchEvent(new PointerEvent('pointermove',{...mousePoint,clientX:r2.left+20,altKey:true}));
    stage.dispatchEvent(new PointerEvent('pointerup',mousePoint));
    const mouseEvents=calls.slice(mouseStart).filter(x=>x.socket?.type==='mouse').map(x=>x.socket);
    ok(JSON.stringify(mouseEvents.map(x=>[x.event,x.modifiers]))===JSON.stringify([['mousePressed',14],['mouseMoved',1],['mouseReleased',0]]),'Browse pointer press, drag and release retain current modifier state in outgoing socket payloads');
    stage.dispatchEvent(new WheelEvent('wheel',{...mousePoint,ctrlKey:true,deltaY:120}));
    ok(calls.filter(x=>x.socket?.event==='mouseWheel').at(-1)?.socket.modifiers===2,'Control-wheel retains its modifier in outgoing socket payload');
    stage.dispatchEvent(new PointerEvent('pointerdown',{...mousePoint,pointerId:5,shiftKey:true}));
    stage.dispatchEvent(new PointerEvent('pointermove',{...mousePoint,pointerId:5,metaKey:true}));
    stage.dispatchEvent(new Event('pointercancel',{bubbles:true}));
    ok(calls.filter(x=>x.socket?.event==='mouseReleased').at(-1)?.socket.modifiers===4,'Pointer cancellation without modifier fields releases with last observed drag modifier state');
    stage.dispatchEvent(new KeyboardEvent('keydown',{key:'a',code:'KeyA',bubbles:true,cancelable:true}));ok(calls.some(x=>x.socket?.type==='text'&&x.socket.text==='a'),'Browse keyboard text reaches Chromium');
    stage.dispatchEvent(new WheelEvent('wheel',{clientX:r2.left+10,clientY:r2.top+10,deltaY:120,bubbles:true,cancelable:true}));ok(calls.filter(x=>x.socket?.event==='mouseWheel').at(-1)?.socket.modifiers===0,'Browse scrolling without modifiers remains a plain wheel event');
    stage.dispatchEvent(new KeyboardEvent('keydown',{key:'a',code:'KeyA',ctrlKey:true,bubbles:true,cancelable:true}));ui.hide();await sleep(20);ok(sockets.at(-1).readyState===3,'Hiding closes stream');ok(calls.some(x=>x.socket?.type==='key'&&x.socket.event==='keyUp'&&x.socket.key==='a'),'Hiding releases held browser keys before closing stream');
    await ui.show();await wait(()=>sockets.length===3);ok(sockets.at(-1).readyState===1,'Returning reconnects active preview');
    const size=host.getBoundingClientRect();ok(size.right<=innerWidth+1&&host.scrollWidth<=host.clientWidth+1,'Workbench fits viewport');
    ui.destroy();await sleep(20);ok(!host.children.length&&sockets.at(-1).readyState===3,'Destroy closes stream and removes UI');
    // Final visible state for screenshot inspection.
    ambiguous=false; const final=createSitesView(host,{api,Socket,confirm:()=>true,wsToken:u=>u});await final.show();await final.openSite('http://localhost:3000',{session:'agent-session',origin:'local'});await sleep(100); byText('Сохранённые задания').click(); await wait(()=>q('.sites-archive article'));ok(q('.sites-archive').textContent.includes('Move this heading'), 'Persisted batch history can be reviewed without reopening site');byText('Сохранённые задания').click();
}catch(error){report.failures.push(error.stack||String(error));}
report.failures.push(...report.errors);out.textContent=JSON.stringify(report);document.title=report.failures.length?'FAIL':'PASS';
