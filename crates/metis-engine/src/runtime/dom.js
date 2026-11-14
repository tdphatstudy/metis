(() => {
  'use strict';
  const initial = JSON.parse(globalThis.__metisInput);
  delete globalThis.__metisInput;
  const stringify = JSON.stringify;
  let count = 0;
  const nodes=new Map();const ids=new WeakMap();
  let idIndex=null;
  class Event {
    constructor(type, options = {}) { this.type=String(type); this.bubbles=!!options.bubbles; this.cancelable=!!options.cancelable; this.defaultPrevented=false; this.target=null; this.currentTarget=null; this.stopped=false; }
    preventDefault() { if(this.cancelable) this.defaultPrevented=true; }
    stopPropagation() { this.stopped=true; }
  }
  class Node {
    constructor(data) {
      if(++count > 50000) throw new RangeError('DOM node limit');
      nodes.set(count,this);ids.set(this,count);
      this.tag=data.tag; this.text=data.text || ''; this.attrs=Object.assign(Object.create(null),data.attrs);
      this.childNodes=[]; this.parentNode=null; this.listeners=Object.create(null);
      for(const child of data.children || []) this.appendChild(new Node(child));
      for(const [name,source] of Object.entries(this.attrs)){if(/^on[a-z]+$/.test(name))this[name]=new Function('event',source);}
    }
    get nodeType() { return this.tag==='#text'?3:this.tag==='#document'?9:1; }
    get tagName() { return this.tag.toUpperCase(); }
    get nodeName() { return this.tagName; }
    get children() { return this.childNodes.filter(n=>n.nodeType===1); }
    get firstChild() { return this.childNodes[0] || null; }
    get lastChild() { return this.childNodes[this.childNodes.length-1] || null; }
    get parentElement() { return this.parentNode?.nodeType===1?this.parentNode:null; }
    get textContent() { return this.nodeType===3?this.text:this.childNodes.map(n=>n.textContent).join(''); }
    set textContent(value) { if(this.nodeType===3) this.text=String(value); else this.replaceChildren(new Node({tag:'#text',text:String(value)})); }
    get innerText() { return this.textContent; }
    set innerText(value) { this.textContent=value; }
    get id() { return this.getAttribute('id') || ''; }
    set id(value) { this.setAttribute('id',value); }
    get className() { return this.getAttribute('class') || ''; }
    set className(value) { this.setAttribute('class',value); }
    get value() { if(this.tag==='textarea')return this.textContent;if(this.tag==='select'){const options=this.querySelectorAll('option');const option=options.find(o=>o.hasAttribute('selected'))||options[0];return option?.getAttribute('value') ?? option?.textContent ?? '';}return this.getAttribute('value') || ''; }
    set value(value) { value=String(value);if(this.tag==='textarea')this.textContent=value;else if(this.tag==='select'){for(const option of this.querySelectorAll('option')){if((option.getAttribute('value') ?? option.textContent)===value)option.setAttribute('selected','');else option.removeAttribute('selected');}}else this.setAttribute('value',value); }
    get checked() { return this.hasAttribute('checked'); }
    set checked(value) { if(value)this.setAttribute('checked','');else this.removeAttribute('checked'); }
    getAttribute(name) { name=String(name).toLowerCase();return Object.hasOwn(this.attrs,name)?this.attrs[name]:null; }
    setAttribute(name,value) { name=String(name).toLowerCase();this.attrs[name]=String(value);if(name==='id')idIndex=null; }
    removeAttribute(name) { name=String(name).toLowerCase();delete this.attrs[name];if(name==='id')idIndex=null; }
    hasAttribute(name) { return this.getAttribute(name)!==null; }
    appendChild(node) { return this.insertBefore(node,null); }
    insertBefore(node,ref) {
      if(!(node instanceof Node)) throw new TypeError('Expected Node');
      for(let p=this;p;p=p.parentNode) if(p===node) throw new Error('HierarchyRequestError');
      if(ref!==null && !this.childNodes.includes(ref)) throw new Error('NotFoundError');
      if(node===ref)return node;
      if(node.parentNode)node.parentNode.removeChild(node);
      const i=ref===null?this.childNodes.length:this.childNodes.indexOf(ref);
      this.childNodes.splice(i,0,node);node.parentNode=this;if(node.nodeType!==3)idIndex=null;return node;
    }
    removeChild(node) {const i=this.childNodes.indexOf(node);if(i<0)throw new Error('NotFoundError');this.childNodes.splice(i,1);node.parentNode=null;if(node.nodeType!==3)idIndex=null;return node;}
    remove() { if(this.parentNode)this.parentNode.removeChild(this); }
    replaceChildren(...nodes) {for(const n of this.childNodes){n.parentNode=null;if(n.nodeType!==3)idIndex=null;}this.childNodes=[];for(const n of nodes)this.appendChild(typeof n==='string'?new Node({tag:'#text',text:n}):n);}
    append(...nodes) { for(const n of nodes)this.appendChild(typeof n==='string'?new Node({tag:'#text',text:n}):n); }
    matches(selector) {
      selector=String(selector).trim();
      const parts=selector.match(/^(\*|[a-zA-Z][\w-]*)?((?:[.#][\w-]+)*)$/);
      if(!parts || !selector)throw new Error('Selector not supported');
      if(this.nodeType!==1)return false;
      if(parts[1] && parts[1]!=='*' && this.tag!==parts[1].toLowerCase())return false;
      for(const part of parts[2].match(/[.#][\w-]+/g)||[]) {if(part[0]==='#' ? this.id!==part.slice(1) : !this.className.split(/\s+/).includes(part.slice(1)))return false;}
      return true;
    }
    querySelectorAll(selector) {
      const result=[]; const parts=String(selector).trim().split(/\s+/);
      const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.matches(parts[parts.length-1])){let p=child.parentNode;let index=parts.length-2;while(p && index>=0){if(p.matches(parts[index]))index--;p=p.parentNode;}if(index<0)result.push(child);}visit(child);}};
      visit(this);return result;
    }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
    addEventListener(type,callback) { if(typeof callback==='function')(this.listeners[type] ||= []).push(callback); }
    removeEventListener(type,callback) { this.listeners[type]=(this.listeners[type]||[]).filter(f=>f!==callback); }
    dispatchEvent(event) {
      if(!(event instanceof Event))throw new TypeError('Expected Event');event.target=this;
      for(let node=this;node;node=event.bubbles?node.parentNode:null){event.currentTarget=node;for(const fn of [...node.listeners[event.type]||[]])fn.call(node,event);const handler=node['on'+event.type];if(typeof handler==='function')handler.call(node,event);if(event.stopped)break;}
      return !event.defaultPrevented;
    }
    get style() {
      const node=this;
      return new Proxy({}, {get(_,key){if(key==='setProperty')return (key,value)=>{const style=node.style;style[key]=value;};const name=(String(key).startsWith('--')?String(key):String(key).replace(/[A-Z]/g,c=>'-'+c.toLowerCase()));return (node.getAttribute('style')||'').split(';').map(s=>s.split(':')).find(p=>p[0].trim()===name)?.[1]?.trim() || '';},
        set(_,key,value){const name=(String(key).startsWith('--')?String(key):String(key).replace(/[A-Z]/g,c=>'-'+c.toLowerCase()));const declarations=(node.getAttribute('style')||'').split(';').filter(s=>s.split(':')[0].trim()!==name && s.trim());declarations.push(name+':'+String(value));node.setAttribute('style',declarations.join(';'));return true;}});
    }
    get classList() {
      const node=this;return {add(...names){node.className=[...new Set([...node.className.split(/\s+/).filter(Boolean),...names])].join(' ');},remove(...names){node.className=node.className.split(/\s+/).filter(n=>!names.includes(n)).join(' ');},contains(name){return node.className.split(/\s+/).includes(name);},toggle(name){const exists=this.contains(name);if(exists)this.remove(name);else this.add(name);return !exists;}};
    }
    toJSON() { return {node_id:ids.get(this),tag:this.tag,text:this.text,attrs:this.attrs,children:this.childNodes}; }
  }
  const document = new Node(initial);
  Object.defineProperties(document,{
    documentElement:{get:()=>document.children.find(n=>n.tag==='html')||null},
    head:{get:()=>document.querySelector('head')},body:{get:()=>document.querySelector('body')},
    title:{get:()=>document.querySelector('title')?.textContent || '',set:value=>{let title=document.querySelector('title');if(!title){title=new Node({tag:'title'});document.head?.appendChild(title);}if(title)title.textContent=value;}}
  });
  document.getElementById=id=>{
    id=String(id);if(!id)return null;
    // Index literal IDs in tree order. Text/value changes keep this cache;
    // element insertion/removal/reordering and ID changes invalidate it.
    if(idIndex===null){idIndex=new Map();const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.id && !idIndex.has(child.id))idIndex.set(child.id,child);visit(child);}};visit(document);}
    return idIndex.get(id)||null;
  };
  document.getElementsByTagName=tag=>document.querySelectorAll(tag);
  document.getElementsByClassName=name=>document.querySelectorAll('.'+name);
  document.createElement=tag=>new Node({tag:String(tag).toLowerCase()});
  document.createTextNode=text=>new Node({tag:'#text',text:String(text)});
  document.readyState='loading';
  const windowEvents=new Node({tag:'#window'});
  globalThis.document=document;globalThis.window=globalThis;globalThis.self=globalThis;
  globalThis.Node=Node;globalThis.Element=Node;globalThis.HTMLElement=Node;globalThis.Event=Event;
  globalThis.addEventListener=windowEvents.addEventListener.bind(windowEvents);
  globalThis.removeEventListener=windowEvents.removeEventListener.bind(windowEvents);
  globalThis.dispatchEvent=windowEvents.dispatchEvent.bind(windowEvents);
  globalThis.console=Object.freeze({log(){},warn(){},error(){},debug(){},info(){}});
  let now=0,id=0;const timers=new Map();
  globalThis.setTimeout=(callback,delay=0,...args)=>{if(typeof callback!=='function')throw new TypeError('Timer callback must be a function');if(timers.size>=100)throw new RangeError('Timer limit');const token=++id;timers.set(token,{callback,args,due:now+Math.max(0,Number(delay)||0)});return token;};
  globalThis.clearTimeout=token=>timers.delete(token);
  globalThis.setInterval=(callback,delay=0,...args)=>{const token=setTimeout(callback,delay,...args);timers.get(token).interval=Math.max(1,Number(delay)||0);return token;};
  globalThis.clearInterval=globalThis.clearTimeout;
  globalThis.performance=Object.freeze({now:()=>now});
  return {
    setField(id,value,checked){const node=nodes.get(id);if(!node)throw new Error('Unknown field');const changed=node.value!==value || (checked!==null && checked!==undefined && node.checked!==checked);node.value=value;if(checked!==null && checked!==undefined)node.checked=checked;return changed;},
    event(id,type,value){const node=nodes.get(id);if(!node)throw new Error('Unknown event target');if(value!==null && value!==undefined)node.value=value;const event=new Event(type,{bubbles:true,cancelable:true});return !node.dispatchEvent(event);},
    ready(){document.readyState='interactive';document.dispatchEvent(new Event('DOMContentLoaded',{bubbles:true}));document.readyState='complete';windowEvents.dispatchEvent(new Event('load'));},
    tick(time){now=time;let count=0;for(const [token,timer] of timers){if(timer.due<=now){timers.delete(token);if(timer.interval)timers.set(token,{...timer,due:now+timer.interval});timer.callback(...timer.args);if(++count>=100)break;}}return timers.size;},
    pending(){return timers.size>0;},
    serialize(){return stringify(document);}
  };
})()
