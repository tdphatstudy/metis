(() => {
  'use strict';
  const htmlFragmentFactory=globalThis.__metisHTMLFragmentFactory;delete globalThis.__metisHTMLFragmentFactory;
  const htmlParser=globalThis.__metisHTMLParser;delete globalThis.__metisHTMLParser;
  const mediaFactory=globalThis.__metisMediaFactory;delete globalThis.__metisMediaFactory;
  const viewportColumns=globalThis.__metisViewportColumns;delete globalThis.__metisViewportColumns;
  const messageCloneFactory=globalThis.__metisMessageCloneFactory;delete globalThis.__metisMessageCloneFactory;
  const messagingFactory=globalThis.__metisMessagingFactory;delete globalThis.__metisMessagingFactory;
  const traversalFactory=globalThis.__metisTraversalFactory;delete globalThis.__metisTraversalFactory;
  const mutationFactory=globalThis.__metisMutationFactory;delete globalThis.__metisMutationFactory;
  const characterDataFactory=globalThis.__metisCharacterDataFactory;delete globalThis.__metisCharacterDataFactory;
  const apply=Reflect.apply,createObject=Object.create,freezeObject=Object.freeze,assignObject=Object.assign;
  const NativeMap=Map,NativeWeakMap=WeakMap,NativeWeakSet=WeakSet;
  const arraySplice=Array.prototype.splice,arrayIndexOf=Array.prototype.indexOf,arraySlice=Array.prototype.slice;
  const defineProperty=Object.defineProperty,ownProperty=Object.hasOwn;
  const mapGet=Map.prototype.get,mapSet=Map.prototype.set,mapHas=Map.prototype.has,mapDelete=Map.prototype.delete,mapClear=Map.prototype.clear,mapEntries=Map.prototype.entries,mapEach=Map.prototype.forEach;
  const mapSize=Object.getOwnPropertyDescriptor(Map.prototype,'size').get,mapNext=Object.getPrototypeOf(new Map().entries()).next;
  const weakGet=WeakMap.prototype.get,weakSet=WeakMap.prototype.set,weakHas=WeakMap.prototype.has;
  const setHas=WeakSet.prototype.has,setAdd=WeakSet.prototype.add;
  const bindMethod=Function.prototype.bind;
  const bound=(method,receiver)=>apply(bindMethod,method,[receiver]);
  // Keep native collection receivers private and avoid allocating an argument
  // array on every node/owner/ID lookup. Public prototype replacements cannot
  // intercept these bound intrinsics.
  function PrivateWeakMap(){
    const value=new NativeWeakMap(),set=bound(weakSet,value);
    return freezeObject({get:bound(weakGet,value),has:bound(weakHas,value),set:(key,item)=>{set(key,item);}});
  }
  function PrivateWeakSet(){
    const value=new NativeWeakSet(),add=bound(setAdd,value);
    return freezeObject({has:bound(setHas,value),add:key=>{add(key);}});
  }
  function PrivateMap(){
    const value=new NativeMap(),set=bound(mapSet,value),size=bound(mapSize,value),iterate=bound(mapEntries,value),each=bound(mapEach,value);
    const entries=()=>{const cursor=iterate();return freezeObject({next:bound(mapNext,cursor),[Symbol.iterator](){return this;}});};
    return freezeObject({get:bound(mapGet,value),has:bound(mapHas,value),set:(key,item)=>{set(key,item);},delete:bound(mapDelete,value),clear:bound(mapClear,value),forEach:callback=>each((item,key)=>callback(item,key)),get size(){return size();},entries,[Symbol.iterator]:entries});
  }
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
  const navigators=new PrivateWeakSet();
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
  const emptyAttributes=freezeObject(createObject(null));
  let count = 0;
  const nodes=new PrivateMap();const ids=new PrivateWeakMap();
  const textValues=new PrivateWeakMap();
  const owners=new PrivateWeakMap(),documents=new PrivateWeakMap(),implementations=new PrivateWeakMap(),inlineHandlers=new PrivateWeakMap();
  const templates=new PrivateWeakMap(),templateHosts=new PrivateWeakMap();
  let document=null;
  function nodeCheck(node){if(!ids.has(node))throw new TypeError('Expected Node');return node;}
  function documentData(node){const state=documents.get(node);if(!state)throw new TypeError('Illegal Document invocation');return state;}
  function nodeDocument(node){nodeCheck(node);return node.nodeType===9?node:owners.get(node);}
  function changeOwner(node,owner){
    if(owners.get(node)===owner)return;
    const pending=[[node,owner]];
    while(pending.length){
      const [current,target]=pending.pop();owners.set(current,target);
      for(const child of current.childNodes)pending.push([child,target]);
      if(current.tag==='template'){const content=templates.get(current);if(content)pending.push([content,templateDocument(target)]);}
    }
  }
  const elementNames=new PrivateWeakMap();
  const HTML_NS='http://www.w3.org/1999/xhtml';
  const XML_NS='http://www.w3.org/XML/1998/namespace',XMLNS_NS='http://www.w3.org/2000/xmlns/';
  function elementName(node){const data=elementNames.get(node);if(!data)throw new TypeError('Illegal Element invocation');return data;}
  const nodeTypes=Object.assign(Object.create(null),{'#text':3,'#cdata-section':4,'#processing-instruction':7,'#comment':8,'#document':9,'#doctype':10,'#document-fragment':11});
  let treeVersion=0;
  let idVersion=0;const idIndexes=new PrivateWeakMap();
  const domString=value=>{if(typeof value==='symbol')throw new TypeError('Cannot convert a Symbol to DOMString');return String(value);};
  const exceptions=new PrivateWeakMap();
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
    nodeCheck(parent);nodeCheck(node);
    if(child!==null)nodeCheck(child);
    if(![1,9,11].includes(parent.nodeType))fail('HierarchyRequestError');
    // Character-data nodes cannot be ancestors in a valid DOM tree.
    if(node.nodeType===1 || node.nodeType===9 || node.nodeType===11)for(let p=parent;p;p=p.parentNode || (p.nodeType===11?templateHosts.get(p):null) || null)if(p===node)fail('HierarchyRequestError');
    if(child!==null && child.parentNode!==parent)fail('NotFoundError');
    if(![1,3,4,7,8,10,11].includes(node.nodeType))fail('HierarchyRequestError');
    if(parent.nodeType!==9){if(node.nodeType===10)fail('HierarchyRequestError');return;}
    if(node.nodeType===3 || node.nodeType===4)fail('HierarchyRequestError');
    if(node.nodeType===7 || node.nodeType===8)return;
    if(node.nodeType===11){
      if(node.children.length>1 || node.childNodes.some(n=>n.nodeType===3 || n.nodeType===4))fail('HierarchyRequestError');
      if(!node.children.length)return;
    }
    const kept=parent.childNodes.filter(n=>!excluded.includes(n));
    const index=child===null?parent.childNodes.length:parent.childNodes.indexOf(child);
    if(node.nodeType===1 || node.nodeType===11){
      if(kept.some(n=>n.nodeType===1) || parent.childNodes.slice(index+1).some(n=>n.nodeType===10) || (child?.nodeType===10 && !excluded.includes(child)))fail('HierarchyRequestError');
    }else if(kept.some(n=>n.nodeType===10) || parent.childNodes.slice(0,index).some(n=>n.nodeType===1 && (child!==null || !excluded.includes(n))))fail('HierarchyRequestError');
  }
  function childChange(target,addedNodes,removedNodes,previousSibling=null,nextSibling=null){
    if(mutations.active())mutations.queue({type:'childList',target,addedNodes,removedNodes,previousSibling,nextSibling});
  }
  function detachNode(node,suppress=false){
    const parent=node.parentNode;if(!parent)return;nodeCheck(parent);
    const index=apply(arrayIndexOf,parent.childNodes,[node]);if(index<0)fail('NotFoundError');
    const previous=parent.childNodes[index-1]||null,next=parent.childNodes[index+1]||null;
    apply(arraySplice,parent.childNodes,[index,1]);treeVersion++;
    if(mutations.active())mutations.removed(node,parent);
    node.parentNode=null;if(node.nodeType!==3)idVersion++;
    if(!suppress)childChange(parent,[],[node],previous,next);
  }
  function insertInternal(parent,node,ref,suppress=false,validate=true){
    if(validate)validInsertion(parent,node,ref);
    if(node===ref)ref=node.nextSibling;
    if(node.nodeType===11){
      const targetDocument=nodeDocument(parent),adopt=owners.get(node)!==targetDocument;
      const moved=apply(arraySplice,node.childNodes,[0]);if(moved.length)treeVersion++;
      for(let index=0;index<moved.length;index++){
        if(mutations.active())mutations.removed(moved[index],node);
        moved[index].parentNode=null;if(adopt)changeOwner(moved[index],targetDocument);
      }
      if(moved.length)childChange(node,[],moved);
      const index=ref===null?parent.childNodes.length:apply(arrayIndexOf,parent.childNodes,[ref]);
      const previous=parent.childNodes[index-1]||null,length=parent.childNodes.length;
      parent.childNodes.length+=moved.length;
      for(let position=length-1;position>=index;position--)parent.childNodes[position+moved.length]=parent.childNodes[position];
      for(let position=0;position<moved.length;position++){parent.childNodes[index+position]=moved[position];moved[position].parentNode=parent;}
      if(moved.length){idVersion++;treeVersion++;}
      if(moved.length && !suppress)childChange(parent,moved,[],previous,ref);
      return node;
    }
    detachNode(node);changeOwner(node,nodeDocument(parent));
    const index=ref===null?parent.childNodes.length:apply(arrayIndexOf,parent.childNodes,[ref]);
    const previous=parent.childNodes[index-1]||null;
    apply(arraySplice,parent.childNodes,[index,0,node]);treeVersion++;node.parentNode=parent;if(node.nodeType!==3)idVersion++;
    if(!suppress)childChange(parent,[node],[],previous,ref);return node;
  }
  function replaceAll(parent,node){
    const added=node.nodeType===11?apply(arraySlice,node.childNodes,[]):[node];
    // Remove the batch once. Repeated splice(0,1) shifts every remaining child
    // for each removal and makes large reactive replacements quadratic.
    const removed=apply(arraySplice,parent.childNodes,[0]);let elements=false;
    for(let index=0;index<removed.length;index++){
      const child=removed[index];if(mutations.active())mutations.removed(child,parent);
      child.parentNode=null;if(child.nodeType!==3)elements=true;
    }
    if(removed.length){treeVersion++;if(elements)idVersion++;}
    insertInternal(parent,node,null,true,false);
    if(removed.length || added.length)childChange(parent,added,removed);
  }
  function convertNodes(values,owner) {
    const converted=values.map(value=>ids.has(value)?value:makeNode({tag:'#text',text:domString(value)},owner));
    if(converted.length===1)return converted[0];
    const fragment=allocateNode(DocumentFragment,{tag:'#document-fragment'},owner);
    for(const node of converted)fragment.appendChild(node);
    return fragment;
  }
  function collectElements(root,match) {
    const result=[];
    const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && match(child))result.push(child);visit(child);}};
    visit(root);return result;
  }
  let messaging=null;
  const events=eventFactory(DOMException,{
    now:()=>now,
    isWindow:value=>value===globalThis,
    isMessageSource:value=>value===globalThis || !!messaging?.isPort(value),
    isMessagePort:value=>!!messaging?.isPort(value),
    parent:(target,event)=>ids.has(target)?(target.nodeType===9?(target===document && event.type!=='load'?globalThis:null):target.parentNode):null,
    handler:(target,type)=>(target instanceof Node || target===globalThis)?target['on'+type]:null,
    defaultPassive:(type,target)=>['touchstart','touchmove','wheel','mousewheel'].includes(type) && (target===globalThis || target instanceof Node && [9].includes(target.nodeType) || target instanceof Node && ['html','body'].includes(target.tag))
  });
  const {Event,CustomEvent,EventTarget,UIEvent,MouseEvent}=events;
  messaging=messagingFactory(DOMException,events,messageCloneFactory(DOMException,{isPlatform:value=>value===globalThis || ids.has(value) || exceptions.has(value) || events.isPlatform(value)}));
  const media=mediaFactory(DOMException,events,viewportColumns);
  const mutations=mutationFactory(DOMException,{isNode:node=>ids.has(node),parent:node=>node.parentNode,reportError:events.reportError});
  const styles=styleFactory(DOMException);
  function readTextValue(){if(!textValues.has(this))throw new TypeError('Illegal CharacterData invocation');return textValues.get(this);}
  function writeTextValue(value){
    if(!textValues.has(this))throw new TypeError('Illegal CharacterData invocation');
    value=domString(value);const oldValue=textValues.get(this);textValues.set(this,value);
    if(mutations.active())mutations.queue({type:'characterData',target:this,oldValue});
  }
  function allocateNode(Type,data,owner){const node=createObject(Type.prototype);events.register(node);initializeNode(node,data,owner);return node;}
  function initializeNode(node,data,owner){
      if(++count > 50000) throw new RangeError('DOM node limit');
      nodes.set(count,node);ids.set(node,count);owners.set(node,data.tag==='#document'?null:owner);
      node.tag=data.tag;
      if(['#text','#cdata-section','#comment','#processing-instruction'].includes(data.tag)){
        textValues.set(node,data.text||'');
        defineProperty(node,'text',{enumerable:true,get:readTextValue,set:writeTextValue});
      }else node.text=data.text||'';
      node.attrs=data.tag.startsWith('#') && (data.attrs===undefined || data.attrs===emptyAttributes)?emptyAttributes:assignObject(createObject(null),data.attrs);
      if(!data.tag.startsWith('#'))elementNames.set(node,{localName:data.tag,namespaceURI:Object.hasOwn(data,'namespace')?data.namespace:HTML_NS,prefix:data.prefix ?? null});
      node.childNodes=[]; node.parentNode=null;
      for(const child of data.children || []) apply(insertNode,node,[makeNode(child,data.tag==='#document'?node:owner),null]);
      if(!data.skipHandlers && node.attrs!==emptyAttributes)for(const [name,source] of Object.entries(node.attrs)){if(/^on[a-z]+$/.test(name)){const callback=new Function('event',source);node[name]=callback;let handlers=inlineHandlers.get(node);if(!handlers){handlers=new PrivateMap();inlineHandlers.set(node,handlers);}handlers.set(name,{source,callback});}}
  }
  class Node extends EventTarget {
    constructor(){throw new TypeError('Illegal constructor');}
    get nodeType() { return nodeTypes[this.tag] ?? (this.tag.startsWith('#')?0:1); }
    get tagName() { if(this.nodeType!==1)return undefined;const data=elementName(this),name=data.prefix===null?data.localName:data.prefix+':'+data.localName;return data.namespaceURI===HTML_NS && documents.get(owners.get(this))?.html?name.toUpperCase():name; }
    get nodeName() { return this.nodeType===1?this.tagName:this.nodeType===10?this.text:this.nodeType===7?this.target:this.tag; }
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
    get ownerDocument() { nodeCheck(this);return owners.get(this); }
    get isConnected() { nodeCheck(this);return this.getRootNode().nodeType===9; }
    get nodeValue() {nodeCheck(this);return [3,4,7,8].includes(this.nodeType)?this.text:null;}
    set nodeValue(value) {nodeCheck(this);if([3,4,7,8].includes(this.nodeType))this.text=value==null?'':domString(value);}
    cloneNode(deep=false){nodeCheck(this);return clone(this,owners.get(this),!!deep);}
    getRootNode() { let node=this;while(node.parentNode)node=node.parentNode;return node; }
    hasChildNodes() { return this.childNodes.length>0; }
    contains(other) { if(other==null)return false;if(!(other instanceof Node))throw new TypeError('Expected Node');for(let p=other;p;p=p.parentNode)if(p===this)return true;return false; }
    get textContent() { return [3,4,7,8].includes(this.nodeType)?this.text:[9,10].includes(this.nodeType)?null:this.childNodes.filter(n=>n.nodeType===1 || n.nodeType===3 || n.nodeType===4).map(n=>n.textContent).join(''); }
    set textContent(value) { value=value==null?'':domString(value);if([3,4,7,8].includes(this.nodeType))this.text=value;else if([1,11].includes(this.nodeType)){if(value)this.replaceChildren(makeNode({tag:'#text',text:value},nodeDocument(this)));else this.replaceChildren();} }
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
    getAttribute(name) { name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS && documents.get(owners.get(this))?.html)name=selectors.lower(name);return Object.hasOwn(this.attrs,name)?this.attrs[name]:null; }
    setAttribute(name,value) {
      nodeCheck(this);name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS && documents.get(owners.get(this))?.html)name=selectors.lower(name);
      value=domString(value);const oldValue=ownProperty(this.attrs,name)?this.attrs[name]:null;
      this.attrs[name]=value;if(name==='id')idVersion++;
      if(mutations.active())mutations.queue({type:'attributes',target:this,attributeName:name,attributeNamespace:null,oldValue});
    }
    removeAttribute(name) {
      nodeCheck(this);name=domString(name);if(this.nodeType===1 && elementName(this).namespaceURI===HTML_NS && documents.get(owners.get(this))?.html)name=selectors.lower(name);
      if(!ownProperty(this.attrs,name))return;const oldValue=this.attrs[name];delete this.attrs[name];if(name==='id')idVersion++;
      if(mutations.active())mutations.queue({type:'attributes',target:this,attributeName:name,attributeNamespace:null,oldValue});
    }
    hasAttribute(name) { return this.getAttribute(name)!==null; }
    appendChild(node) { return apply(insertNode,this,[node,null]); }
    insertBefore(node,ref) {
      if(arguments.length<2)throw new TypeError('insertBefore requires two arguments');
      return insertInternal(this,node,ref===undefined?null:ref);
    }
    removeChild(node) {nodeCheck(this);nodeCheck(node);if(node.parentNode!==this)fail('NotFoundError');detachNode(node);return node;}
    replaceChild(node,old) {
      if(arguments.length<2)throw new TypeError('replaceChild requires two arguments');
      nodeCheck(old);validInsertion(this,node,old,[old]);
      let reference=old.nextSibling;if(reference===node)reference=node.nextSibling;
      const previous=old.previousSibling;
      detachNode(node);changeOwner(node,nodeDocument(this));
      const removed=old.parentNode?[old]:[];if(old.parentNode)detachNode(old,true);
      const added=node.nodeType===11?apply(arraySlice,node.childNodes,[]):[node];
      insertInternal(this,node,reference,true,false);
      childChange(this,added,removed,previous,reference);return old;
    }
    remove() {nodeCheck(this);detachNode(this);}
    replaceChildren(...values) {
      const node=convertNodes(values,nodeDocument(this));
      validInsertion(this,node,null,this.childNodes);replaceAll(this,node);
    }
    append(...values) {insertInternal(this,convertNodes(values,nodeDocument(this)),null);}
    prepend(...values) {insertInternal(this,convertNodes(values,nodeDocument(this)),this.firstChild);}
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
    toJSON() { const name=elementNames.get(this);return {node_id:ids.get(this),tag:this.tag,namespace:name?.namespaceURI ?? null,prefix:name?.prefix ?? null,text:this.text,attrs:this.attrs,children:this.childNodes,template_content:this.tag==='template'?templates.get(this):undefined}; }
  }
  const insertNode=Node.prototype.insertBefore;
  const nativeNodeType=Object.getOwnPropertyDescriptor(Node.prototype,'nodeType').get;
  const traversal=traversalFactory(DOMException,{isNode:node=>ids.has(node),parent:node=>node.parentNode,children:node=>node.childNodes,type:node=>apply(nativeNodeType,node,[]),version:()=>treeVersion});
  class Element extends Node {
    constructor(){throw new TypeError('Illegal constructor');}
    get innerHTML(){return fragments.get(this);}
    set innerHTML(value){fragments.set(this,value);}
    get namespaceURI(){return elementName(this).namespaceURI;}
    get localName(){return elementName(this).localName;}
    get prefix(){return elementName(this).prefix;}
    getElementsByTagName(tag){tag=domString(tag);const htmlTag=selectors.lower(tag),html=documents.get(nodeDocument(this))?.html;return collectElements(this,node=>tag==='*' || (html && node.namespaceURI===HTML_NS?selectors.lower(node.tagName)===htmlTag:node.tagName===tag));}
    getElementsByClassName(value){const names=selectors.words(domString(value));return names.length?collectElements(this,node=>{const classes=selectors.words(node.className);return names.every(name=>classes.includes(name));}):[];}
  }
  class HTMLElement extends Element {constructor(){throw new TypeError('Illegal constructor');}}
  class HTMLTemplateElement extends HTMLElement {
    constructor(){throw new TypeError('Illegal constructor');}
    get content(){const content=templates.get(this);if(!content)throw new TypeError('Illegal HTMLTemplateElement invocation');return content;}
  }
  Object.defineProperty(HTMLTemplateElement.prototype,Symbol.toStringTag,{value:'HTMLTemplateElement',configurable:true});
  function templateDocument(owner){
    const state=documentData(owner);if(state.templateOwner)return owner;
    if(!state.templateDocument)state.templateDocument=createDocument({html:state.html,templateOwner:true});
    return state.templateDocument;
  }
  class SVGElement extends Element {constructor(){throw new TypeError('Illegal constructor');}}
  class MathMLElement extends Element {constructor(){throw new TypeError('Illegal constructor');}}
  const characterData=characterDataFactory(Node,DOMException,{allocate:allocateNode,domString,document:()=>document});
  const {CharacterData,Text,CDATASection,Comment,ProcessingInstruction}=characterData;
  function makeNode(data,owner){
    if(['#text','#cdata-section','#comment','#processing-instruction'].includes(data.tag))return characterData.make(data,owner);
    if(data.tag==='#doctype')return allocateNode(DocumentType,data,owner);
    if(data.tag==='#document-fragment')return allocateNode(DocumentFragment,{tag:'#document-fragment'},owner);
    if(data.tag.startsWith('#'))return allocateNode(Node,data,owner);
    const namespace=Object.hasOwn(data,'namespace')?data.namespace:HTML_NS;
    if(namespace===HTML_NS && data.tag==='template'){
      const result=allocateNode(HTMLTemplateElement,assignObject({},data,{children:[]}),owner);
      const inert=templateDocument(owner),content=allocateNode(DocumentFragment,{tag:'#document-fragment'},inert);
      templates.set(result,content);templateHosts.set(content,result);
      for(const child of data.children || [])apply(insertNode,result,[makeNode(child,owner),null]);
      for(const child of data.template_content?.children || [])apply(insertNode,content,[makeNode(child,inert),null]);
      return result;
    }
    const Type=namespace===HTML_NS?HTMLElement:namespace==='http://www.w3.org/2000/svg'?SVGElement:namespace==='http://www.w3.org/1998/Math/MathML'?MathMLElement:Element;
    return allocateNode(Type,data,owner);
  }
  class DocumentFragment extends Node {
    constructor(){return allocateNode(new.target,{tag:'#document-fragment'},document);}
    getElementById(id){nodeCheck(this);return findId(this,domString(id));}
  }
  class DocumentType extends Node {
    constructor(){throw new TypeError('Illegal constructor');}
    get name(){nodeCheck(this);if(this.nodeType!==10)throw new TypeError('Illegal DocumentType invocation');return this.text;}
    get publicId(){nodeCheck(this);if(this.nodeType!==10)throw new TypeError('Illegal DocumentType invocation');return this.attrs.publicId||'';}
    get systemId(){nodeCheck(this);if(this.nodeType!==10)throw new TypeError('Illegal DocumentType invocation');return this.attrs.systemId||'';}
  }
  function findId(root,id){
    if(!id)return null;
    const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.id===id)return child;const found=visit(child);if(found)return found;}return null;};
    return visit(root);
  }
  function creationOptions(options){
    if(options!==null && (typeof options==='object' || typeof options==='function') && (options.is!==undefined || options.customElementRegistry!==undefined) || typeof options==='string' && options!=='')fail('NotSupportedError');
  }
  function elementData(namespace,qualifiedName){
    namespace=namespace==null?null:domString(namespace);qualifiedName=domString(qualifiedName);
    if(namespace==='')namespace=null;
    if(qualifiedName.length>1024 || namespace!==null && namespace.length>4096)throw new DOMException('Element name or namespace limit','QuotaExceededError');
    const colon=qualifiedName.indexOf(':'),prefix=colon<0?null:qualifiedName.slice(0,colon),localName=colon<0?qualifiedName:qualifiedName.slice(colon+1);
    const validLocal=/^(?:[A-Za-z][^\0\t\n\f\r />]*|[:_\u0080-\u{10FFFF}][A-Za-z0-9_.:\u0080-\u{10FFFF}-]*)$/u;
    if(!validLocal.test(localName) || prefix!==null && (!prefix || /[\0\t\n\f\r />]/.test(prefix)))fail('InvalidCharacterError');
    if(prefix!==null && namespace===null || prefix==='xml' && namespace!==XML_NS || (qualifiedName==='xmlns' || prefix==='xmlns') && namespace!==XMLNS_NS || namespace===XMLNS_NS && qualifiedName!=='xmlns' && prefix!=='xmlns')fail('NamespaceError');
    if(!/^[A-Za-z][A-Za-z0-9-]*$/.test(localName) || prefix!==null && !/^[A-Za-z][A-Za-z0-9-]*$/.test(prefix))throw new DOMException('Element name is outside the supported snapshot subset','NotSupportedError');
    return {tag:localName,namespace,prefix};
  }
  function clone(node,owner,deep,depth=0){
    if(depth>256)throw new RangeError('DOM clone depth limit');
    let copy;
    if(node.nodeType===9){
      const state=documentData(node);copy=createDocument({html:state.html,url:node.URL});owner=copy;
    }else{
      const name=elementNames.get(node);
      copy=makeNode({tag:node.tag,text:node.text,namespace:name?.namespaceURI ?? null,prefix:name?.prefix ?? null,attrs:node.attrs,skipHandlers:true},owner);
      const handlers=inlineHandlers.get(node);
      if(handlers)handlers.forEach((handler,name)=>{if(node.attrs[name]===handler.source){copy[name]=handler.callback;let copied=inlineHandlers.get(copy);if(!copied){copied=new PrivateMap();inlineHandlers.set(copy,copied);}copied.set(name,handler);}});
    }
    if(deep){
      for(const child of node.childNodes)apply(insertNode,copy,[clone(child,owner,true,depth+1),null]);
      if(node.tag==='template'){
        const source=templates.get(node),target=templates.get(copy);
        if(source)for(const child of source.childNodes)apply(insertNode,target,[clone(child,owners.get(target),true,depth+1),null]);
      }
    }
    return copy;
  }
  function createDocument(state,Type=Document){
    const tree=state.tree||{tag:'#document'};
    const result=allocateNode(Type,assignObject({},tree,{children:[]}),null);
    const implementation=createObject(DOMImplementation.prototype);implementations.set(implementation,result);
    documents.set(result,{html:!!state.html,url:state.url||'about:blank',view:state.view||null,implementation,templateOwner:!!state.templateOwner,templateDocument:null});
    for(const child of tree.children || [])apply(insertNode,result,[makeNode(child,result),null]);
    result.readyState=state.view?'loading':'complete';return result;
  }
  class Document extends Node {
    constructor(){return createDocument({},new.target);}
    get documentElement(){documentData(this);return this.children[0]||null;}
    get doctype(){documentData(this);return this.childNodes.find(node=>node.nodeType===10)||null;}
    get head(){documentData(this);const root=this.documentElement;return root?.namespaceURI===HTML_NS && root.localName==='html'?root.children.find(node=>node.namespaceURI===HTML_NS && node.localName==='head')||null:null;}
    get body(){documentData(this);const root=this.documentElement;return root?.namespaceURI===HTML_NS && root.localName==='html'?root.children.find(node=>node.namespaceURI===HTML_NS && ['body','frameset'].includes(node.localName))||null:null;}
    get title(){documentData(this);return this.head?.querySelector('title')?.textContent.replace(/[\t\n\f\r ]+/g,' ').trim()||'';}
    set title(value){documentData(this);value=domString(value);const head=this.head;if(!head)return;let title=head.querySelector('title');if(!title){title=this.createElement('title');head.appendChild(title);}title.textContent=value;}
    get defaultView(){return documentData(this).view;}
    get implementation(){return documentData(this).implementation;}
    get URL(){return documentData(this).url;}
    get documentURI(){return this.URL;}
    get contentType(){return documentData(this).html?'text/html':'application/xml';}
    get characterSet(){documentData(this);return 'UTF-8';}
    get location(){documentData(this);return null;}
    createElement(tag,options){
      const state=documentData(this);if(arguments.length<1)throw new TypeError('createElement requires a name');
      tag=domString(tag);if(state.html)tag=selectors.lower(tag);creationOptions(options);
      const data=elementData(state.html?HTML_NS:null,tag);return makeNode(data,this);
    }
    createElementNS(namespace,qualifiedName,options){
      documentData(this);if(arguments.length<2)throw new TypeError('createElementNS requires namespace and qualified name');
      const data=elementData(namespace,qualifiedName);creationOptions(options);return makeNode(data,this);
    }
    createTextNode(data){documentData(this);if(arguments.length<1)throw new TypeError('createTextNode requires data');return characterData.make({tag:'#text',text:domString(data)},this);}
    createCDATASection(data){
      const state=documentData(this);if(arguments.length<1)throw new TypeError('createCDATASection requires data');
      data=domString(data);if(state.html)fail('NotSupportedError');if(data.includes(']]>'))fail('InvalidCharacterError');
      return characterData.make({tag:'#cdata-section',text:data},this);
    }
    createComment(data){documentData(this);if(arguments.length<1)throw new TypeError('createComment requires data');return characterData.make({tag:'#comment',text:domString(data)},this);}
    createProcessingInstruction(target,data){
      documentData(this);if(arguments.length<2)throw new TypeError('createProcessingInstruction requires target and data');
      target=domString(target);data=domString(data);
      if(!/^[A-Za-z_:][A-Za-z0-9_.:-]*$/.test(target))fail('InvalidCharacterError');
      if(data.includes('?>'))fail('InvalidCharacterError');
      return characterData.make({tag:'#processing-instruction',text:data,attrs:{target}},this);
    }
    createDocumentFragment(){documentData(this);return allocateNode(DocumentFragment,{tag:'#document-fragment'},this);}
    createTreeWalker(root,whatToShow=0xFFFFFFFF,filter=null){documentData(this);if(arguments.length<1)throw new TypeError('createTreeWalker requires a root');return traversal.create(root,whatToShow,filter);}
    createEvent(name){documentData(this);if(arguments.length<1)throw new TypeError('createEvent requires an interface');return events.createEvent(name);}
    getElementById(id){
      documentData(this);if(arguments.length<1)throw new TypeError('getElementById requires an ID');id=domString(id);if(!id)return null;
      let index=idIndexes.get(this);
      if(!index || index.version!==idVersion){
        const map=new PrivateMap();const visit=node=>{for(const child of node.childNodes){if(child.nodeType===1 && child.id && !map.has(child.id))map.set(child.id,child);visit(child);}};visit(this);
        index={version:idVersion,map};idIndexes.set(this,index);
      }
      return index.map.get(id)||null;
    }
    getElementsByTagName(tag){documentData(this);if(arguments.length<1)throw new TypeError('getElementsByTagName requires a name');return Element.prototype.getElementsByTagName.call(this,tag);}
    getElementsByClassName(names){documentData(this);if(arguments.length<1)throw new TypeError('getElementsByClassName requires names');return Element.prototype.getElementsByClassName.call(this,names);}
    importNode(node,options=false){
      documentData(this);if(arguments.length<1)throw new TypeError('importNode requires a node');nodeCheck(node);if(node.nodeType===9)fail('NotSupportedError');
      let deep;
      if(options===null || typeof options==='object' || typeof options==='function'){
        if(options?.customElementRegistry!==undefined)fail('NotSupportedError');deep=!options?.selfOnly;
      }else deep=!!options;
      return clone(node,this,deep);
    }
    adoptNode(node){documentData(this);if(arguments.length<1)throw new TypeError('adoptNode requires a node');nodeCheck(node);if(node.nodeType===9)fail('NotSupportedError');detachNode(node);changeOwner(node,this);return node;}
  }
  class DOMImplementation {
    constructor(){throw new TypeError('Illegal constructor');}
    createHTMLDocument(title){
      if(!implementations.has(this))throw new TypeError('Illegal DOMImplementation invocation');
      const hasTitle=arguments.length>0,converted=hasTitle?domString(title):'';
      const result=createDocument({html:true});
      apply(insertNode,result,[allocateNode(DocumentType,{tag:'#doctype',text:'html'},result),null]);
      const root=makeNode({tag:'html'},result),head=makeNode({tag:'head'},result),body=makeNode({tag:'body'},result);
      apply(insertNode,root,[head,null]);apply(insertNode,root,[body,null]);apply(insertNode,result,[root,null]);
      if(hasTitle){const element=makeNode({tag:'title'},result);apply(insertNode,element,[characterData.make({tag:'#text',text:converted},result),null]);apply(insertNode,head,[element,null]);}
      return result;
    }
  }
  for(const [Type,name] of [[Node,'Node'],[Element,'Element'],[HTMLElement,'HTMLElement'],[SVGElement,'SVGElement'],[MathMLElement,'MathMLElement'],[Document,'Document'],[DocumentFragment,'DocumentFragment'],[DocumentType,'DocumentType'],[DOMImplementation,'DOMImplementation']])Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
  for(const [name,value] of Object.entries({ELEMENT_NODE:1,ATTRIBUTE_NODE:2,TEXT_NODE:3,CDATA_SECTION_NODE:4,ENTITY_REFERENCE_NODE:5,ENTITY_NODE:6,PROCESSING_INSTRUCTION_NODE:7,COMMENT_NODE:8,DOCUMENT_NODE:9,DOCUMENT_TYPE_NODE:10,DOCUMENT_FRAGMENT_NODE:11,NOTATION_NODE:12})){
    Object.defineProperty(Node,name,{value,enumerable:true});
    Object.defineProperty(Node.prototype,name,{value,enumerable:true});
  }
  const handlerTypes='click dblclick submit input change keydown keyup keypress focus blur focusin focusout load error DOMContentLoaded mouseover mouseout mousemove mousedown mouseup wheel touchstart touchmove resize scroll hashchange'.split(' ');
  events.defineHandlers(Node.prototype,handlerTypes);
  const fragments=htmlFragmentFactory(htmlParser,DOMException,{
    name:elementName,type:node=>apply(nativeNodeType,node,[]),text:node=>textValues.get(node),
    children:node=>node.childNodes,parent:node=>node.parentNode,attrs:node=>node.attrs,
    content:node=>templates.get(node),owner:nodeDocument,isHTML:node=>documentData(nodeDocument(node)).html,
    make:makeNode,createFragment:owner=>allocateNode(DocumentFragment,{tag:'#document-fragment'},owner),
    append:(parent,node)=>apply(insertNode,parent,[node,null]),replace:replaceAll,allocated:()=>count,
  });
  document=createDocument({tree:initial,html:true,view:globalThis});

  const locations=locationFactory(DOMException,Event,locationParts,()=>document.querySelector('base[href]')?.getAttribute('href') ?? null);
  globalThis.Location=locations.Location;globalThis.HashChangeEvent=locations.HashChangeEvent;
  for(const object of [globalThis,document])Object.defineProperty(object,'location',{get:()=>locations.location,set:value=>{locations.location.href=value;},enumerable:true,configurable:false});
  for(const key of ['URL','documentURI'])Object.defineProperty(document,key,{get:()=>locations.location.href,enumerable:true});
  // This realm is the one active browsing context. Give its actual global
  // object the Window/EventTarget chain; inert documents have no Window.
  class Window extends EventTarget {constructor(){throw new TypeError('Illegal constructor');}}
  Object.defineProperty(Window.prototype,Symbol.toStringTag,{value:'Window',configurable:true});
  Object.setPrototypeOf(globalThis,Window.prototype);
  Object.defineProperty(globalThis,Symbol.toStringTag,{value:'Window',configurable:true});
  globalThis.Window=Window;
  globalThis.document=document;globalThis.window=globalThis;globalThis.self=globalThis;
  globalThis.Node=Node;globalThis.Element=Element;globalThis.HTMLElement=HTMLElement;globalThis.HTMLTemplateElement=HTMLTemplateElement;globalThis.SVGElement=SVGElement;globalThis.MathMLElement=MathMLElement;globalThis.Event=Event;
  globalThis.Document=Document;globalThis.DocumentType=DocumentType;globalThis.DOMImplementation=DOMImplementation;
  globalThis.CharacterData=CharacterData;globalThis.Text=Text;globalThis.CDATASection=CDATASection;globalThis.Comment=Comment;globalThis.ProcessingInstruction=ProcessingInstruction;
  globalThis.DocumentFragment=DocumentFragment;globalThis.DOMException=DOMException;
  Object.assign(globalThis,events.bind(globalThis));
  events.defineHandlers(globalThis,handlerTypes);
  globalThis.NodeFilter=traversal.NodeFilter;globalThis.TreeWalker=traversal.TreeWalker;
  globalThis.MutationObserver=mutations.MutationObserver;globalThis.MutationRecord=mutations.MutationRecord;
  globalThis.EventTarget=EventTarget;globalThis.CustomEvent=CustomEvent;
  globalThis.UIEvent=UIEvent;globalThis.MouseEvent=MouseEvent;globalThis.MessageEvent=events.MessageEvent;
  globalThis.matchMedia=media.matchMedia;globalThis.MediaQueryList=media.MediaQueryList;globalThis.MediaQueryListEvent=media.MediaQueryListEvent;
  defineProperty(globalThis,'innerWidth',{get:media.width,enumerable:true,configurable:true});
  globalThis.MessageChannel=messaging.MessageChannel;globalThis.MessagePort=messaging.MessagePort;
  globalThis.CSSStyleDeclaration=styles.CSSStyleDeclaration;
  globalThis.console=Object.freeze({log(){},warn(){},error(){},debug(){},info(){}});
  let id=0;const timers=new PrivateMap();
  globalThis.setTimeout=(callback,delay=0,...args)=>{if(typeof callback!=='function')throw new TypeError('Timer callback must be a function');if(timers.size>=100)throw new RangeError('Timer limit');const token=++id;timers.set(token,{callback,args,due:now+Math.max(0,Number(delay)||0)});return token;};
  globalThis.clearTimeout=token=>timers.delete(token);
  globalThis.setInterval=(callback,delay=0,...args)=>{const token=setTimeout(callback,delay,...args);timers.get(token).interval=Math.max(1,Number(delay)||0);return token;};
  globalThis.clearInterval=globalThis.clearTimeout;
  const scheduling=schedulingFactory({now:()=>now,window:globalThis,reportError:events.reportError,timeOrigin});
  globalThis.performance=scheduling.performance;
  globalThis.requestAnimationFrame=scheduling.requestAnimationFrame;
  globalThis.cancelAnimationFrame=scheduling.cancelAnimationFrame;
  return {
    viewport(columns){return media.update(columns);},
    takeNavigation(){return stringify(locations.takeNavigation());},
    commitLocation(encoded){const event=locations.commit(JSON.parse(encoded));if(event)events.dispatchTrusted(globalThis,event);},
    setField(id,value,checked){const node=nodes.get(id);if(!node)throw new Error('Unknown field');const changed=node.value!==value || (checked!==null && checked!==undefined && node.checked!==checked);node.value=value;if(checked!==null && checked!==undefined)node.checked=checked;return changed;},
    event(id,type,value){const node=nodes.get(id);if(!node)throw new Error('Unknown event target');if(value!==null && value!==undefined)node.value=value;const event=type==='click'?new MouseEvent(type,{bubbles:true,cancelable:true,composed:true,view:globalThis,detail:0}):new Event(type,{bubbles:true,cancelable:type==='submit'});return !events.dispatchTrusted(node,event);},
    ready(){document.readyState='interactive';events.dispatchTrusted(document,new Event('DOMContentLoaded',{bubbles:true}));document.readyState='complete';events.dispatchTrusted(globalThis,new Event('load'));},
    tick(time,messageTask=true){now=time;let count=0;for(const [token,timer] of timers){if(timer.due<=now){timers.delete(token);if(timer.interval)timers.set(token,{...timer,due:now+timer.interval});try{Reflect.apply(timer.callback,globalThis,timer.args);}catch(error){events.reportError(error,'Timer callback');}if(++count>=100)break;}}scheduling.tick();if(messageTask)messaging.tick();return timers.size;},
    takeErrors(){return stringify(events.takeErrors());},
    pending(){return timers.size>0 || mutations.pending() || locations.pending() || scheduling.pending() || messaging.pending();},
    serialize(){return stringify(document);}
  };
})()
