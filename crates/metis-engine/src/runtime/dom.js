(() => {
  'use strict';
  const schedulingFactory=globalThis.__metisSchedulingFactory;delete globalThis.__metisSchedulingFactory;
  const timeOrigin=Date.now();
  const locationFactory=globalThis.__metisLocationFactory;delete globalThis.__metisLocationFactory;
  const locationParts=JSON.parse(globalThis.__metisLocationParts);delete globalThis.__metisLocationParts;
  const initial = JSON.parse(globalThis.__metisInput);
  delete globalThis.__metisInput;
  const environment=JSON.parse(globalThis.__metisEnvironment);
  delete globalThis.__metisEnvironment;
  const selectorFactory=globalThis.__metisSelectorFactory;
  delete globalThis.__metisSelectorFactory;
  const eventFactory=globalThis.__metisEventFactory;
  delete globalThis.__metisEventFactory;
  const styleFactory=globalThis.__metisStyleFactory;
  delete globalThis.__metisStyleFactory;
  let now=0;
  const languages=Object.freeze(environment.languages);
  const navigators=new WeakSet();
  function navigatorInfo(value){if(!navigators.has(value))throw new TypeError('Illegal Navigator invocation');return environment;}
  class Navigator {
    constructor(){throw new TypeError('Illegal constructor');}
    get userAgent(){return navigatorInfo(this).user_agent;}
    // HTML's appVersion algorithm returns empty for non-Mozilla/5.0 UAs.
    get appVersion(){navigatorInfo(this);return '';}
    get platform(){return navigatorInfo(this).platform;}
    get appCodeName(){navigatorInfo(this);return 'Mozilla';}
    get appName(){navigatorInfo(this);return 'Netscape';}
    get product(){navigatorInfo(this);return 'Gecko';}
    get productSub(){navigatorInfo(this);return '20100101';}
    get vendor(){navigatorInfo(this);return '';}
    get vendorSub(){navigatorInfo(this);return '';}
    get language(){navigatorInfo(this);return languages[0];}
    get languages(){navigatorInfo(this);return languages;}
  }
  Object.defineProperty(Navigator.prototype,Symbol.toStringTag,{value:'Navigator',configurable:true});
  const navigator=Object.create(Navigator.prototype);navigators.add(navigator);
  globalThis.Navigator=Navigator;
  for(const name of ['navigator','clientInformation'])Object.defineProperty(globalThis,name,{get:()=>navigator,enumerable:true,configurable:true});
  const stringify = JSON.stringify;
  let count = 0;
  const nodes=new Map();const ids=new WeakMap();
  const elementNames=new WeakMap();
  const HTML_NS='http://www.w3.org/1999/xhtml';
  const XML_NS='http://www.w3.org/XML/1998/namespace',XMLNS_NS='http://www.w3.org/2000/xmlns/';
  function elementName(node){const data=elementNames.get(node);if(!data)throw new TypeError('Illegal Element invocation');return data;}
  const nodeTypes=Object.assign(Object.create(null),{'#text':3,'#processing-instruction':7,'#comment':8,'#document':9,'#doctype':10,'#document-fragment':11});
  let idIndex=null;
  const domString=value=>{if(typeof value==='symbol')throw new TypeError('Cannot convert a Symbol to DOMString');return String(value);};
  const exceptions=new WeakMap();
  const exceptionNames=[null,'IndexSizeError',null,'HierarchyRequestError','WrongDocumentError','InvalidCharacterError',null,'NoModificationAllowedError','NotFoundError','NotSupportedError','InUseAttributeError','InvalidStateError','SyntaxError','InvalidModificationError','NamespaceError','InvalidAccessError',null,'TypeMismatchError','SecurityError','NetworkError','AbortError','URLMismatchError','QuotaExceededError','TimeoutError','InvalidNodeTypeError','DataCloneError'];
  function exceptionData(value){const data=exceptions.get(value);if(!data)throw new TypeError('Illegal DOMException invocation');return data;}
  class DOMException extends Error {
    constructor(message='',name='Error'){super();exceptions.set(this,{message:domString(message),name:domString(name)});}
    get name(){return exceptionData(this).name;}
    get message(){return exceptionData(this).message;}
    get code(){const code=exceptionNames.indexOf(exceptionData(this).name);return code<0?0:code;}
  }
  const exceptionConstants='INDEX_SIZE_ERR DOMSTRING_SIZE_ERR HIERARCHY_REQUEST_ERR WRONG_DOCUMENT_ERR INVALID_CHARACTER_ERR NO_DATA_ALLOWED_ERR NO_MODIFICATION_ALLOWED_ERR NOT_FOUND_ERR NOT_SUPPORTED_ERR INUSE_ATTRIBUTE_ERR INVALID_STATE_ERR SYNTAX_ERR INVALID_MODIFICATION_ERR NAMESPACE_ERR INVALID_ACCESS_ERR VALIDATION_ERR TYPE_MISMATCH_ERR SECURITY_ERR NETWORK_ERR ABORT_ERR URL_MISMATCH_ERR QUOTA_EXCEEDED_ERR TIMEOUT_ERR INVALID_NODE_TYPE_ERR DATA_CLONE_ERR'.split(' ');
  for(let i=0;i<exceptionConstants.length;i++){
    Object.defineProperty(DOMException,exceptionConstants[i],{value:i+1,enumerable:true});
    Object.defineProperty(DOMException.prototype,exceptionConstants[i],{value:i+1,enumerable:true});
  }
  Object.defineProperty(DOMException.prototype,Symbol.toStringTag,{value:'DOMException',configurable:true});
  const selectors=selectorFactory(DOMException);
  const fail=name=>{throw new DOMException(name,name);};
  function validInsertion(parent,node,child,excluded=[]) {
    if(!(node instanceof Node))throw new TypeError('Expected Node');
    if(child!==null && !(child instanceof Node))throw new TypeError('Expected reference Node');
    if(![1,9,11].includes(parent.nodeType))fail('HierarchyRequestError');
    for(let p=parent;p;p=p.parentNode)if(p===node)fail('HierarchyRequestError');
    if(child!==null && child.parentNode!==parent)fail('NotFoundError');
    if(![1,3,7,8,10,11].includes(node.nodeType))fail('HierarchyRequestError');
    if(parent.nodeType!==9){if(node.nodeType===10)fail('HierarchyRequestError');return;}
    if(node.nodeType===3)fail('HierarchyRequestError');
    if(node.nodeType===7 || node.nodeType===8)return;
    if(node.nodeType===11){
      if(node.children.length>1 || node.childNodes.some(n=>n.nodeType===3))fail('HierarchyRequestError');
      if(!node.children.length)return;
    }
    const kept=parent.childNodes.filter(n=>!excluded.includes(n));
    const index=child===null?parent.childNodes.length:parent.childNodes.indexOf(child);
    if(node.nodeType===1 || node.nodeType===11){
      if(kept.some(n=>n.nodeType===1) || parent.childNodes.slice(index+1).some(n=>n.nodeType===10) || (child?.nodeType===10 && !excluded.includes(child)))fail('HierarchyRequestError');
    }else if(kept.some(n=>n.nodeType===10) || parent.childNodes.slice(0,index).some(n=>n.nodeType===1 && (child!==null || !excluded.includes(n))))fail('HierarchyRequestError');
  }
  function convertNodes(values) {
    const converted=values.map(value=>value instanceof Node?value:new Node({tag:'#text',text:domString(value)}));
    if(converted.length===1)return converted[0];
    const fragment=new DocumentFragment();
    for(const node of converted)fragment.appendChild(node);
    return fragment;
  }
  function collectElements(root,match) {
    const result=[];
    const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && match(child))result.push(child);visit(child);}};
    visit(root);return result;
  }
  const events=eventFactory(DOMException,{
    now:()=>now,
    isWindow:value=>value===globalThis,
    parent:(target,event)=>target instanceof Node?(target.nodeType===9?(event.type==='load'?null:globalThis):target.parentNode):null,
    handler:(target,type)=>(target instanceof Node || target===globalThis)?target['on'+type]:null,
    defaultPassive:(type,target)=>['touchstart','touchmove','wheel','mousewheel'].includes(type) && (target===globalThis || target instanceof Node && [9].includes(target.nodeType) || target instanceof Node && ['html','body'].includes(target.tag))
  });
  const {Event,CustomEvent,EventTarget,UIEvent,MouseEvent}=events;
  const styles=styleFactory(DOMException);
  class Node extends EventTarget {
    constructor(data) {
      super();
      if(++count > 50000) throw new RangeError('DOM node limit');
      nodes.set(count,this);ids.set(this,count);
      this.tag=data.tag; this.text=data.text || ''; this.attrs=Object.assign(Object.create(null),data.attrs);
      if(!data.tag.startsWith('#'))elementNames.set(this,{localName:data.tag,namespaceURI:Object.hasOwn(data,'namespace')?data.namespace:HTML_NS,prefix:data.prefix ?? null});
      this.childNodes=[]; this.parentNode=null;
      for(const child of data.children || []) this.appendChild(makeNode(child));
      for(const [name,source] of Object.entries(this.attrs)){if(/^on[a-z]+$/.test(name))this[name]=new Function('event',source);}
    }
    get nodeType() { return nodeTypes[this.tag] ?? (this.tag.startsWith('#')?0:1); }
    get tagName() { if(this.nodeType!==1)return undefined;const data=elementName(this),name=data.prefix===null?data.localName:data.prefix+':'+data.localName;return data.namespaceURI===HTML_NS?name.toUpperCase():name; }
    get nodeName() { return this.nodeType===1?this.tagName:this.nodeType===10?this.text:this.nodeType===7?this.attrs.target:this.tag; }
    get children() { return this.childNodes.filter(n=>n.nodeType===1); }
    get childElementCount() { return this.children.length; }
    get firstChild() { return this.childNodes[0] || null; }
    get lastChild() { return this.childNodes[this.childNodes.length-1] || null; }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const children=this.children;return children[children.length-1] || null; }
    get previousSibling() { const siblings=this.parentNode?.childNodes;return siblings?.[siblings.indexOf(this)-1] || null; }
    get nextSibling() { const siblings=this.parentNode?.childNodes;return siblings?.[siblings.indexOf(this)+1] || null; }
    get previousElementSibling() { let n=this.previousSibling;while(n && n.nodeType!==1)n=n.previousSibling;return n; }
    get nextElementSibling() { let n=this.nextSibling;while(n && n.nodeType!==1)n=n.nextSibling;return n; }
    get parentElement() { return this.parentNode?.nodeType===1?this.parentNode:null; }
    get ownerDocument() { return this.nodeType===9?null:document; }
    get isConnected() { return this.getRootNode()===document; }
    getRootNode() { let node=this;while(node.parentNode)node=node.parentNode;return node; }
    hasChildNodes() { return this.childNodes.length>0; }
    contains(other) { if(other==null)return false;if(!(other instanceof Node))throw new TypeError('Expected Node');for(let p=other;p;p=p.parentNode)if(p===this)return true;return false; }
    get textContent() { return [3,7,8].includes(this.nodeType)?this.text:[9,10].includes(this.nodeType)?null:this.childNodes.filter(n=>n.nodeType===1 || n.nodeType===3).map(n=>n.textContent).join(''); }
    set textContent(value) { value=value==null?'':domString(value);if([3,7,8].includes(this.nodeType))this.text=value;else if([1,11].includes(this.nodeType)){if(value)this.replaceChildren(new Node({tag:'#text',text:value}));else this.replaceChildren();} }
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
    getAttribute(name) { name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS)name=selectors.lower(name);return Object.hasOwn(this.attrs,name)?this.attrs[name]:null; }
    setAttribute(name,value) { name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS)name=selectors.lower(name);this.attrs[name]=domString(value);if(name==='id')idIndex=null; }
    removeAttribute(name) { name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS)name=selectors.lower(name);delete this.attrs[name];if(name==='id')idIndex=null; }
    hasAttribute(name) { return this.getAttribute(name)!==null; }
    appendChild(node) { return this.insertBefore(node,null); }
    insertBefore(node,ref) {
      if(arguments.length<2)throw new TypeError('insertBefore requires two arguments');
      if(ref===undefined)ref=null;
      validInsertion(this,node,ref);
      if(node===ref)return node;
      if(node.nodeType===11){
        // Move a batch once. Repeatedly removing its first child would shift
        // the fragment's array for every node and make large batches quadratic.
        const moved=node.childNodes.splice(0);
        const index=ref===null?this.childNodes.length:this.childNodes.indexOf(ref);
        const length=this.childNodes.length;
        this.childNodes.length+=moved.length;
        for(let i=length-1;i>=index;i--)this.childNodes[i+moved.length]=this.childNodes[i];
        for(let i=0;i<moved.length;i++){this.childNodes[index+i]=moved[i];moved[i].parentNode=this;}
        if(moved.some(child=>child.nodeType!==3))idIndex=null;
        return node;
      }
      if(node.parentNode)node.parentNode.removeChild(node);
      const i=ref===null?this.childNodes.length:this.childNodes.indexOf(ref);
      this.childNodes.splice(i,0,node);node.parentNode=this;if(node.nodeType!==3)idIndex=null;return node;
    }
    removeChild(node) {if(!(node instanceof Node))throw new TypeError('Expected Node');const i=this.childNodes.indexOf(node);if(i<0)fail('NotFoundError');this.childNodes.splice(i,1);node.parentNode=null;if(node.nodeType!==3)idIndex=null;return node;}
    replaceChild(node,old) {if(!(old instanceof Node))throw new TypeError('Expected child Node');validInsertion(this,node,old,[old]);if(node===old)return old;let ref=old.nextSibling;if(ref===node)ref=node.nextSibling;this.removeChild(old);this.insertBefore(node,ref);return old;}
    remove() { if(this.parentNode)this.parentNode.removeChild(this); }
    replaceChildren(...values) {
      const node=convertNodes(values);
      validInsertion(this,node,null,this.childNodes);
      for(const child of this.childNodes)child.parentNode=null;
      this.childNodes.length=0;idIndex=null;
      this.appendChild(node);
    }
    append(...values) { this.appendChild(convertNodes(values)); }
    prepend(...values) { this.insertBefore(convertNodes(values),this.firstChild); }
    matches(selector) {
      const match=selectors.compile(selector)(this);
      return this.nodeType===1 && match(this);
    }
    querySelectorAll(selector) {
      const match=selectors.compile(selector)(this.nodeType===9?this.documentElement:this);
      return collectElements(this,match);
    }
    querySelector(selector) {
      const match=selectors.compile(selector)(this.nodeType===9?this.documentElement:this);
      const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && match(child))return child;const found=visit(child);if(found)return found;}return null;};
      return visit(this);
    }
    closest(selector) {
      const match=selectors.compile(selector)(this);
      for(let node=this;node;node=node.parentElement)if(node.nodeType===1 && match(node))return node;
      return null;
    }
    get style() { return styles.getStyle(this); }
    get classList() {
      const node=this;return {add(...names){node.className=[...new Set([...selectors.words(node.className),...names])].join(' ');},remove(...names){node.className=selectors.words(node.className).filter(n=>!names.includes(n)).join(' ');},contains(name){return selectors.words(node.className).includes(name);},toggle(name){const exists=this.contains(name);if(exists)this.remove(name);else this.add(name);return !exists;}};
    }
    toJSON() { const name=elementNames.get(this);return {node_id:ids.get(this),tag:this.tag,namespace:name?.namespaceURI ?? null,prefix:name?.prefix ?? null,text:this.text,attrs:this.attrs,children:this.childNodes}; }
  }
  class Element extends Node {
    get namespaceURI(){return elementName(this).namespaceURI;}
    get localName(){return elementName(this).localName;}
    get prefix(){return elementName(this).prefix;}
    getElementsByTagName(tag){tag=domString(tag);const htmlTag=selectors.lower(tag);return collectElements(this,node=>tag==='*' || (node.namespaceURI===HTML_NS?node.localName===htmlTag:node.tagName===tag));}
    getElementsByClassName(value){const names=selectors.words(domString(value));return names.length?collectElements(this,node=>{const classes=selectors.words(node.className);return names.every(name=>classes.includes(name));}):[];}
  }
  function makeNode(data){return data.tag.startsWith('#')?new Node(data):new Element(data);}
  class DocumentFragment extends Node {
    constructor(){super({tag:'#document-fragment'});}
    getElementById(id){id=String(id);if(!id)return null;const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.id===id)return child;const found=visit(child);if(found)return found;}return null;};return visit(this);}
  }
  for(const [name,value] of Object.entries({ELEMENT_NODE:1,ATTRIBUTE_NODE:2,TEXT_NODE:3,CDATA_SECTION_NODE:4,ENTITY_REFERENCE_NODE:5,ENTITY_NODE:6,PROCESSING_INSTRUCTION_NODE:7,COMMENT_NODE:8,DOCUMENT_NODE:9,DOCUMENT_TYPE_NODE:10,DOCUMENT_FRAGMENT_NODE:11,NOTATION_NODE:12})){
    Object.defineProperty(Node,name,{value,enumerable:true});
    Object.defineProperty(Node.prototype,name,{value,enumerable:true});
  }
  const handlerTypes='click dblclick submit input change keydown keyup keypress focus blur focusin focusout load error DOMContentLoaded mouseover mouseout mousemove mousedown mouseup wheel touchstart touchmove resize scroll hashchange'.split(' ');
  events.defineHandlers(Node.prototype,handlerTypes);
  const document = new Node(initial);
  Object.defineProperties(document,{
    documentElement:{get:()=>document.children.find(n=>n.tag==='html')||null},
    head:{get:()=>document.querySelector('head')},body:{get:()=>document.querySelector('body')},
    title:{get:()=>document.querySelector('title')?.textContent || '',set:value=>{let title=document.querySelector('title');if(!title){title=new Element({tag:'title'});document.head?.appendChild(title);}if(title)title.textContent=value;}}
  });
  document.getElementById=id=>{
    id=String(id);if(!id)return null;
    // Index literal IDs in tree order. Text/value changes keep this cache;
    // element insertion/removal/reordering and ID changes invalidate it.
    if(idIndex===null){idIndex=new Map();const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.id && !idIndex.has(child.id))idIndex.set(child.id,child);visit(child);}};visit(document);}
    return idIndex.get(id)||null;
  };
  document.getElementsByTagName=Element.prototype.getElementsByTagName;
  document.getElementsByClassName=Element.prototype.getElementsByClassName;
  document.createElement=tag=>new Element({tag:selectors.lower(domString(tag))});
  document.createElementNS=function(namespace,qualifiedName,options){
    if(this!==document)throw new TypeError('Illegal Document invocation');
    if(arguments.length<2)throw new TypeError('createElementNS requires namespace and qualified name');
    namespace=namespace==null?null:domString(namespace);qualifiedName=domString(qualifiedName);
    if(namespace==='')namespace=null;
    if(qualifiedName.length>1024 || namespace!==null && namespace.length>4096)throw new DOMException('Element name or namespace limit','QuotaExceededError');
    const colon=qualifiedName.indexOf(':'),prefix=colon<0?null:qualifiedName.slice(0,colon),localName=colon<0?qualifiedName:qualifiedName.slice(colon+1);
    // The current DOM name rules allow more than XML Names; this bounded
    // implementation rejects names outside the snapshot serializer's subset.
    const validLocal=/^(?:[A-Za-z][^\0\t\n\f\r />]*|[:_\u0080-\u{10FFFF}][A-Za-z0-9_.:\u0080-\u{10FFFF}-]*)$/u;
    if(!validLocal.test(localName) || prefix!==null && (!prefix || /[\0\t\n\f\r />]/.test(prefix)))fail('InvalidCharacterError');
    if(prefix!==null && namespace===null || prefix==='xml' && namespace!==XML_NS || (qualifiedName==='xmlns' || prefix==='xmlns') && namespace!==XMLNS_NS || namespace===XMLNS_NS && qualifiedName!=='xmlns' && prefix!=='xmlns')fail('NamespaceError');
    if(!/^[A-Za-z][A-Za-z0-9-]*$/.test(localName) || prefix!==null && !/^[A-Za-z][A-Za-z0-9-]*$/.test(prefix))throw new DOMException('Element name is outside the supported snapshot subset','NotSupportedError');
    if(options!==null && typeof options==='object' && (options.is!==undefined || options.customElementRegistry!==undefined))throw new DOMException('Custom element creation options are unsupported','NotSupportedError');
    return new Element({tag:localName,namespace,prefix});
  };
  document.createEvent=events.createEvent;
  document.createTextNode=text=>new Node({tag:'#text',text:domString(text)});
  document.createComment=text=>new Node({tag:'#comment',text:domString(text)});
  document.createDocumentFragment=()=>new DocumentFragment();
  document.readyState='loading';

  const locations=locationFactory(DOMException,Event,locationParts,()=>document.querySelector('base[href]')?.getAttribute('href') ?? null);
  globalThis.Location=locations.Location;globalThis.HashChangeEvent=locations.HashChangeEvent;
  for(const object of [globalThis,document])Object.defineProperty(object,'location',{get:()=>locations.location,set:value=>{locations.location.href=value;},enumerable:true,configurable:false});
  for(const key of ['URL','documentURI'])Object.defineProperty(document,key,{get:()=>locations.location.href,enumerable:true});
  globalThis.document=document;globalThis.window=globalThis;globalThis.self=globalThis;
  globalThis.Node=Node;globalThis.Element=Element;globalThis.HTMLElement=Element;globalThis.Event=Event;
  globalThis.DocumentFragment=DocumentFragment;globalThis.DOMException=DOMException;
  Object.assign(globalThis,events.bind(globalThis));
  events.defineHandlers(globalThis,handlerTypes);
  globalThis.EventTarget=EventTarget;globalThis.CustomEvent=CustomEvent;
  globalThis.UIEvent=UIEvent;globalThis.MouseEvent=MouseEvent;
  globalThis.CSSStyleDeclaration=styles.CSSStyleDeclaration;
  globalThis.console=Object.freeze({log(){},warn(){},error(){},debug(){},info(){}});
  let id=0;const timers=new Map();
  globalThis.setTimeout=(callback,delay=0,...args)=>{if(typeof callback!=='function')throw new TypeError('Timer callback must be a function');if(timers.size>=100)throw new RangeError('Timer limit');const token=++id;timers.set(token,{callback,args,due:now+Math.max(0,Number(delay)||0)});return token;};
  globalThis.clearTimeout=token=>timers.delete(token);
  globalThis.setInterval=(callback,delay=0,...args)=>{const token=setTimeout(callback,delay,...args);timers.get(token).interval=Math.max(1,Number(delay)||0);return token;};
  globalThis.clearInterval=globalThis.clearTimeout;
  const scheduling=schedulingFactory({now:()=>now,window:globalThis,reportError:events.reportError,timeOrigin});
  globalThis.performance=scheduling.performance;
  globalThis.requestAnimationFrame=scheduling.requestAnimationFrame;
  globalThis.cancelAnimationFrame=scheduling.cancelAnimationFrame;
  return {
    takeNavigation(){return stringify(locations.takeNavigation());},
    commitLocation(encoded){const event=locations.commit(JSON.parse(encoded));if(event)events.dispatchTrusted(globalThis,event);},
    setField(id,value,checked){const node=nodes.get(id);if(!node)throw new Error('Unknown field');const changed=node.value!==value || (checked!==null && checked!==undefined && node.checked!==checked);node.value=value;if(checked!==null && checked!==undefined)node.checked=checked;return changed;},
    event(id,type,value){const node=nodes.get(id);if(!node)throw new Error('Unknown event target');if(value!==null && value!==undefined)node.value=value;const event=type==='click'?new MouseEvent(type,{bubbles:true,cancelable:true,composed:true,view:globalThis,detail:0}):new Event(type,{bubbles:true,cancelable:type==='submit'});return !events.dispatchTrusted(node,event);},
    ready(){document.readyState='interactive';events.dispatchTrusted(document,new Event('DOMContentLoaded',{bubbles:true}));document.readyState='complete';events.dispatchTrusted(globalThis,new Event('load'));},
    tick(time){now=time;let count=0;for(const [token,timer] of timers){if(timer.due<=now){timers.delete(token);if(timer.interval)timers.set(token,{...timer,due:now+timer.interval});try{Reflect.apply(timer.callback,globalThis,timer.args);}catch(error){events.reportError(error,'Timer callback');}if(++count>=100)break;}}scheduling.tick();return timers.size;},
    takeErrors(){return stringify(events.takeErrors());},
    pending(){return timers.size>0 || locations.pending() || scheduling.pending();},
    serialize(){return stringify(document);}
  };
})()
