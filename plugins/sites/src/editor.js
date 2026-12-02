// Runs only in a dedicated CDP isolated world; never in the FORGE document.
(() => {
 if (globalThis.__forgeEditor) return;
 let selected = null, undo = [], redo = [], changes = [], masked = [];
 const limit = (s,n=600) => String(s||'').slice(0,n);
 const sensitive = el => el.matches('input,textarea,select,[contenteditable]') || /password|secret|token|credit|card[-_]?number|cc[-_]?number|authorization/i.test([el.id,el.getAttribute('name'),el.getAttribute('autocomplete')].join(' '));
 function selector(el) { const parts=[]; for(let p=el;p&&p.nodeType===1&&parts.length<7;p=p.parentElement){if(p.id){parts.unshift('#'+CSS.escape(p.id));break;}let s=p.localName;const siblings=p.parentElement?[...p.parentElement.children].filter(x=>x.localName===p.localName):[];if(siblings.length>1)s+=':nth-of-type('+(siblings.indexOf(p)+1)+')';parts.unshift(s);}return parts.join(' > '); }
 function safeText(el){let out='';const walker=document.createTreeWalker(el,NodeFilter.SHOW_TEXT,{acceptNode(n){for(let p=n.parentElement;p;p=p.parentElement){if(sensitive(p)||p.matches('script,style,noscript'))return NodeFilter.FILTER_REJECT;if(p===el)break;}return NodeFilter.FILTER_ACCEPT;}});let n;while((n=walker.nextNode())&&out.length<600)out+=n.textContent+' ';return limit(out);}
 function info(el){ const r=el.getBoundingClientRect(),s=getComputedStyle(el); return {selector:selector(el),tag:el.localName,text:sensitive(el)?'[redacted]':safeText(el),frame_url:location.origin+location.pathname,rect:{x:r.x,y:r.y,width:r.width,height:r.height},styles:Object.fromEntries(['width','height','margin','padding','color','backgroundColor','fontSize','borderRadius'].map(k=>[k,s[k]]))}; }
 function pick(x,y){ let el=document.elementFromPoint(x,y);if(!el)return null; if(el.closest('[data-forge-overlay]'))return null;selected=el;return info(el); }
 function state(){return {selected:selected&&selected.isConnected?info(selected):null,changes};}
 function mutate(kind,before,after,apply,revert,element){if(changes.length>=100)throw Error('Достигнут лимит 100 правок: отправьте или сбросьте изменения');apply();const change={id:crypto.randomUUID(),kind,element,before,after};changes.push(change);undo.push({change,apply,revert});redo=[];return state();}
 const safe={width:/^(auto|\d{1,4}(\.\d+)?(px|%|em|rem|vw|vh)?)$/,height:/^(auto|\d{1,4}(\.\d+)?(px|%|em|rem|vw|vh)?)$/,margin:/^[\d.\s%a-z-]{1,80}$/,padding:/^[\d.\s%a-z-]{1,80}$/,color:/^[#\w(),.\s%/-]{1,80}$/,backgroundColor:/^[#\w(),.\s%/-]{1,80}$/,fontSize:/^[\d.]{1,6}(px|em|rem|%)$/,borderRadius:/^[\d.\s%a-z]{1,80}$/};
 globalThis.__forgeEditor={
  run(a){
   if(a.type==='select')return {element:pick(a.x,a.y),...state()};
   if(a.type==='undo'){const op=undo.pop();if(op){op.revert();redo.push(op);changes.pop();}return state();}
   if(a.type==='redo'){const op=redo.pop();if(op){op.apply();undo.push(op);changes.push(op.change);}return state();}
   if(a.type==='reset'){while(undo.length)undo.pop().revert();changes=[];redo=[];return state();}
   if(a.type==='mask'){masked=[];for(const el of document.querySelectorAll('input,textarea,select,[contenteditable],iframe')){masked.push([el,el.style.visibility,el.style.getPropertyPriority('visibility')]);el.style.setProperty('visibility','hidden','important');}for(const el of document.querySelectorAll('[id],[name],[autocomplete]')){if(sensitive(el)&&!masked.some(x=>x[0]===el)){masked.push([el,el.style.visibility,el.style.getPropertyPriority('visibility')]);el.style.setProperty('visibility','hidden','important');}}return {};}
   if(a.type==='unmask'){for(const [el,value,priority] of masked)el.style.setProperty('visibility',value,priority);masked=[];return {};}
   if(a.type==='state')return state();
   if(a.type==='commit'){undo=[];redo=[];changes=[];return state();}
   if(a.type==='remove_change'){const keep=undo.filter(op=>op.change.id!==a.id);while(undo.length)undo.pop().revert();changes=[];redo=[];for(const op of keep){op.apply();undo.push(op);changes.push(op.change);}return state();}
   if(a.type==='region'){const el={selector:'[visual region]',tag:'region',text:'',frame_url:location.origin+location.pathname,rect:{x:a.x,y:a.y,width:a.width,height:a.height},region:true};selected=null;return {selected:el,changes};}
   if(!selected||!selected.isConnected)throw Error('Выберите доступный DOM-элемент; для canvas/внешнего frame используйте область.');
   const el=selected, element=info(el);
   if(['canvas','iframe','video'].includes(el.localName))throw Error('Для этого элемента доступна аннотация области.');
   if(a.type==='edit'){
    const k=a.property,v=String(a.value);
    if(k==='text'){if(sensitive(el)||el.querySelector('input,textarea,select,[contenteditable]'))throw Error('Редактирование чувствительных полей здесь недоступно');if(v.length>10000)throw Error('Слишком длинный текст');const nodes=[...el.childNodes],before=safeText(el);return mutate('text',before,v,()=>el.replaceChildren(document.createTextNode(v)),()=>el.replaceChildren(...nodes),element);}
    if(!safe[k]||!safe[k].test(v)||!CSS.supports(k.replace(/[A-Z]/g,m=>'-'+m.toLowerCase()),v))throw Error('Недопустимое свойство или значение CSS');
    const before=el.style[k];return mutate('style:'+k,before,v,()=>el.style[k]=v,()=>el.style[k]=before,element);
   }
   if(a.type==='move'){
    if(a.mode==='free'){const before=el.style.transform,after='translate('+Number(a.x)+'px, '+Number(a.y)+'px) '+before;return mutate('move:free',{transform:before},{transform:after,dx:a.x,dy:a.y},()=>el.style.transform=after,()=>el.style.transform=before,element);}
    const target=document.elementFromPoint(a.x,a.y);if(!target||target===el||el.contains(target))throw Error('Выберите другую позицию');
    const beforeParent=el.parentNode,beforeNext=el.nextSibling,r=target.getBoundingClientRect();
    const asContainer=target.children.length>0&&['flex','grid'].includes(getComputedStyle(target).display);
    const parent=asContainer?target:target.parentNode,layout=parent?getComputedStyle(parent):null,horizontal=layout&&(layout.display.includes('grid')||(layout.display==='flex'&&layout.flexDirection.startsWith('row'))),before=horizontal?a.x<r.x+r.width/2:a.y<r.y+r.height/2,ref=asContainer?null:(before?target:target.nextSibling);
    if(!parent||el.contains(parent))throw Error('Невозможный перенос');
    return mutate('move:reorder',{parent:selector(beforeParent),next:beforeNext&&beforeNext.nodeType===1?selector(beforeNext):null},{parent:selector(parent),before:ref&&ref.nodeType===1?selector(ref):null,x:a.x,y:a.y},()=>parent.insertBefore(el,ref&&ref.parentNode===parent?ref:null),()=>beforeParent.insertBefore(el,beforeNext&&beforeNext.parentNode===beforeParent?beforeNext:null),element);
   }
   throw Error('Unknown editor action');
  }
 };
})()
