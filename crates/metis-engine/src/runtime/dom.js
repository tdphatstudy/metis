(() => {
  'use strict';
  const listFactory=globalThis.__metisListFactory;delete globalThis.__metisListFactory;
  const formControlsFactory=globalThis.__metisFormControlsFactory;delete globalThis.__metisFormControlsFactory;
  const computedStyleFactory=globalThis.__metisComputedStyleFactory;delete globalThis.__metisComputedStyleFactory;
  const styleAttributesAllowed=globalThis.__metisStyleAttributesAllowed;delete globalThis.__metisStyleAttributesAllowed;
  const timelineFactory=globalThis.__metisTimelineFactory;delete globalThis.__metisTimelineFactory;
  const selectionFactory=globalThis.__metisSelectionFactory;delete globalThis.__metisSelectionFactory;
  const installIdb=globalThis.__metisIdb;delete globalThis.__metisIdb;
  const installStorage=globalThis.__metisStorage;delete globalThis.__metisStorage;
  const socketsFactory=globalThis.__metisSockets;delete globalThis.__metisSockets;
  const installCookies=globalThis.__metisCookies;delete globalThis.__metisCookies;
  const storedData=JSON.parse(globalThis.__metisStoredData);delete globalThis.__metisStoredData;
  const installPlatform=globalThis.__metisPlatform;delete globalThis.__metisPlatform;
  const [inlineScripts,inlineNonces]=JSON.parse(globalThis.__metisInlineScripts);delete globalThis.__metisInlineScripts;
  // Taken before a policy may turn it off for the page: inline scripts have their own rule.
  const evaluateScript=globalThis.eval;
  const streamsFactory=globalThis.__metisStreams;delete globalThis.__metisStreams;
  const compressionSource=globalThis.__metisCompression;delete globalThis.__metisCompression;
  const fetchFactory=globalThis.__metisFetchFactory;delete globalThis.__metisFetchFactory;
  const styleSheetFactory=globalThis.__metisStyleSheetFactory;delete globalThis.__metisStyleSheetFactory;
  const blobFactory=globalThis.__metisBlobFactory;delete globalThis.__metisBlobFactory;
  const animationsFactory=globalThis.__metisAnimationsFactory;delete globalThis.__metisAnimationsFactory;
  const urlSearchParamsFactory=globalThis.__metisURLSearchParamsFactory;delete globalThis.__metisURLSearchParamsFactory;
  const urlParserFactory=globalThis.__metisURLParserFactory;delete globalThis.__metisURLParserFactory;
  const urlMappingTable=globalThis.__metisURLMappingTable;delete globalThis.__metisURLMappingTable;
  const urlFactory=globalThis.__metisURLFactory;delete globalThis.__metisURLFactory;
  const xhrFactory=globalThis.__metisXhrFactory;delete globalThis.__metisXhrFactory;
  const rangeFactory=globalThis.__metisRangeFactory;delete globalThis.__metisRangeFactory;
  const historyFactory=globalThis.__metisHistoryFactory;delete globalThis.__metisHistoryFactory;
  const canvasFactory=globalThis.__metisCanvasFactory;delete globalThis.__metisCanvasFactory;
  const canvasColors=JSON.parse(globalThis.__metisCanvasColors);delete globalThis.__metisCanvasColors;
  const htmlElementFactory=globalThis.__metisHTMLElementFactory;delete globalThis.__metisHTMLElementFactory;
  const popoverFactory=globalThis.__metisPopoverFactory;delete globalThis.__metisPopoverFactory;
  const shadowFactory=globalThis.__metisShadowFactory;delete globalThis.__metisShadowFactory;
  const customElementsFactory=globalThis.__metisCustomElementsFactory;delete globalThis.__metisCustomElementsFactory;
  const htmlFragmentFactory=globalThis.__metisHTMLFragmentFactory;delete globalThis.__metisHTMLFragmentFactory;
  const htmlParser=globalThis.__metisHTMLParser;delete globalThis.__metisHTMLParser;
  const mediaFactory=globalThis.__metisMediaFactory;delete globalThis.__metisMediaFactory;
  const timerLimit=globalThis.__metisTimerLimit;delete globalThis.__metisTimerLimit;
  const viewportColumns=globalThis.__metisViewportColumns;delete globalThis.__metisViewportColumns;
  const viewportRows=globalThis.__metisViewportRows;delete globalThis.__metisViewportRows;
  const messageCloneFactory=globalThis.__metisMessageCloneFactory;delete globalThis.__metisMessageCloneFactory;
  const messagingFactory=globalThis.__metisMessagingFactory;delete globalThis.__metisMessagingFactory;
  const traversalFactory=globalThis.__metisTraversalFactory;delete globalThis.__metisTraversalFactory;
  const observerMultiplier=globalThis.__metisObserverMultiplier;delete globalThis.__metisObserverMultiplier;
  const mutationFactory=globalThis.__metisMutationFactory;delete globalThis.__metisMutationFactory;
  const characterDataFactory=globalThis.__metisCharacterDataFactory;delete globalThis.__metisCharacterDataFactory;
  const apply=Reflect.apply,createObject=Object.create,freezeObject=Object.freeze,assignObject=Object.assign;
  const NativeMap=Map,NativeWeakMap=WeakMap,NativeWeakSet=WeakSet,NativeWeakRef=WeakRef;
  const derefNode=WeakRef.prototype.deref;
  const arraySplice=Array.prototype.splice,arrayIndexOf=Array.prototype.indexOf,arraySlice=Array.prototype.slice,arrayPush=Array.prototype.push,arrayIncludes=Array.prototype.includes;
  const defineProperty=Object.defineProperty,ownProperty=Object.hasOwn,attributeNames=Object.keys;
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
  const navigationTiming=JSON.parse(globalThis.__metisNavigationTiming);delete globalThis.__metisNavigationTiming;
  const navigationOffset=navigationTiming?.script_start_ms ?? 0;
  const timeOrigin=navigationTiming?.time_origin_ms ?? Date.now();
  const documentURLsFactory=globalThis.__metisDocumentURLsFactory;delete globalThis.__metisDocumentURLsFactory;
  const locationFactory=globalThis.__metisLocationFactory;delete globalThis.__metisLocationFactory;
  const locationParts=JSON.parse(globalThis.__metisLocationParts);delete globalThis.__metisLocationParts;
  const admittedBase=JSON.parse(globalThis.__metisAdmittedBase);delete globalThis.__metisAdmittedBase;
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
  const emptyList=freezeObject(Object.create(Array.prototype,{length:{value:0},item:{value(){return null;}},namedItem:{value(){return null;}}}));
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
    // Capability flags are answered for what the worker really offers: scripts reach
    // their page's cookies, but no plugins and no touch input, and the browser never runs Java or an automation driver.
    get cookieEnabled(){navigatorInfo(this);return true;}
    get onLine(){navigatorInfo(this);return true;}
    get webdriver(){navigatorInfo(this);return false;}
    get pdfViewerEnabled(){navigatorInfo(this);return false;}
    get maxTouchPoints(){navigatorInfo(this);return 0;}
    get hardwareConcurrency(){navigatorInfo(this);return 1;}
    get doNotTrack(){navigatorInfo(this);return null;}
    get plugins(){navigatorInfo(this);return emptyList;}
    get mimeTypes(){navigatorInfo(this);return emptyList;}
    javaEnabled(){navigatorInfo(this);return false;}
    sendBeacon(target,body=null){
      navigatorInfo(this);
      if(!arguments.length)throw new TypeError('sendBeacon requires a URL');
      const url=new URLInterface(domString(target),baseAddress(document));
      const protocol=apply(urlProperties.protocol.get,url,[]);
      if(protocol!=='http:' && protocol!=='https:')throw new TypeError('Beacon requires HTTP or HTTPS');
      if(apply(urlProperties.origin.get,url,[])!==locationParts.origin)return false;
      if(body!==null && typeof body==='object'){
        const bytes=blobs.bytes(body)??fetchPlatform.bodyBytes(body);
        body=bytes?fetchPlatform.decodeUtf8(bytes.slice().buffer):queryParams.encodedBody(body)??domString(body);
      }else if(body!==null)body=body===undefined?null:domString(body);
      try{
        xhr.beacon(apply(urlProperties.href.get,url,[]),body);
        return true;
      }catch(error){if(error?.name==='QuotaExceededError')return false;throw error;}
    }
  }
  Object.defineProperty(Navigator.prototype,Symbol.toStringTag,{value:'Navigator',configurable:true});
  const navigator=Object.create(Navigator.prototype);navigators.add(navigator);
  globalThis.Navigator=Navigator;
  for(const name of ['navigator','clientInformation'])Object.defineProperty(globalThis,name,{get:()=>navigator,enumerable:true,configurable:true});
  const stringify = JSON.stringify;
  const emptyAttributes=freezeObject(createObject(null));
  let count = 0;
  // A numeric ID lets the terminal dispatch to a live DOM node. The index
  // must not keep obsolete detached subtrees alive in the script realm.
  const nodes=new PrivateMap();const ids=new PrivateWeakMap();
  function nodeById(id){
    const ref=nodes.get(id);
    return ref===undefined?undefined:apply(derefNode,ref,[]);
  }
  const initialScripts=new PrivateMap(),scriptState=createObject(null);
  scriptState.index=0;
  const createdScripts=new PrivateMap();
  // Scripts being downloaded. They run as they arrive, except those a page
  // marked async=false: one of these is requested only after the previous one ran.
  const activeDynamicScripts=new PrivateMap(),orderedScripts=new PrivateWeakMap();
  // Stylesheet links a script created: waiting to be connected, then waiting for their answer.
  const createdSheets=new PrivateMap(),activeSheets=new PrivateMap();
  let runningSheet=null,scannedSheetTree=-1,scannedSheetAttributes=-1,sheetCandidate=null;
  let scriptCandidate=null, orderedScript=null, runningDynamicScript=null;
  let scannedScriptTree=-1, scannedScriptAttributes=-1;
  const textValues=new PrivateWeakMap(), parents=new PrivateWeakMap(), childLists=new PrivateWeakMap();
  const parentOf=node=>parents.get(node)??null;
  const childrenOf=node=>childLists.get(node);
  const owners=new PrivateWeakMap(),documents=new PrivateWeakMap(),implementations=new PrivateWeakMap(),inlineHandlers=new PrivateWeakMap();
  const shadowRoots=new PrivateWeakMap(),shadowHosts=new PrivateWeakMap();
  const composedParent=node=>parentOf(node)??shadowHosts.get(node)??null;
  const treeRanks=new PrivateWeakMap();let treeRankCount=0;
  function treeRank(root){let rank=treeRanks.get(root);if(rank===undefined){rank=++treeRankCount;treeRanks.set(root,rank);}return rank;}
  function rootOf(node,composed=false){
    const parent=composed?composedParent:parentOf;
    for(let next=parent(node);next;next=parent(node))node=next;
    return node;
  }
  function focusIn(root){
    if(focusedElement && !focusable(focusedElement)){focusedElement=null;focusGeneration++;restyleAll();}
    let node=focusedElement;
    while(node){
      const tree=rootOf(node);
      if(tree===root)return node;
      node=shadowHosts.get(tree);
    }
    return null;
  }
  const templates=new PrivateWeakMap(),templateHosts=new PrivateWeakMap();
  // Where text that a script of the head writes for the body goes: before what the markup put there.
  let bodyStart;
  let document=null,focusedElement=null,focusGeneration=0,hasLiveRanges=false,buildingInitialTree=true,styleVersion=0,customs=null;
  function nodeCheck(node){if(!ids.has(node))throw new TypeError('Expected Node');return node;}
  function documentData(node){const state=documents.get(node);if(!state)throw new TypeError('Illegal Document invocation');return state;}
  function nodeDocument(node){nodeCheck(node);return node.nodeType===9?node:owners.get(node);}
  function changeOwner(node,owner){
    if(owners.get(node)===owner)return;
    const pending=[[node,owner]];
    while(pending.length){
      const [current,target]=pending.pop(),previous=owners.get(current);owners.set(current,target);
      if(customs?.active() && elementNames.has(current))customs.adopted(current,previous,target);
      for(const child of childrenOf(current))pending.push([child,target]);
      const shadow=shadowRoots.get(current);if(shadow)pending.push([shadow,target]);
      if(current.tag==='template'){const content=templates.get(current);if(content)pending.push([content,templateDocument(target)]);}
    }
  }
  const elementNames=new PrivateWeakMap(),attributeNamespaces=new PrivateWeakMap();
  const HTML_NS='http://www.w3.org/1999/xhtml';
  const XML_NS='http://www.w3.org/XML/1998/namespace',XMLNS_NS='http://www.w3.org/2000/xmlns/';
  function elementName(node){const data=elementNames.get(node);if(!data)throw new TypeError('Illegal Element invocation');return data;}
  const nodeTypes=Object.assign(Object.create(null),{'#text':3,'#cdata-section':4,'#processing-instruction':7,'#comment':8,'#document':9,'#doctype':10,'#document-fragment':11});
  let treeVersion=0;
  // Where the tree changed since styles were last read, so that a style that nothing around it
  // touched is kept. A selector looks at an element, its ancestors, their siblings and, for
  // `:has()`, below them. `anchored` holds what `:has()` found from an element, `placed` the
  // elements a selector asked for their place among siblings, `hollow` those
  // asked whether they are empty, `loose` holds elements whose tested state changes without a notice.
  let changeStamp=0,styleFloor=0,watchingStyles=false,styleChanges=[],styledHash='';
  const listStamps=new PrivateWeakMap(),ownStamps=new PrivateWeakMap(),textStamps=new PrivateWeakMap();
  const anchored=new PrivateWeakMap(),placed=new PrivateWeakMap(),hollow=new PrivateWeakMap(),loose=new PrivateMap();
  const unnoticed=node=>{loose.set(node,true);return true;};
  function restyleAll(){styleFloor=++changeStamp;watchingStyles=false;styleChanges=[];}
  function restyle(stamps,node){
    if(!watchingStyles)return;
    if(styleChanges.length>=256){restyleAll();return;}
    stamps.set(node,++changeStamp);styleChanges[styleChanges.length]=node;
  }
  const idIndexes=new PrivateWeakMap(),documentElements=new PrivateWeakMap();
  // Browsers expose the element with id `menu` as `window.menu`. The names live on an object
  // behind Window.prototype, where every real global and page variable hides them. A name
  // whose element is gone reads as undefined.
  const namedElements=createObject(null),namedPattern=/^[A-Za-z_$][\w$]*$/,matchPattern=RegExp.prototype.exec;
  const namedTags=['embed','form','img','object'];
  let namedCount=0;
  function exposeName(node){
    const names=[node.attrs.id,namedTags.includes(node.tag)?node.attrs.name:undefined];
    for(let index=0;index<2;index++){
      const name=names[index];
      if(!name || namedCount>=2048 || name.length>64 || apply(matchPattern,namedPattern,[name])===null || name in namedElements || name in EventTarget.prototype)continue;
      namedCount++;
      defineProperty(namedElements,name,{configurable:true,
        get(){
          const found=apply(elementById,document,[name]);
          if(found)return found;
          for(let at=0;at<namedTags.length;at++){
            const list=elementsByTag(document,namedTags[at]);
            for(let item=0;item<list.length;item++)if(list[item].attrs.name===name)return list[item];
          }
        },
        set(value){defineProperty(globalThis,name,{value,writable:true,enumerable:true,configurable:true});},
      });
    }
  }
  function invalidateIndexes(node,idOnly=false){
    const owner=documents.has(node)?node:owners.get(node);
    if(!owner || (!idIndexes.get(owner) && !documentElements.get(owner)))return;
    for(let ancestor=node;ancestor;ancestor=parentOf(ancestor)){
      if(ancestor===owner){
        idIndexes.set(owner,null);
        if(!idOnly)documentElements.set(owner,null);
        return;
      }
    }
  }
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
  // Callers pass lower-case names only.
  const readSelectorAttribute=(node,name)=>ownProperty(node.attrs,name)?node.attrs[name]:null;
  // State a script can ask about. There is no pointer, so `:hover` and `:active` stay unsupported.
  const isLink=node=>(isHTML(node,'a','area') || node.namespaceURI==='http://www.w3.org/2000/svg' && node.localName==='a') && ownProperty(node.attrs,'href');
  const canDisable=node=>isHTML(node,'button','input','select','textarea','option','optgroup','fieldset');
  function isDisabled(node){
    if(!canDisable(node))return false;
    if(isHTML(node,'option')){
      const group=parentOf(node);
      if(group && isHTML(group,'optgroup') && ownProperty(group.attrs,'disabled'))return true;
    }
    return isHTML(node,'option','optgroup')?ownProperty(node.attrs,'disabled'):excludedControl(node);
  }
  const selectors=selectorFactory(DOMException,readSelectorAttribute,node=>{if(node.localName.includes('-'))unnoticed(node);return customs.defined(node);},{
    checked:node=>isHTML(node,'option')?node.selected:isHTML(node,'input') && ['checkbox','radio'].includes(selectors.lower(node.attrs.type??'')) && checkedOf(node),
    disabled:isDisabled,enabled:node=>canDisable(node) && !isDisabled(node),
    link:isLink,'any-link':isLink,
    'popover-open':node=>popovers.isOpen(node),modal:node=>isHTML(node,'dialog') && htmlElements.isModal(node),
    // Keys and clicks arrive one by one: nothing is pointed at or held between them.
    hover:()=>false,active:()=>false,visited:()=>false,fullscreen:()=>false,autofill:()=>false,
    indeterminate:node=>isHTML(node,'input') && unnoticed(node) && node.indeterminate===true || isHTML(node,'progress') && node.attrs.value===undefined,
    required:node=>isHTML(node,'input','select','textarea') && node.attrs.required!==undefined,
    optional:node=>isHTML(node,'input','select','textarea') && node.attrs.required===undefined,
    'placeholder-shown':node=>isHTML(node,'input','textarea') && unnoticed(node) && !!node.attrs.placeholder && node.value==='',
    focus:node=>focusedElement===node,'focus-visible':node=>focusedElement===node,
    'focus-within':node=>{for(let at=focusedElement;at;at=composedParent(at))if(at===node)return true;return false;},
    target:node=>{
      const hash=locations.location.hash,id=node.attrs.id;
      if(hash.length<2 || !id || rootOf(node)!==document)return false;
      let name=hash.slice(1);
      if(name!==id)try{name=decodeURIComponent(name);}catch{return false;}
      return name===id && unnoticed(node) && apply(elementById,document,[id])===node;
    },
  },node=>elementNames.has(node),childrenOf,node=>childElements(node),(node,list,witness,scope)=>{
    let tests=anchored.get(node);if(!tests)anchored.set(node,tests=new PrivateMap());
    tests.set(list,{witness,scope});
  },node=>{placed.set(node,true);},node=>{hollow.set(node,true);},()=>treeVersion);
  const fail=name=>{throw new DOMException(name,name);};
  const snapshotName=/^[A-Za-z][A-Za-z0-9-]*$/;
  function snapshotSafe(node){return node.nodeType!==1 || snapshotName.test(node.localName) && (node.prefix===null || snapshotName.test(node.prefix));}
  function validInsertion(parent,node,child,excluded=[]) {
    nodeCheck(parent);nodeCheck(node);
    if(child!==null)nodeCheck(child);
    // The layout snapshot only carries plain element names, so an element with any other name
    // may only live below another such element and never joins a document or fragment.
    if(!snapshotSafe(node) && snapshotSafe(parent))throw new DOMException('Element name is outside the supported snapshot subset','NotSupportedError');
    const parentType=parent.nodeType,nodeType=node.nodeType;
    if(parentType!==1 && parentType!==9 && parentType!==11)fail('HierarchyRequestError');
    // Character-data nodes cannot be ancestors in a valid DOM tree.
    if(nodeType===1 || nodeType===9 || nodeType===11)for(let p=parent;p;p=composedParent(p) || templateHosts.get(p))if(p===node)fail('HierarchyRequestError');
    if(child!==null && parentOf(child)!==parent)fail('NotFoundError');
    if(![1,3,4,7,8,10,11].includes(nodeType))fail('HierarchyRequestError');
    if(parentType!==9){if(nodeType===10)fail('HierarchyRequestError');return;}
    if(node.nodeType===3 || node.nodeType===4)fail('HierarchyRequestError');
    if(node.nodeType===7 || node.nodeType===8)return;
    if(node.nodeType===11){
      if(node.children.length>1 || childrenOf(node).some(n=>n.nodeType===3 || n.nodeType===4))fail('HierarchyRequestError');
      if(!node.children.length)return;
    }
    const kept=childrenOf(parent).filter(n=>!excluded.includes(n));
    const index=child===null?childrenOf(parent).length:childrenOf(parent).indexOf(child);
    if(node.nodeType===1 || node.nodeType===11){
      if(kept.some(n=>n.nodeType===1) || childrenOf(parent).slice(index+1).some(n=>n.nodeType===10) || (child?.nodeType===10 && !excluded.includes(child)))fail('HierarchyRequestError');
    }else if(kept.some(n=>n.nodeType===10) || childrenOf(parent).slice(0,index).some(n=>n.nodeType===1 && (child!==null || !excluded.includes(n))))fail('HierarchyRequestError');
  }
  function childChange(target,addedNodes,removedNodes,previousSibling=null,nextSibling=null){
    if(mutations.active())mutations.queue({type:'childList',target,addedNodes,removedNodes,previousSibling,nextSibling});
    shadow.changed(target);
  }
  // Once a page defines a custom element, every tree change is one reaction
  // scope: callbacks run after the operation, when the tree is consistent.
  function reacting(operation,values){
    customs.hold();try{return apply(operation,undefined,values);}finally{customs.release();}
  }
  const connected=node=>documents.has(rootOf(node,true));
  function detachNode(node,suppress=false){
    if(!customs?.active() || !parentOf(node))return detachTree(node,suppress);
    const live=connected(node);
    return reacting(()=>{detachTree(node,suppress);if(live)customs.removed(node);},[]);
  }
  function detachTree(node,suppress){
    const parent=parentOf(node);if(!parent)return;nodeCheck(parent);
    const index=apply(arrayIndexOf,childrenOf(parent),[node]);if(index<0)fail('NotFoundError');
    const previous=childrenOf(parent)[index-1]||null,next=childrenOf(parent)[index+1]||null;
    if(hasLiveRanges)ranges.removed(parent,node,index);
    clearDetachedFocus(node);
    apply(arraySplice,childrenOf(parent),[index,1]);treeVersion++;restyle(listStamps,parent);
    if(mutations.active())mutations.removed(node,parent);
    parents.set(node,null);if(node.nodeType!==3)invalidateIndexes(parent);
    if(!suppress)childChange(parent,[],[node],previous,next);
  }
  function insertInternal(parent,node,ref,suppress=false,validate=true){
    const result=insertReacting(parent,node,ref,suppress,validate);
    if(createdScripts.size && connected(parent))runInlineScripts();
    return result;
  }
  function insertReacting(parent,node,ref,suppress,validate){
    if(!customs?.active())return insertTree(parent,node,ref,suppress,validate);
    return reacting(()=>{
      const added=ids.has(node) && node.nodeType===11?apply(arraySlice,childrenOf(node),[]):[node];
      const result=insertTree(parent,node,ref,suppress,validate);
      if(connected(parent))for(let index=0;index<added.length;index++)customs.inserted(added[index]);
      return result;
    },[]);
  }
  function insertTree(parent,node,ref,suppress,validate){
    if(validate)validInsertion(parent,node,ref);
    if(node===ref)ref=node.nextSibling;
    if(node.nodeType===11){
      const targetDocument=nodeDocument(parent),adopt=owners.get(node)!==targetDocument;
      if(hasLiveRanges && childrenOf(node).length)ranges.cleared(node);
      const moved=apply(arraySplice,childrenOf(node),[0]);if(moved.length){treeVersion++;restyle(listStamps,node);}
      for(let index=0;index<moved.length;index++){
        if(mutations.active())mutations.removed(moved[index],node);
        parents.set(moved[index],null);if(adopt)changeOwner(moved[index],targetDocument);
      }
      if(moved.length)childChange(node,[],moved);
      const siblings=childrenOf(parent),length=siblings.length;
      const index=ref===null?length:apply(arrayIndexOf,siblings,[ref]);
      const previous=siblings[index-1]||null;
      if(hasLiveRanges && moved.length)ranges.inserted(parent,index,moved.length);
      siblings.length+=moved.length;
      for(let position=length-1;position>=index;position--)siblings[position+moved.length]=siblings[position];
      for(let position=0;position<moved.length;position++){siblings[index+position]=moved[position];parents.set(moved[position],parent);}
      if(moved.length){invalidateIndexes(parent);treeVersion++;restyle(listStamps,parent);}
      if(moved.length && !suppress)childChange(parent,moved,[],previous,ref);
      return node;
    }
    detachNode(node);changeOwner(node,nodeDocument(parent));
    const index=ref===null?childrenOf(parent).length:apply(arrayIndexOf,childrenOf(parent),[ref]);
    const previous=childrenOf(parent)[index-1]||null;
    if(hasLiveRanges)ranges.inserted(parent,index,1);
    const siblings=childrenOf(parent);
    if(ref===null)apply(arrayPush,siblings,[node]);
    else apply(arraySplice,siblings,[index,0,node]);
    treeVersion++;restyle(listStamps,parent);parents.set(node,parent);if(node.nodeType!==3)invalidateIndexes(parent);
    if(!suppress)childChange(parent,[node],[],previous,ref);return node;
  }
  function replaceAll(parent,node){
    if(!customs?.active())return replaceTree(parent,node);
    const removed=connected(parent)?apply(arraySlice,childrenOf(parent),[]):[];
    return reacting(()=>{
      for(let index=0;index<removed.length;index++)customs.removed(removed[index]);
      replaceTree(parent,node);
    },[]);
  }
  function replaceTree(parent,node){
    const added=node===null?[]:node.nodeType===11?apply(arraySlice,childrenOf(node),[]):[node];
    // Remove the batch once. Repeated splice(0,1) shifts every remaining child
    // for each removal and makes large reactive replacements quadratic.
    if(hasLiveRanges && childrenOf(parent).length)ranges.cleared(parent);
    if(focusedElement!==parent)clearDetachedFocus(parent,true);
    const removed=apply(arraySplice,childrenOf(parent),[0]);let elements=false;
    for(let index=0;index<removed.length;index++){
      const child=removed[index];if(mutations.active())mutations.removed(child,parent);
      parents.set(child,null);if(child.nodeType!==3)elements=true;
    }
    if(removed.length){treeVersion++;restyle(listStamps,parent);if(elements)invalidateIndexes(parent);}
    if(node!==null)insertInternal(parent,node,null,true,false);
    if(removed.length || added.length)childChange(parent,added,removed);
  }
  // The shared tail of insertAdjacentElement and insertAdjacentText; false when `beforebegin` or
  // `afterend` has no parent to insert into.
  function insertAdjacent(target,position,node){
    let parent=target,reference=null;
    if(position==='beforebegin' || position==='afterend'){
      parent=parentOf(target);if(!parent)return false;
      reference=position==='beforebegin'?target:target.nextSibling;
    }else if(position==='afterbegin')reference=target.firstChild;
    else if(position!=='beforeend')fail('SyntaxError');
    insertInternal(parent,node,reference);
    return true;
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
    const visit=node=>{
      const children=childrenOf(node);
      for(let i=0;i<children.length;i++){
        const child=children[i];
        if(!elementNames.has(child))continue;
        if(match(child))result.push(child);
        visit(child);
      }
    };
    visit(root);return result;
  }
  const allLists=new WeakMap();
  class HTMLAllCollection {
    constructor(){throw new TypeError('Illegal constructor');}
    get length(){return allLists.get(this)().length;}
    item(index){const list=allLists.get(this)();index=Number(index)>>>0;return index<list.length?list[index]:null;}
    namedItem(name){
      name=domString(name);
      for(const node of allLists.get(this)())if(node.attrs.id===name || node.attrs.name===name && (node.tag==='a'||node.tag==='img'||node.tag==='form'||node.tag==='input'||node.tag==='select'||node.tag==='textarea'||node.tag==='button'||node.tag==='iframe'||node.tag==='embed'||node.tag==='object'))return node;
      return null;
    }
    *[Symbol.iterator](){yield* allLists.get(this)();}
  }
  // Live, stable view of all elements. It must be an object: pages compare
  // values with document.all, and undefined must never match it.
  function makeAllCollection(root){
    const collection=Object.create(HTMLAllCollection.prototype);
    allLists.set(collection,()=>collectElements(root,()=>true));
    return new Proxy(collection,{
      get(target,key){
        if(typeof key==='string' && /^(0|[1-9][0-9]*)$/.test(key)){const list=allLists.get(target)();return Number(key)<list.length?list[Number(key)]:undefined;}
        return Reflect.get(target,key,target);
      },
      has(target,key){
        if(typeof key==='string' && /^(0|[1-9][0-9]*)$/.test(key))return Number(key)<allLists.get(target)().length;
        return Reflect.has(target,key);
      },
    });
  }
  function qualifiedTag(name){
    return name.prefix===null?name.localName:name.prefix+':'+name.localName;
  }
  // The first document-wide lookup builds one bucket per actual tag, even
  // when scripts repeatedly request names absent from the document. Snapshots
  // are copied on read. Never index detached subtrees or shadow roots here.
  function tagIndex(root,html){
    let index=documentElements.get(root);
    if(index)return index;
    const all=[],tags=new PrivateMap();
    function visit(node){
      const children=childrenOf(node);
      for(let i=0;i<children.length;i++){
        const child=children[i],name=elementNames.get(child);
        if(!name)continue;
        const key=html?(name.foldedQualified??=selectors.lower(qualifiedTag(name))):qualifiedTag(name);
        let bucket=tags.get(key);
        if(!bucket){
          bucket={elements:[],foreign:false};
          tags.set(key,bucket);
        }
        if(html && name.namespaceURI!==HTML_NS)bucket.foreign=true;
        bucket.elements[bucket.elements.length]=child;
        all[all.length]=child;
        visit(child);
      }
    }
    visit(root);
    index={all,tags};
    documentElements.set(root,index);
    return index;
  }
  const lists=listFactory({string:domString,attribute:readSelectorAttribute,version:()=>treeVersion+styleVersion,WeakMap:PrivateWeakMap});
  const childElements=node=>{
    const elements=[],children=childrenOf(node);
    for(let i=0;i<children.length;i++)if(elementNames.has(children[i]))elements[elements.length]=children[i];
    return elements;
  };
  const liveTags=(root,tag)=>{tag=domString(tag);return lists.live(lists.HTMLCollection,()=>elementsByTag(root,tag));};
  const liveClasses=(root,names)=>{names=domString(names);return lists.live(lists.HTMLCollection,()=>elementsByClass(root,names));};
  const documentList=(root,tag)=>lists.keep(root,tag,lists.HTMLCollection,()=>elementsByTag(root,tag));
  function elementsByTag(root,tag) {
    tag=domString(tag);
    const html=documents.get(nodeDocument(root))?.html,folded=html?selectors.lower(tag):tag;
    if(documents.has(root)){
      const index=tagIndex(root,html);
      if(tag==='*')return apply(arraySlice,index.all,[0]);
      const bucket=index.tags.get(folded);
      if(!bucket)return [];
      if(!bucket.foreign)return apply(arraySlice,bucket.elements,[0]);
      const result=[];
      for(let i=0;i<bucket.elements.length;i++){
        const child=bucket.elements[i],name=elementNames.get(child);
        if(name.namespaceURI===HTML_NS || qualifiedTag(name)===tag)result.push(child);
      }
      return result;
    }
    if(tag==='*')return collectElements(root,()=>true);
    return collectElements(root,node=>{
      const name=elementNames.get(node),qualified=qualifiedTag(name);
      if(!html || name.namespaceURI!==HTML_NS)return qualified===tag;
      return (name.foldedQualified??=selectors.lower(qualified))===folded;
    });
  }
  function elementsByClass(root,value) {
    const names=selectors.words(domString(value));
    return names.length?collectElements(root,node=>{
      const value=readSelectorAttribute(node,'class');
      if(!value)return false;
      return names.every(name=>selectors.hasWord(value,name));
    }):[];
  }
  let messaging=null,mayHaveBase=false;
  const events=eventFactory(DOMException,{
    now:()=>now,window:globalThis,
    isWindow:value=>value===globalThis,
    isImage:value=>value instanceof Node && value.tag==='img',
    isMessageSource:value=>value===globalThis || !!messaging?.isPort(value),
    isMessagePort:value=>!!messaging?.isPort(value),
    parent(target,event,origin,composed){
      if(!ids.has(target))return null;
      if(target===document)return event.type==='load'?null:globalThis;
      if(shadowHosts.has(target))return composed || rootOf(origin)!==target ? shadowHosts.get(target) : null;
      return shadow.assignedSlot(target)??parentOf(target);
    },
    crossesRoot:(node,target)=>shadowHosts.has(node) && rootOf(target)===node,
    conceals:(node,listener)=>ids.has(node) && ids.has(listener)?shadow.concealed(node,listener):ids.has(node) && shadow.concealed(node,document),
    handler:(target,type)=>(target instanceof Node || target===globalThis)?target['on'+type]:null,
    defaultPassive:(type,target)=>['touchstart','touchmove','wheel','mousewheel'].includes(type) && (target===globalThis || target instanceof Node && [9].includes(target.nodeType) || target instanceof Node && ['html','body'].includes(target.tag))
  });
  const {Event,CustomEvent,EventTarget,UIEvent,MouseEvent}=events;
  const platformPrototypes=new PrivateWeakSet();
  const cloneMessage=messageCloneFactory(DOMException,{
    isPlatform:value=>value===globalThis || ids.has(value) || exceptions.has(value) || events.isPlatform(value),
    isPlatformPrototype:value=>platformPrototypes.has(value),
  });
  messaging=messagingFactory(DOMException,events,cloneMessage);
  const media=mediaFactory(DOMException,events,viewportColumns,viewportRows);
  const mutations=mutationFactory(DOMException,observerMultiplier,{isNode:node=>ids.has(node),parent:parentOf,reportError:events.reportError,list:lists.fixed});
  const styles=styleFactory(DOMException,selectors.compile);
  function readTextValue(){if(!textValues.has(this))throw new TypeError('Illegal CharacterData invocation');return textValues.get(this);}
  function updateTextValue(node,value,offset,removed,inserted){
    const oldValue=textValues.get(node);textValues.set(node,value);styleVersion++;
    const parent=parentOf(node);if(parent)restyle(textStamps,parent);
    if(hasLiveRanges)ranges.textChanged(node,offset,removed,inserted);
    if(mutations.active())mutations.queue({type:'characterData',target:node,oldValue});
  }
  function writeTextValue(value){
    if(!textValues.has(this))throw new TypeError('Illegal CharacterData invocation');
    value=domString(value);
    updateTextValue(this,value,0,textValues.get(this).length,value.length);
  }
  function allocateNode(Type,data,owner){const node=createObject(Type.prototype);events.register(node);initializeNode(node,data,owner);return node;}
  function appendParsedChildren(parent,children,owner){
    if(!children)return;
    for(let i=0;i<children.length;i++){
      if(buildingInitialTree && children[i].tag==='template' && children[i].attrs?.shadowrootmode!==undefined){
        const root=shadow.written(parent,children[i].attrs);
        if(root){appendParsedChildren(root,children[i].template_content?.children,owner);continue;}
      }
      const child=makeNode(children[i],owner);
      // The initial tree is already constructed and bounded by the Rust HTML parser.
      // Fresh children have the final owner and no observable prior attachment.
      if(buildingInitialTree){
        parents.set(child,parent);
        childrenOf(parent)[childrenOf(parent).length]=child;
      }else apply(insertNode,parent,[child,null]);
    }
  }
  function initializeNode(node,data,owner){
      if(++count > 50000) throw new RangeError('DOM node limit');
      const element=!data.tag.startsWith('#');
      // Only elements can appear as terminal action targets or document IDs.
      if(element)nodes.set(count,new NativeWeakRef(node));
      if(data.tag==='base')mayHaveBase=true;
      ids.set(node,count);owners.set(node,data.tag==='#document'?null:owner);
      if(buildingInitialTree && data.initial_script)initialScripts.set(data.initial_script,node);
      node.tag=data.tag;
      if(['#text','#cdata-section','#comment','#processing-instruction'].includes(data.tag)){
        textValues.set(node,data.text||'');
        defineProperty(node,'text',{enumerable:true,get:readTextValue,set:writeTextValue});
      }else if(data.tag.startsWith('#'))node.text=data.text||'';
      node.attrs=data.tag.startsWith('#') && (data.attrs===undefined || data.attrs===emptyAttributes)?emptyAttributes:assignObject(createObject(null),data.attrs);
      if(element && (buildingInitialTree || owner===document))exposeName(node);
      if(data.attribute_namespaces)attributeNamespaces.set(node,assignObject(createObject(null),data.attribute_namespaces));
      if(element)elementNames.set(node,{localName:data.tag,namespaceURI:Object.hasOwn(data,'namespace')?data.namespace:HTML_NS,prefix:data.prefix ?? null,foldedQualified:null});
      childLists.set(node,[]); parents.set(node,null);
      appendParsedChildren(node,data.children,owner);
      if(buildingInitialTree && (data.computed_rules || data.admitted_inline_style))computedStyles.remember(node,data.computed_rules,data.admitted_inline_style);
      if(!data.skipHandlers && node.attrs!==emptyAttributes)for(const [name,source] of Object.entries(node.attrs)){if(/^on[a-z]+$/.test(name)){const callback=handlerFrom(name,source);if(!callback)continue;node[name]=callback;let handlers=inlineHandlers.get(node);if(!handlers){handlers=new PrivateMap();inlineHandlers.set(node,handlers);}handlers.set(name,{source,callback});}}
  }
  // A handler that is not a script stands for none; the rest of the page goes on.
  let unreadHandlers=0;
  function handlerFrom(name,source){
    try{return new Function('event',source);}
    catch(error){if(unreadHandlers++<4)events.note('Attribute '+name+' skipped: '+events.messageOf(error));return null;}
  }
  class Node extends EventTarget {
    get baseURI(){nodeCheck(this);return baseAddress(nodeDocument(this));}
    constructor(){throw new TypeError('Illegal constructor');}
    get nodeType() { return nodeTypes[this.tag] ?? (this.tag.startsWith('#')?0:1); }
    get nodeName() { return this.nodeType===1?this.tagName:this.nodeType===10?this.text:this.nodeType===7?this.target:this.tag; }
    get childNodes(){nodeCheck(this);return lists.keep(this,'childNodes',lists.NodeList,()=>childrenOf(this));}
    get firstChild() { return childrenOf(this)[0] || null; }
    get lastChild() { return childrenOf(this)[childrenOf(this).length-1] || null; }
    get previousSibling() { const siblings=childrenOf(parentOf(this));return siblings?.[siblings.indexOf(this)-1] || null; }
    get nextSibling() { const siblings=childrenOf(parentOf(this));return siblings?.[siblings.indexOf(this)+1] || null; }
    get previousElementSibling() { let n=this.previousSibling;while(n && n.nodeType!==1)n=n.previousSibling;return n; }
    get nextElementSibling() { let n=this.nextSibling;while(n && n.nodeType!==1)n=n.nextSibling;return n; }
    get parentNode(){nodeCheck(this);return parentOf(this);}
    get parentElement() { return parentOf(this)?.nodeType===1?parentOf(this):null; }
    get ownerDocument() { nodeCheck(this);return owners.get(this); }
    get isConnected() { nodeCheck(this);return connected(this); }
    get nodeValue() {nodeCheck(this);return [3,4,7,8].includes(this.nodeType)?this.text:null;}
    set nodeValue(value) {nodeCheck(this);if([3,4,7,8].includes(this.nodeType))this.text=value==null?'':domString(value);}
    cloneNode(deep=false){nodeCheck(this);return cloneTree(this,owners.get(this),!!deep);}
    getRootNode(options) { nodeCheck(this);return rootOf(this,!!options?.composed); }
    isSameNode(other){nodeCheck(this);if(other!=null && !(other instanceof Node))throw new TypeError('Expected Node');return other===this;}
    isEqualNode(other){nodeCheck(this);if(other==null)return false;if(!(other instanceof Node))throw new TypeError('Expected Node');return equalNodes(this,other);}
    hasChildNodes() { return childrenOf(this).length>0; }
    compareDocumentPosition(other){
      nodeCheck(this);
      if(!(other instanceof Node))throw new TypeError('Expected Node');
      nodeCheck(other);
      if(other===this)return 0;
      const chain=node=>{const path=[];for(let next=node;next;next=parentOf(next))path.push(next);return path;};
      const mine=chain(this),theirs=chain(other);
      const rootA=mine[mine.length-1],rootB=theirs[theirs.length-1];
      // Nodes of separate trees are ordered by a stable but arbitrary rank, as the spec allows.
      if(rootA!==rootB)return 1|32|(treeRank(rootA)<treeRank(rootB)?4:2);
      if(theirs.includes(this))return 4|16;
      if(mine.includes(other))return 2|8;
      let i=mine.length-1,j=theirs.length-1;
      while(i>0 && j>0 && mine[i-1]===theirs[j-1]){i--;j--;}
      const siblings=childrenOf(mine[i])||[];
      return siblings.indexOf(theirs[j-1])>siblings.indexOf(mine[i-1])?4:2;
    }
    contains(other) { if(other==null)return false;if(!(other instanceof Node))throw new TypeError('Expected Node');for(let p=other;p;p=parentOf(p))if(p===this)return true;return false; }
    get textContent() { return [3,4,7,8].includes(this.nodeType)?this.text:[9,10].includes(this.nodeType)?null:childrenOf(this).filter(n=>n.nodeType===1 || n.nodeType===3 || n.nodeType===4).map(n=>n.textContent).join(''); }
    set textContent(value) {
      nodeCheck(this);
      value=value==null?'':domString(value);
      if(textValues.has(this)){updateTextValue(this,value,0,textValues.get(this).length,value.length);return;}
      if(!elementNames.has(this) && (documents.has(this) || apply(nativeNodeType,this,[])!==11))return;
      const text=value?makeNode({tag:'#text',text:value},nodeDocument(this)):null;
      if(childrenOf(this).length)replaceAll(this,text);
      else if(text)insertInternal(this,text,null,false,false);
    }
    get value() {
      if(this.tag==='textarea')return this.textContent;
      if(this.tag==='option')return optionValue(this);
      if(this.tag==='select'){
        const option=selectedOptions(this)[0];
        return option ? optionValue(option) : '';
      }
      return this.getAttribute('value') || '';
    }
    set value(value) {
      value=String(value);
      if(this.tag==='textarea'){
        if(this.textContent!==value){keepFirstValue(this);htmlElements.valueChanged(this,value);}
        this.textContent=value;
      }else if(this.tag==='input'){
        if((this.attrs.value??'')!==value){keepFirstValue(this);htmlElements.valueChanged(this,value);}
        this.setAttribute('value',value);
      }
      else if(this.tag==='select'){
        let found=false;
        for(const option of collectElements(this,node=>isHTML(node,'option'))){
          const chosen=!found && optionValue(option)===value;
          setChoice(option,chosen);
          found ||= chosen;
        }
        noSelection.set(this,!found);
      }else this.setAttribute('value',value);
    }
    get checked() { return this.hasAttribute('checked'); }
    set checked(value) { if(!firstChecks.has(this))firstChecks.set(this,this.hasAttribute('checked'));if(value)this.setAttribute('checked','');else this.removeAttribute('checked'); }
    appendChild(node) { return apply(insertNode,this,[node,null]); }
    insertBefore(node,ref) {
      if(arguments.length<2)throw new TypeError('insertBefore requires two arguments');
      return insertInternal(this,node,ref===undefined?null:ref);
    }
    removeChild(node) {nodeCheck(this);nodeCheck(node);if(parentOf(node)!==this)fail('NotFoundError');detachNode(node);return node;}
    replaceChild(node,old) {
      if(arguments.length<2)throw new TypeError('replaceChild requires two arguments');
      nodeCheck(old);validInsertion(this,node,old,[old]);
      let reference=old.nextSibling;if(reference===node)reference=node.nextSibling;
      const replace=()=>{
      const previous=old.previousSibling;
      detachNode(node);changeOwner(node,nodeDocument(this));
      const removed=parentOf(old)?[old]:[];if(parentOf(old))detachNode(old,true);
      const added=node.nodeType===11?apply(arraySlice,childrenOf(node),[]):[node];
      insertInternal(this,node,reference,true,false);
      childChange(this,added,removed,previous,reference);return old;
      };
      return customs?.active()?reacting(replace,[]):replace();
    }
    remove() {nodeCheck(this);detachNode(this);}
    replaceChildren(...values) {
      const node=convertNodes(values,nodeDocument(this));
      validInsertion(this,node,null,childrenOf(this));replaceAll(this,node);
    }
    append(...values) {insertInternal(this,convertNodes(values,nodeDocument(this)),null);}
    prepend(...values) {insertInternal(this,convertNodes(values,nodeDocument(this)),this.firstChild);}
    // ChildNode. The "viable" sibling skips the nodes being inserted, since converting them moves them.
    before(...values) {
      nodeCheck(this);const parent=parentOf(this);if(!parent)return;
      let previous=this.previousSibling;while(previous && apply(arrayIncludes,values,[previous]))previous=previous.previousSibling;
      const node=convertNodes(values,nodeDocument(this));
      insertInternal(parent,node,previous?previous.nextSibling:parent.firstChild);
    }
    after(...values) {
      nodeCheck(this);const parent=parentOf(this);if(!parent)return;
      let next=this.nextSibling;while(next && apply(arrayIncludes,values,[next]))next=next.nextSibling;
      insertInternal(parent,convertNodes(values,nodeDocument(this)),next);
    }
    replaceWith(...values) {
      nodeCheck(this);const parent=parentOf(this);if(!parent)return;
      let next=this.nextSibling;while(next && apply(arrayIncludes,values,[next]))next=next.nextSibling;
      const node=convertNodes(values,nodeDocument(this));
      if(parentOf(this)===parent)apply(replaceNode,parent,[node,this]);else insertInternal(parent,node,next);
    }
    toJSON() {
      const name=elementNames.get(this);
      return {node_id:ids.get(this),tag:this.tag,namespace:name?.namespaceURI ?? null,prefix:name?.prefix ?? null,text:name?'':this.text,attrs:this.attrs,children:childrenOf(this),template_content:this.tag==='template'?templates.get(this):undefined};
    }
  }
  const insertNode=Node.prototype.insertBefore,replaceNode=Node.prototype.replaceChild;
  const nativeNodeType=Object.getOwnPropertyDescriptor(Node.prototype,'nodeType').get;
  const nativeTextContent=Object.getOwnPropertyDescriptor(Node.prototype,'textContent').get;
  const computedStyles=computedStyleFactory(DOMException,styles,media,{
    isElement:node=>elementNames.has(node),attr:(node,name)=>ownProperty(node.attrs,name)?node.attrs[name]:null,
    tag:node=>elementName(node).localName,text:node=>apply(nativeTextContent,node,[]),
    parent:parentOf,version:()=>treeVersion,styleVersion:()=>styleVersion,document:()=>document,
    box(node){const {width,height}=measuredRect(node);return [width,height];},
    // Where an element is in the document, as the index in each list of children down to it.
    route(node){
      const route=[];
      for(let up=parentOf(node);up;node=up,up=parentOf(up))route[route.length]=apply(arrayIndexOf,childrenOf(up),[node]);
      return node===document?route.reverse():null;
    },
    compile:selectors.compile,string:domString,
    // The page's fragment moves without touching the tree.
    floor(){
      const hash=locations.location.hash;
      if(hash!==styledHash){styledHash=hash;restyleAll();}
      return styleFloor;
    },
    restart:restyleAll,now:()=>changeStamp,
    // Whether anything a rule can see of this element changed after `at`; its ancestors are asked apart.
    fresh:(node,parent,at)=>styleFloor<=at && !(ownStamps.get(node)>at) && !(listStamps.get(parent)>at && placed.has(node)) &&
      !(hollow.has(node) && (listStamps.get(node)>at || textStamps.get(node)>at)),
    // Whether the text or attributes of a stylesheet's element changed after `at`.
    edited:(node,at)=>styleFloor>at || ownStamps.get(node)>at || textStamps.get(node)>at || listStamps.get(node)>at,
    // Closes the changes so far and gives the moment that a style computed now belongs to.
    settle(relational){
      if(watchingStyles){
        const changes=styleChanges;
        const again=node=>{const parent=parentOf(node);ownStamps.set(node,++changeStamp);if(parent)listStamps.set(parent,changeStamp);};
        if(relational){
          // What `:has()` found still stands unless it was in a part that changed; what it did
          // not find can only have come there.
          const holds=(outer,node)=>{for(let at=node;at;at=parentOf(at))if(at===outer)return true;return false;};
          const places=new PrivateMap();
          for(let index=0;index<changes.length;index++)places.set(changes[index],true);
          loose.forEach((_,node)=>places.set(node,true));
          const many=places.size>32,seen=new PrivateMap();
          places.forEach((_,place)=>{
            for(let at=place;at && !(many && seen.has(at));at=parentOf(at)){
              if(many)seen.set(at,true);
              const tests=anchored.get(at);if(!tests)continue;
              let stands=!many;
              if(stands)tests.forEach(({witness,scope},list)=>{
                if(stands)stands=witness?holds(at,witness) && !holds(place,witness):!selectors.leadsWithin(at,list,place,scope);
              });
              if(!stands){anchored.set(at,null);again(at);}
            }
          });
        }
        loose.forEach((_,node)=>again(node));
      }
      loose.clear();styleChanges=[];watchingStyles=true;
      return changeStamp;
    },
  },styleAttributesAllowed);
  const ranges=rangeFactory(DOMException,{
    check:nodeCheck,type:node=>apply(nativeNodeType,node,[]),parent:parentOf,
    children:childrenOf,text:node=>textValues.get(node),document:()=>document,
    string:domString,track:value=>{hasLiveRanges=value;},
    fragment(node,value){
      const owner=nodeDocument(node);
      let element=elementNames.has(node)?node:parentOf(node);
      const name=elementNames.get(element);
      if(!name || (name.namespaceURI===HTML_NS && name.localName==='html'))element=makeNode({tag:'body'},owner);
      return fragments.parse(element,value,owner);
    },
  });
  const traversal=traversalFactory(DOMException,{isNode:node=>ids.has(node),parent:parentOf,children:childrenOf,type:node=>apply(nativeNodeType,node,[]),version:()=>treeVersion});
  // These decide which radio button, option or form owner another element sees.
  const spreadingAttributes=new Set(['checked','selected','type','name','form','multiple','slot']);
  function attributeChanged(element,name,oldValue){
    const metadata=attributeNamespaces.get(element)?.[name],namespace=metadata?.[0] ?? null;
    styleVersion++;
    restyle(ownStamps,element);
    if(name!=='style'){
      if(spreadingAttributes.has(name))restyleAll();
      else{const parent=parentOf(element);if(parent)restyle(listStamps,parent);}
    }
    if(!ownProperty(element.attrs,name))detachListedAttribute(element,name,oldValue);
    if(namespace===null && name==='id')invalidateIndexes(element,true);
    if(namespace===null && (name==='id'||name==='name') && owners.get(element)===document)exposeName(element);
    if(namespace===null && (name==='width'||name==='height'))canvas.reset(element);
    if(mutations.active())mutations.queue({type:'attributes',target:element,attributeName:metadata?.[1] ?? name,attributeNamespace:namespace,oldValue});
    if(namespace===null && name==='slot')shadow.changed(parentOf(element));
    if(namespace===null && name==='name' && element.tag==='slot')shadow.changed(element);
    if(customs?.active())reacting(customs.attribute,[element,metadata?.[1] ?? name,oldValue,ownProperty(element.attrs,name)?element.attrs[name]:null,namespace]);
  }
  const normalizeAttributeNamespace=value=>value==null?null:domString(value)||null;
  function attributeKey(element,namespace,local){
    const attrs=element.attrs,metadata=attributeNamespaces.get(element);
    if(namespace===null)return !metadata?.[local] && ownProperty(attrs,local)?local:null;
    if(metadata)for(const key of attributeNames(metadata)){
      const [ns,name]=metadata[key];
      if(ns===namespace && name===local && ownProperty(attrs,key))return key;
    }
    return null;
  }
  function attributeName(element,name){
    const namespace=elementName(element).namespaceURI;
    // Lowercase names are unchanged in any document or namespace.
    if(typeof name==='string' && !/[A-Z]/.test(name))return name;
    name=domString(name);
    return namespace===HTML_NS && documents.get(owners.get(element))?.html?selectors.lower(name):name;
  }
  function removeContentAttribute(element,name){
    if(!ownProperty(element.attrs,name))return;
    const oldValue=element.attrs[name];delete element.attrs[name];attributeChanged(element,name,oldValue);
    const metadata=attributeNamespaces.get(element);if(metadata)delete metadata[name];
  }
  // What a control held before it was changed, for form.reset() and defaultValue.
  const firstValues=new PrivateWeakMap(),firstChecks=new PrivateWeakMap();
  function keepFirstValue(node){if(!firstValues.has(node))firstValues.set(node,isHTML(node,'textarea')?node.textContent:node.attrs.value??null);}
  class Element extends Node {
    get tagName() { const data=elementName(this),name=data.prefix===null?data.localName:data.prefix+':'+data.localName;return data.namespaceURI===HTML_NS && documents.get(owners.get(this))?.html?name.toUpperCase():name; }
    get id() { elementName(this);return this.attrs.id ?? ''; }
    set id(value) { elementName(this);this.setAttribute('id',value); }
    get className() { elementName(this);return this.attrs.class ?? ''; }
    set className(value) { elementName(this);this.setAttribute('class',value); }
    get style() { elementName(this);return styles.getStyle(this); }
    set style(value) { elementName(this);styles.getStyle(this).cssText = value; }
    get attributes(){elementName(this);return listAttributes(this);}
    get classList(){elementName(this);return classTokens(this);}
    constructor(){throw new TypeError('Illegal constructor');}
    matches(selector) {
      elementName(this);
      if(!arguments.length)throw new TypeError('matches requires a selector');
      return selectors.compile(selector)(this)(this);
    }
    closest(selector) {
      elementName(this);
      if(!arguments.length)throw new TypeError('closest requires a selector');
      const match=selectors.compile(selector)(this);
      for(let node=this;elementNames.has(node);node=parentOf(node))if(match(node))return node;
      return null;
    }
    getAttribute(name) { name=attributeName(this,name);return ownProperty(this.attrs,name)?this.attrs[name]:null; }
    setAttribute(name,value) {
      name=attributeName(this,name);
      value=domString(value);const oldValue=ownProperty(this.attrs,name)?this.attrs[name]:null;
      this.attrs[name]=value;attributeChanged(this,name,oldValue);
    }
    removeAttribute(name) { removeContentAttribute(this,attributeName(this,name)); }
    hasAttribute(name) { return ownProperty(this.attrs,attributeName(this,name)); }
    toggleAttribute(name,force){
      if(!arguments.length)throw new TypeError('toggleAttribute requires a name');
      name=attributeName(this,name);
      if(!name || /[\0\t\n\f\r /=>]/.test(name))fail('InvalidCharacterError');
      const present=ownProperty(this.attrs,name), enabled=force===undefined?!present:!!force;
      if(enabled && !present){
        this.attrs[name]='';attributeChanged(this,name,null);
      }else if(!enabled && present)removeContentAttribute(this,name);
      return enabled;
    }
    getAttributeNS(namespace,local){
      elementName(this);if(arguments.length<2)throw new TypeError('getAttributeNS requires two arguments');
      const key=attributeKey(this,normalizeAttributeNamespace(namespace),domString(local));
      return key===null?null:this.attrs[key];
    }
    hasAttributeNS(namespace,local){
      elementName(this);if(arguments.length<2)throw new TypeError('hasAttributeNS requires two arguments');
      return attributeKey(this,normalizeAttributeNamespace(namespace),domString(local))!==null;
    }
    setAttributeNS(namespace,qualified,value){
      elementName(this);if(arguments.length<3)throw new TypeError('setAttributeNS requires three arguments');
      namespace=normalizeAttributeNamespace(namespace);qualified=domString(qualified);value=domString(value);
      if(qualified.length>1024 || namespace!==null && namespace.length>4096)fail('QuotaExceededError');
      if(!/^[A-Za-z_][A-Za-z0-9_.-]*(?::[A-Za-z_][A-Za-z0-9_.-]*)?$/.test(qualified))fail('InvalidCharacterError');
      const colon=qualified.indexOf(':'),prefix=colon<0?null:qualified.slice(0,colon),local=qualified.slice(colon+1);
      if(prefix!==null && namespace===null || prefix==='xml' && namespace!==XML_NS || (qualified==='xmlns'||prefix==='xmlns') !== (namespace===XMLNS_NS))fail('NamespaceError');
      const existing=attributeKey(this,namespace,local);
      if(existing===null && ownProperty(this.attrs,qualified))fail('NotSupportedError');
      const key=existing ?? qualified, oldValue=existing===null?null:this.attrs[key];
      if(namespace!==null && existing===null){
        let metadata=attributeNamespaces.get(this);
        if(!metadata){metadata=createObject(null);attributeNamespaces.set(this,metadata);}
        metadata[key]=[namespace,local];
      }
      this.attrs[key]=value;attributeChanged(this,key,oldValue);
    }
    removeAttributeNS(namespace,local){
      elementName(this);if(arguments.length<2)throw new TypeError('removeAttributeNS requires two arguments');
      const key=attributeKey(this,normalizeAttributeNamespace(namespace),domString(local));
      if(key===null)return;
      const value=this.attrs[key];delete this.attrs[key];attributeChanged(this,key,value);
      const metadata=attributeNamespaces.get(this);if(metadata)delete metadata[key];
    }
    hasAttributes(){elementName(this);return attributeNames(this.attrs).length!==0;}
    getAttributeNames(){elementName(this);return attributeNames(this.attrs);}
    get innerHTML(){return fragments.get(this);}
    set innerHTML(value){fragments.set(this,value);}
    get outerHTML(){return fragments.get(this,this,true);}
    set outerHTML(value){
      elementName(this);
      const text=value===null?'':domString(value),parent=parentOf(this);
      if(!parent)return;
      if(apply(nativeNodeType,parent,[])===9)fail('NoModificationAllowedError');
      const fragment=fragments.parseAt(parent,text);
      apply(replaceNode,parent,[fragment,this]);
    }
    insertAdjacentElement(position,element){
      elementName(this);
      if(arguments.length<2)throw new TypeError('insertAdjacentElement requires two arguments');
      position=selectors.lower(domString(position));
      if(!elementNames.has(element))throw new TypeError('insertAdjacentElement requires an Element');
      return insertAdjacent(this,position,element)?element:null;
    }
    insertAdjacentText(position,data){
      elementName(this);
      if(arguments.length<2)throw new TypeError('insertAdjacentText requires two arguments');
      position=selectors.lower(domString(position));data=domString(data);
      insertAdjacent(this,position,makeNode({tag:'#text',text:data},nodeDocument(this)));
    }
    insertAdjacentHTML(position,text){
      elementName(this);
      if(arguments.length<2)throw new TypeError('insertAdjacentHTML requires two arguments');
      position=selectors.lower(domString(position));text=domString(text);
      let parent=this,reference=null;
      if(position==='beforebegin'||position==='afterend'){
        parent=parentOf(this);
        if(!parent || apply(nativeNodeType,parent,[])===9)fail('NoModificationAllowedError');
        const siblings=childrenOf(parent);
        reference=position==='beforebegin'?this:siblings[apply(arrayIndexOf,siblings,[this])+1]??null;
      }else if(position==='afterbegin')reference=childrenOf(this)[0]??null;
      else if(position!=='beforeend')fail('SyntaxError');
      const fragment=fragments.parseAt(parent,text,true);
      apply(insertNode,parent,[fragment,reference]);
    }
    get namespaceURI(){return elementName(this).namespaceURI;}
    get localName(){return elementName(this).localName;}
    get prefix(){return elementName(this).prefix;}
    getElementsByTagName(tag){elementName(this);if(!arguments.length)throw new TypeError('getElementsByTagName requires a name');return liveTags(this,tag);}
    getElementsByClassName(value){elementName(this);if(!arguments.length)throw new TypeError('getElementsByClassName requires names');return liveClasses(this,value);}
  }
  class HTMLElement extends Element {
    constructor(){return customs.constructElement(new.target);}
    get innerText() { elementName(this);return this.textContent; }
    set innerText(value) { elementName(this);this.textContent=value; }
  }
  class HTMLTemplateElement extends HTMLElement {
    constructor(){throw new TypeError('Illegal constructor');}
    get content(){const content=templates.get(this);if(!content)throw new TypeError('Illegal HTMLTemplateElement invocation');return content;}
  }
  Object.defineProperty(HTMLTemplateElement.prototype,Symbol.toStringTag,{value:'HTMLTemplateElement',configurable:true});
  // Geometry: after every layout the worker hands over where each element is, in cells (see
  // `placed`). Until then, and with the older layout, an element is as large as its style says
  // and lies at the top of the page.
  const rectState=new PrivateWeakMap();
  const rectNumber=value=>{const number=Number(value);return Number.isFinite(number)?number:0;};
  const rectValues=rect=>{const state=rectState.get(rect);if(!state)throw new TypeError('Illegal DOMRect invocation');return state;};
  class DOMRectReadOnly {
    constructor(x=0,y=0,width=0,height=0){rectState.set(this,{x:rectNumber(x),y:rectNumber(y),width:rectNumber(width),height:rectNumber(height)});}
    static fromRect(init={}){return new this(init?.x,init?.y,init?.width,init?.height);}
    get x(){return rectValues(this).x;}
    get y(){return rectValues(this).y;}
    get width(){return rectValues(this).width;}
    get height(){return rectValues(this).height;}
    get top(){const rect=rectValues(this);return Math.min(rect.y,rect.y+rect.height);}
    get left(){const rect=rectValues(this);return Math.min(rect.x,rect.x+rect.width);}
    get right(){const rect=rectValues(this);return Math.max(rect.x,rect.x+rect.width);}
    get bottom(){const rect=rectValues(this);return Math.max(rect.y,rect.y+rect.height);}
    toJSON(){return {x:this.x,y:this.y,width:this.width,height:this.height,top:this.top,right:this.right,bottom:this.bottom,left:this.left};}
  }
  class DOMRect extends DOMRectReadOnly {
    get x(){return rectValues(this).x;}set x(value){rectValues(this).x=rectNumber(value);}
    get y(){return rectValues(this).y;}set y(value){rectValues(this).y=rectNumber(value);}
    get width(){return rectValues(this).width;}set width(value){rectValues(this).width=rectNumber(value);}
    get height(){return rectValues(this).height;}set height(value){rectValues(this).height=rectNumber(value);}
  }
  for(const Type of [DOMRectReadOnly,DOMRect])defineProperty(Type.prototype,Symbol.toStringTag,{value:Type.name,configurable:true});
  const methodOf=(target,name,value)=>defineProperty(target,name,{value,writable:true,configurable:true});
  // Five numbers an element, sorted by the first: its number, column, row, columns and rows.
  const CELL=10,ROW=16;
  let places=null,placedAt=-1,scrolledTo=0,moves=0,movesSince=0,reading=false;
  function placeEntry(id){
    let low=0,high=places.length/5-1;
    while(low<=high){
      const middle=(low+high)>>1,found=places[middle*5];
      if(found===id)return middle*5;
      if(found<id)low=middle+1;else high=middle-1;
    }
    return -1;
  }
  const edge=(node,name)=>parseFloat(computedStyles.getComputedStyle(node).getPropertyValue(name))||0;
  // Where an element is on the page, in pixels.
  function box(node,depth=0){
    const css=computedStyles.measure(node);
    if(!places || css.omitted)return {x:0,y:0,width:css.width,height:css.height,omitted:css.omitted};
    const at=placeEntry(ids.get(node));
    if(at>=0){
      let width=places[at+3]*CELL,height=places[at+4]*ROW;
      // What the page changed since it was laid out counts at once, and a size in pixels is not
      // rounded to whole cells.
      const changed=placedAt!==treeVersion+styleVersion;
      if(css.width>0 && (changed || Math.abs(css.width-width)<CELL))width=css.width;
      if(css.height>0 && (changed || Math.abs(css.height-height)<ROW))height=css.height;
      return {x:places[at+1]*CELL,y:places[at+2]*ROW,width,height,omitted:false};
    }
    const inside=depth<4?childrenOf(node).filter(child=>child.nodeType===1).slice(0,64):[];
    let left=Infinity,top=Infinity,right=-Infinity,bottom=-Infinity;
    for(const child of inside){
      if(placeEntry(ids.get(child))<0 && !childrenOf(child).length)continue;
      const part=box(child,depth+1);
      if(part.omitted || !(part.width || part.height))continue;
      left=Math.min(left,part.x);top=Math.min(top,part.y);right=Math.max(right,part.x+part.width);bottom=Math.max(bottom,part.y+part.height);
    }
    if(left<=right)return {x:left,y:top,width:right-left,height:bottom-top,omitted:false};
    // An empty box: as wide as what holds it, after what stands before it.
    const parent=parentOf(node);
    if(!depth && parent && elementNames.has(parent)){
      const around=placeEntry(ids.get(parent));
      if(around>=0){
        const inline=computedStyles.getComputedStyle(node).getPropertyValue('display').startsWith('inline');
        const siblings=childrenOf(parent);let y=places[around+2]*ROW;
        for(let i=apply(arrayIndexOf,siblings,[node])-1,steps=0;i>=0 && steps<64;i--,steps++){
          const before=siblings[i].nodeType===1?placeEntry(ids.get(siblings[i])):-1;
          if(before>=0){y=(places[before+2]+places[before+4])*ROW;break;}
        }
        return {x:places[around+1]*CELL,y,width:css.width||(inline?0:places[around+3]*CELL),height:css.height,omitted:false};
      }
    }
    return {x:0,y:0,width:css.width,height:css.height,omitted:false,lost:true};
  }
  function measuredRect(node){
    elementName(node);
    const {x,y,width,height}=box(node);
    return new DOMRect(x,places?y-scrolledTo*ROW:0,width,height);
  }
  // Where an element is seen from the screen's corner.
  function view(node){
    const own=box(node);
    return places && !own.omitted && !own.lost?{...own,y:own.y-scrolledTo*ROW}:own;
  }
  // Whether an element is within two screens of what the reader sees; null when unknown.
  function near(node){
    if(!places)return null;
    const own=box(node);
    if(own.omitted || own.lost)return null;
    const screen=media.height(),top=own.y-scrolledTo*ROW;
    return top<screen*3 && top+own.height>-screen*2;
  }
  function rowOf(node){
    const own=places?box(node):null;
    return own && !own.omitted && !own.lost?own.y:null;
  }
  // Whether an element is at least half a screen further down than it was.
  function pushed(node,was){
    const now=rowOf(node);
    return now!==null && was!==null && now-was>=media.height()/2;
  }
  // The room inside an element: without its borders, and its padding when asked for content.
  function room(node,content){
    const {width,height,omitted}=box(node);
    if(!places || omitted)return {width,height,omitted};
    const across=name=>edge(node,'border-'+name+'-width')+(content?edge(node,'padding-'+name):0);
    return {width:Math.max(0,width-across('left')-across('right')),height:Math.max(0,height-across('top')-across('bottom')),omitted};
  }
  function offsetParentOf(node){
    if(!places || box(node).omitted || node===documentBody() || node===document.documentElement)return null;
    if(computedStyles.getComputedStyle(node).getPropertyValue('position')==='fixed')return null;
    const body=documentBody();
    for(let at=parentOf(node);at && elementNames.has(at);at=parentOf(at)){
      if(at===body)return at;
      if(computedStyles.getComputedStyle(at).getPropertyValue('position')!=='static' || at.tag==='td' || at.tag==='th' || at.tag==='table')return at;
    }
    return null;
  }
  const documentBody=()=>document.body;
  function measureNamed(node,name){
    const own=box(node),root=node===document.documentElement;
    switch(name){
      case 'offsetWidth':return own.width;case 'offsetHeight':return own.height;
      case 'clientWidth':return root?media.width():room(node).width;
      case 'clientHeight':return root?media.height():room(node).height;
      case 'scrollWidth':{
        let right=own.x+room(node).width;
        if(places && !own.omitted)for(const child of childrenOf(node).slice(0,256)){
          const at=child.nodeType===1?placeEntry(ids.get(child)):-1;
          if(at>=0)right=Math.max(right,(places[at+1]+places[at+3])*CELL);
        }
        return right-own.x;
      }
      case 'scrollHeight':return root?Math.max(own.height,media.height()):room(node).height;
      case 'offsetTop':case 'offsetLeft':{
        const parent=offsetParentOf(node);if(!parent)return places?(name==='offsetTop'?own.y:own.x):0;
        if(parent===documentBody())return name==='offsetTop'?own.y:own.x;
        const from=box(parent);return name==='offsetTop'?own.y-from.y:own.x-from.x;
      }
    }
    return 0;
  }
  methodOf(Element.prototype,'getBoundingClientRect',function getBoundingClientRect(){return measuredRect(this);});
  // The one pointer there is: the reader's press on an action, from its start to its click.
  const POINTER=1;
  let pointer=null;
  function pointerNamed(id){
    if(!pointer || !pointer.down || id!==POINTER)throw new DOMException('No active pointer with this id','NotFoundError');
    return pointer;
  }
  methodOf(Element.prototype,'setPointerCapture',function setPointerCapture(pointerId){elementName(this);pointerNamed(+pointerId).captured=this;});
  methodOf(Element.prototype,'releasePointerCapture',function releasePointerCapture(pointerId){
    elementName(this);const held=pointerNamed(+pointerId);
    if(held.captured===this)held.captured=null;
  });
  methodOf(Element.prototype,'hasPointerCapture',function hasPointerCapture(pointerId){elementName(this);return !!pointer && pointer.down && +pointerId===POINTER && pointer.captured===this;});
  function pointerEvent(node,type,pressed){
    const at=view(node),clientX=at.x+at.width/2,clientY=at.y+at.height/2;
    const init={bubbles:true,cancelable:true,composed:true,view:globalThis,detail:type==='pointerdown' || type==='pointerup'?0:1,
      clientX,clientY,screenX:clientX,screenY:clientY,button:0,buttons:pressed?1:0};
    if(type==='mousedown' || type==='mouseup')return new MouseEvent(type,init);
    return new PointerEvent(type,assignObject(init,{pointerId:POINTER,pointerType:'mouse',isPrimary:true,pressure:pressed?0.5:0}));
  }
  // One step of a press before its click. What a page does with it shows by the next one.
  // Closes what is open, as a reader expects: the page is asked first, then its last panel or
  // modal dialog goes.
  function pressEscape(){
    xhr.activate();lastUse=now;moves=0;
    const target=()=>focusedElement ?? document.body ?? document.documentElement;
    const init={key:'Escape',code:'Escape',keyCode:27,bubbles:true,cancelable:true,composed:true,view:globalThis};
    const node=target();if(!node)return false;
    const allowed=events.dispatchTrusted(node,new events.KeyboardEvent('keydown',init));
    if(allowed && !popovers.escape()){
      const modal=collectElements(document,child=>isHTML(child,'dialog') && htmlElements.isModal(child)).pop();
      if(modal)htmlElements.escapeDialog(modal);
    }
    const after=target();
    if(after)events.dispatchTrusted(after,new events.KeyboardEvent('keyup',init));
    return !allowed;
  }
  function pressStep(node,type){
    if(type==='pointerdown')pointer={node,down:true,captured:null,quiet:false,kept:false};
    const held=pointer;
    if(!held || held.node!==node || held.quiet && (type==='mousedown' || type==='mouseup'))return;
    const down=type==='pointerdown' || type==='mousedown';
    const allowed=events.dispatchTrusted(down?node:held.captured??node,pointerEvent(node,type,down));
    if(type==='pointerdown')held.quiet=!allowed;
    if(type==='mousedown'){
      held.kept=!allowed;
      if(allowed && focusable(node))changeFocus(node);
    }
    if(type==='pointerup'){held.down=false;held.captured=null;}
  }
  methodOf(Element.prototype,'getClientRects',function getClientRects(){
    const rect=measuredRect(this);
    return rect.width || rect.height?[rect]:[];
  });
  for(const name of ['scrollIntoView','scrollTo','scroll','scrollBy'])methodOf(Element.prototype,name,function(){elementName(this);});
  const animations=animationsFactory(DOMException,events);
  methodOf(Element.prototype,'animate',function(keyframes,options){elementName(this);return animations.animate(this,keyframes,options);});
  methodOf(Element.prototype,'getAnimations',function(){elementName(this);return [];});
  Object.assign(globalThis,{Animation:animations.Animation,KeyframeEffect:animations.KeyframeEffect});
  function dimensions(proto,keys){
    for(const name of keys)defineProperty(proto,name,{enumerable:true,configurable:true,get(){
      elementName(this);
      if(places)return Math.round(measureNamed(this,name));
      const dimension=name.endsWith('Width')?'width':name.endsWith('Height')?'height':null;
      return dimension?Math.round(computedStyles.measure(this)[dimension]):0;
    }});
  }
  dimensions(Element.prototype,['clientTop','clientLeft','clientWidth','clientHeight','scrollWidth','scrollHeight']);
  for(const name of ['scrollTop','scrollLeft'])defineProperty(Element.prototype,name,{get(){elementName(this);return 0;},set(value){elementName(this);},enumerable:true,configurable:true});
  dimensions(HTMLElement.prototype,['offsetTop','offsetLeft','offsetWidth','offsetHeight']);
  defineProperty(HTMLElement.prototype,'offsetParent',{get(){elementName(this);return offsetParentOf(this);},enumerable:true,configurable:true});
  globalThis.DOMRectReadOnly=DOMRectReadOnly;globalThis.DOMRect=DOMRect;
  for(const name of ['scrollX','scrollY','pageXOffset','pageYOffset'])defineProperty(globalThis,name,{get:name.endsWith('X')||name==='pageXOffset'?()=>0:()=>scrolledTo*ROW,enumerable:true,configurable:true});
  for(const name of ['scrollTo','scroll','scrollBy'])methodOf(globalThis,name,function(){});
  const elementGetAttribute=Element.prototype.getAttribute,elementSetAttribute=Element.prototype.setAttribute,elementRemoveAttribute=Element.prototype.removeAttribute;
  const attributeLists=new PrivateWeakMap(), attributeListOwners=new PrivateWeakMap();
  const attributeRecords=new PrivateWeakMap(), attachedAttributes=new PrivateWeakMap();
  const attributeKeyToken={};
  function ownerOfAttributes(list){
    const owner=attributeListOwners.get(list);
    if(!owner)throw new TypeError('Illegal NamedNodeMap invocation');
    return owner;
  }
  function attributeRecord(attr){
    const record=attributeRecords.get(attr);
    if(!record)throw new TypeError('Illegal Attr invocation');
    return record;
  }
  function listedAttribute(owner,name){
    if(!ownProperty(owner.attrs,name))return null;
    let entries=attachedAttributes.get(owner);
    if(!entries){entries=new PrivateMap();attachedAttributes.set(owner,entries);}
    let attr=entries.get(name);
    if(!attr){
      const namespace=attributeNamespaces.get(owner)?.[name];
      attr=new Attr(attributeKeyToken);
      attributeRecords.set(attr,{owner,name,
        namespace:namespace?.[0]??null,local:namespace?.[1]??name,value:''});
      entries.set(name,attr);
    }
    return attr;
  }
  function detachListedAttribute(owner,name,value){
    const entries=attachedAttributes.get(owner), attr=entries?.get(name);
    if(!attr)return;
    entries.delete(name);
    const record=attributeRecord(attr);
    record.owner=null;record.value=value;
  }
  class Attr extends Node {
    constructor(key){
      if(key!==attributeKeyToken)throw new TypeError('Illegal constructor');
      const attr=createObject(Attr.prototype);events.register(attr);return attr;
    }
    // What a node says about its place and contents: an attribute stands beside the tree.
    get textContent(){return this.value;}
    set textContent(value){this.value=value??'';}
    get ownerDocument(){const {owner}=attributeRecord(this);return owner===null?document:nodeDocument(owner);}
    get baseURI(){return baseAddress(this.ownerDocument);}
    get isConnected(){attributeRecord(this);return false;}
    get parentNode(){attributeRecord(this);return null;}
    get parentElement(){return this.parentNode;}
    get firstChild(){return this.parentNode;}
    get lastChild(){return this.parentNode;}
    get previousSibling(){return this.parentNode;}
    get nextSibling(){return this.parentNode;}
    get childNodes(){attributeRecord(this);return lists.keep(this,'childNodes',lists.NodeList,()=>[]);}
    hasChildNodes(){attributeRecord(this);return false;}
    getRootNode(){attributeRecord(this);return this;}
    contains(other){attributeRecord(this);return other===this;}
    cloneNode(){
      const {name,local,namespace}=attributeRecord(this),copy=new Attr(attributeKeyToken);
      attributeRecords.set(copy,{owner:null,name,local,namespace,value:this.value});return copy;
    }
    get name(){return attributeRecord(this).name;}
    get localName(){return attributeRecord(this).local;}
    get namespaceURI(){return attributeRecord(this).namespace;}
    get prefix(){
      const {name,namespace}=attributeRecord(this),colon=name.indexOf(':');
      return namespace===null || colon<0 ? null : name.slice(0,colon);
    }
    get ownerElement(){return attributeRecord(this).owner;}
    get value(){
      const {owner,name,value}=attributeRecord(this);
      return owner===null ? value : owner.attrs[name];
    }
    set value(input){
      const record=attributeRecord(this), value=domString(input);
      if(record.owner===null)record.value=value;
      else {
        const {owner,name}=record, oldValue=owner.attrs[name];
        owner.attrs[name]=value;
        attributeChanged(owner,name,oldValue);
      }
    }
    get nodeType(){attributeRecord(this);return 2;}
    get nodeName(){return attributeRecord(this).name;}
    get nodeValue(){return this.value;}
    set nodeValue(value){this.value=value??'';}
  }
  function namedAttribute(owner,name){
    if(elementName(owner).namespaceURI===HTML_NS && documents.get(nodeDocument(owner))?.html)
      name=selectors.lower(name);
    return listedAttribute(owner,name);
  }
  // Attribute nodes: one that is given to an element becomes the element's own.
  function attachAttribute(owner,attr){
    elementName(owner);
    const record=attributeRecord(attr);
    if(record.owner===owner)return attr;
    if(record.owner!==null)fail('InUseAttributeError');
    const previous=listedAttribute(owner,record.name),old=previous?owner.attrs[record.name]:null;
    if(previous)detachListedAttribute(owner,record.name,old);
    owner.attrs[record.name]=record.value;record.owner=owner;
    let entries=attachedAttributes.get(owner);
    if(!entries){entries=new PrivateMap();attachedAttributes.set(owner,entries);}
    entries.set(record.name,attr);
    attributeChanged(owner,record.name,old);
    return previous;
  }
  function makeAttribute(name,namespace=null,local=name){
    if(!/^[A-Za-z_:][A-Za-z0-9_.:-]*$/.test(name))fail('InvalidCharacterError');
    const attr=new Attr(attributeKeyToken);
    attributeRecords.set(attr,{owner:null,name,namespace,local,value:''});
    return attr;
  }
  methodOf(Element.prototype,'getAttributeNode',function getAttributeNode(name){return namedAttribute(this,domString(name));});
  methodOf(Element.prototype,'getAttributeNodeNS',function getAttributeNodeNS(namespace,local){return listAttributes(this).getNamedItemNS(namespace,local);});
  for(const name of ['setAttributeNode','setAttributeNodeNS'])methodOf(Element.prototype,name,function(attr){return attachAttribute(this,attr);});
  methodOf(Element.prototype,'removeAttributeNode',function removeAttributeNode(attr){
    const record=attributeRecord(attr);
    if(record.owner!==this)fail('NotFoundError');
    apply(elementRemoveAttribute,this,[record.name]);
    return attr;
  });
  class NamedNodeMap {
    constructor(key){if(key!==attributeKeyToken)throw new TypeError('Illegal constructor');}
    get length(){return attributeNames(ownerOfAttributes(this).attrs).length;}
    item(index){
      const owner=ownerOfAttributes(this);
      if(!arguments.length)throw new TypeError('Attribute index required');
      const name=attributeNames(owner.attrs)[+index>>>0];
      return name===undefined ? null : listedAttribute(owner,name);
    }
    getNamedItem(name){
      const owner=ownerOfAttributes(this);
      if(!arguments.length)throw new TypeError('Attribute name required');
      return namedAttribute(owner,domString(name));
    }
    getNamedItemNS(namespace,local){
      const owner=ownerOfAttributes(this);
      if(arguments.length<2)throw new TypeError('Attribute namespace and local name required');
      const key=attributeKey(owner,normalizeAttributeNamespace(namespace),domString(local));
      return key===null ? null : listedAttribute(owner,key);
    }
    setNamedItem(attr){return attachAttribute(ownerOfAttributes(this),attr);}
    removeNamedItem(name){
      const owner=ownerOfAttributes(this),attr=namedAttribute(owner,domString(name));
      if(!attr)fail('NotFoundError');
      apply(elementRemoveAttribute,owner,[attr.name]);
      return attr;
    }
    [Symbol.iterator](){
      const owner=ownerOfAttributes(this);
      return (function*(){
        for(const name of attributeNames(owner.attrs)){
          const attr=listedAttribute(owner,name);
          if(attr)yield attr;
        }
      })();
    }
  }
  defineProperty(Attr.prototype,Symbol.toStringTag,{value:'Attr',configurable:true});
  defineProperty(NamedNodeMap.prototype,Symbol.toStringTag,{value:'NamedNodeMap',configurable:true});
  function listAttributes(owner){
    let list=attributeLists.get(owner);
    if(!list){
      list=new Proxy(new NamedNodeMap(attributeKeyToken),{
        get(target,key,receiver){
          if(typeof key==='string'){
            if(/^(?:0|[1-9]\d*)$/.test(key)){
              const name=attributeNames(owner.attrs)[key];
              return name===undefined ? undefined : listedAttribute(owner,name);
            }
            if(!Reflect.has(target,key))return listedAttribute(owner,key)??undefined;
          }
          return Reflect.get(target,key,receiver);
        },
      });
      attributeListOwners.set(list,owner);attributeLists.set(owner,list);
    }
    return list;
  }
  globalThis.Attr=Attr;
  globalThis.NamedNodeMap=NamedNodeMap;
  const tokenLists=new PrivateWeakMap(), tokenOwners=new PrivateWeakMap(), tokenListKey={};
  function tokenOwner(list){
    const owner=tokenOwners.get(list);
    if(!owner)throw new TypeError('Illegal DOMTokenList invocation');
    return owner;
  }
  const tokenNames=new PrivateWeakMap();
  const tokenText=list=>apply(elementGetAttribute,tokenOwner(list),[tokenNames.get(list)??'class']);
  function readTokens(list){return [...new Set(selectors.words(tokenText(list)??''))];}
  function validateToken(token){
    if(!token)fail('SyntaxError');
    if(/[\t\n\f\r ]/.test(token))fail('InvalidCharacterError');
    return token;
  }
  function writeTokens(list,tokens){apply(elementSetAttribute,tokenOwner(list),[tokenNames.get(list)??'class',tokens.join(' ')]);}
  class DOMTokenList {
    constructor(key){if(key!==tokenListKey)throw new TypeError('Illegal constructor');}
    get length(){return readTokens(this).length;}
    get value(){return tokenText(this)??'';}
    set value(value){apply(elementSetAttribute,tokenOwner(this),[tokenNames.get(this)??'class',value]);}
    item(index){return readTokens(this)[+index>>>0]??null;}
    contains(token){if(!arguments.length)throw new TypeError('Token required');return readTokens(this).includes(domString(token));}
    add(...values){
      const names=values.map(domString).map(validateToken), tokens=readTokens(this);
      for(const name of names)if(!tokens.includes(name))tokens.push(name);
      if(names.length || this.value!=='')writeTokens(this,tokens);
    }
    remove(...values){
      const names=values.map(domString).map(validateToken), tokens=readTokens(this);
      if(tokenText(this)!==null)
        writeTokens(this,tokens.filter(token=>!names.includes(token)));
    }
    toggle(value,force){
      if(!arguments.length)throw new TypeError('Token required');
      const name=validateToken(domString(value)), tokens=readTokens(this), index=tokens.indexOf(name);
      const present=index>=0, desired=arguments.length===1 ? !present : !!force;
      if(desired!==present){
        if(desired)tokens.push(name);else tokens.splice(index,1);
        writeTokens(this,tokens);
      }
      return desired;
    }
    replace(oldValue,newValue){
      if(arguments.length<2)throw new TypeError('Two tokens required');
      const from=domString(oldValue), to=domString(newValue);
      validateToken(from);validateToken(to);
      const tokens=readTokens(this), first=tokens.indexOf(from);
      if(first<0)return false;
      const second=tokens.indexOf(to);
      if(second<0)tokens[first]=to;
      else if(first<second){tokens[first]=to;tokens.splice(second,1);}
      else if(first>second)tokens.splice(first,1);
      writeTokens(this,tokens);
      return true;
    }
    supports(value){
      tokenOwner(this);value=selectors.lower(domString(value));
      // What a frame may be allowed. None of it is granted here: a frame opens as a page of its own.
      if(tokenNames.get(this)==='sandbox')return ['allow-forms','allow-popups','allow-same-origin','allow-scripts','allow-top-navigation'].includes(value);
      if(tokenNames.get(this)!=='rel')throw new TypeError('No supported tokens defined');
      return ['stylesheet','modulepreload','noopener','noreferrer','opener','icon'].includes(value);
    }
    forEach(callback,thisArg){
      tokenOwner(this);
      if(typeof callback!=='function')throw new TypeError('Expected a callback');
      for(const [index,value] of iterateTokens(this,'entries'))apply(callback,thisArg,[value,index,this]);
    }
    entries(){tokenOwner(this);return iterateTokens(this,'entries');}
    keys(){tokenOwner(this);return iterateTokens(this,'keys');}
    values(){tokenOwner(this);return iterateTokens(this,'values');}
    toString(){return tokenText(this)??'';}
  }
  function* iterateTokens(list,kind){
    const owner=tokenOwner(list);
    let index=0, raw, tokens;
    for(;;){
      const current=apply(elementGetAttribute,owner,[tokenNames.get(list)??'class'])??'';
      if(current!==raw){raw=current;tokens=[...new Set(selectors.words(raw))];}
      if(index>=tokens.length)return;
      yield kind==='entries'?[index,tokens[index]]:kind==='keys'?index:tokens[index];
      index++;
    }
  }
  defineProperty(DOMTokenList.prototype,Symbol.iterator,{value:DOMTokenList.prototype.values,writable:true,configurable:true});
  defineProperty(DOMTokenList.prototype,Symbol.toStringTag,{value:'DOMTokenList',configurable:true});
  const otherTokens=new PrivateWeakMap();
  function tokensOf(node,name){
    let lists=otherTokens.get(node);
    if(!lists){lists=new PrivateMap();otherTokens.set(node,lists);}
    let list=lists.get(name);
    if(!list){
      list=new DOMTokenList(tokenListKey);
      tokenOwners.set(list,node);tokenNames.set(list,name);lists.set(name,list);
    }
    return list;
  }
  function classTokens(node){
    let list=tokenLists.get(node);
    if(!list){
      list=new Proxy(new DOMTokenList(tokenListKey),{
        get(target,key,receiver){
          if(typeof key==='string' && /^(?:0|[1-9]\d*)$/.test(key))return readTokens(receiver)[key];
          return Reflect.get(target,key,receiver);
        },
      });
      tokenOwners.set(list,node);tokenLists.set(node,list);
    }
    return list;
  }
  globalThis.DOMTokenList=DOMTokenList;
  const datasets=new PrivateWeakMap();
  class DOMStringMap {constructor(){throw new TypeError('Illegal constructor');}}
  defineProperty(DOMStringMap.prototype,Symbol.toStringTag,{value:'DOMStringMap',configurable:true});
  const dataKey=name=>name.slice(5).replace(/-([a-z])/g,(_,letter)=>letter.toUpperCase());
  const dataAttribute=name=>'data-'+name.replace(/[A-Z]/g,letter=>'-'+letter.toLowerCase());
  function datasetFor(element){
    elementName(element);
    let dataset=datasets.get(element);
    if(dataset)return dataset;
    const names=()=>attributeNames(element.attrs).filter(name=>name.startsWith('data-') && !/[A-Z]/.test(name.slice(5))).map(dataKey);
    const entry=key=>typeof key==='string' && !/-[a-z]/.test(key) && ownProperty(element.attrs,dataAttribute(key))
      ? {value:element.attrs[dataAttribute(key)],writable:true,enumerable:true,configurable:true}:undefined;
    const set=(key,value)=>{
      if(typeof key!=='string')return false;
      if(/-[a-z]/.test(key))fail('SyntaxError');
      const attribute=dataAttribute(key);
      if(!/^[A-Za-z_:][A-Za-z0-9_.:-]*$/.test(attribute))fail('InvalidCharacterError');
      apply(elementSetAttribute,element,[attribute,domString(value)]);
      return true;
    };
    dataset=new Proxy(createObject(DOMStringMap.prototype),{
      get(target,key,receiver){return entry(key)?.value ?? Reflect.get(target,key,receiver);},
      set(_target,key,value){return set(key,value);},
      has(target,key){return !!entry(key) || Reflect.has(target,key);},
      ownKeys(){return names();},
      getOwnPropertyDescriptor(_target,key){return entry(key);},
      defineProperty(_target,key,descriptor){return descriptor.configurable===true && ownProperty(descriptor,'value') && set(key,descriptor.value);},
      deleteProperty(_target,key){if(entry(key))apply(elementRemoveAttribute,element,[dataAttribute(key)]);return true;},
      preventExtensions(){return false;},
    });
    datasets.set(element,dataset);
    return dataset;
  }
  const htmlElements=htmlElementFactory(HTMLElement,HTMLTemplateElement,{
    name:elementName,domString,fail,selections:new PrivateWeakMap(),
    resolveURL:(node,value,useDocumentURL)=>resolveReflectedURL(node,value,useDocumentURL),
    readLinkPart:(node,part)=>readLinkPart(node,part),
    loadMedia:node=>loadMedia(node),mediaState:(node,property)=>readMediaState(node,property),
    volumeChanged:node=>scheduling.queueMicrotask(()=>events.dispatchTrusted(node,new Event('volumechange'))),
    frameWindow:node=>frameWindow(node),
    connected:node=>rootOf(node,true)===document,
    focusInside,
    focusAgain:node=>{if(focusable(node))changeFocus(node);},
    dialogCancel:node=>events.dispatchTrusted(node,new Event('cancel',{cancelable:true})),
    dialogClosed:node=>scheduling.queueMicrotask(()=>events.dispatchTrusted(node,new Event('close'))),
    writeLinkPart:(node,part,value)=>writeLinkPart(node,part,value),
    get:(node,name)=>apply(elementGetAttribute,node,[name]),
    set:(node,name,value)=>apply(elementSetAttribute,node,[name,value]),
    remove:(node,name)=>apply(elementRemoveAttribute,node,[name]),
    textGet:Object.getOwnPropertyDescriptor(Node.prototype,'textContent').get,
    textSet:Object.getOwnPropertyDescriptor(Node.prototype,'textContent').set,
    children:childrenOf,type:node=>apply(nativeNodeType,node,[]),text:node=>textValues.get(node),
  });
  const styleSheets=styleSheetFactory(DOMException,{
    text:node=>apply(nativeTextContent,node,[]),string:domString,changed:()=>{styleVersion++;restyleAll();},
    connected:node=>rootOf(node,true)===document,
  });
  globalThis.CSSStyleSheet=styleSheets.CSSStyleSheet;globalThis.CSSRule=styleSheets.CSSRule;
  defineProperty(htmlElements.classes.HTMLStyleElement.prototype,'sheet',{get(){nodeCheck(this);return styleSheets.sheet(this);},enumerable:true,configurable:true});
  const canvas=canvasFactory(DOMException,htmlElements.classes.HTMLCanvasElement,{
    name:elementName,namespace:HTML_NS,string:domString,create:createObject,
    get:(node,name)=>apply(elementGetAttribute,node,[name]),
    set:(node,name,value)=>apply(elementSetAttribute,node,[name,value]),
  },assignObject(createObject(null),canvasColors));
  const setNodePrototype=Object.setPrototypeOf;
  const ImageElement=htmlElements.classes.HTMLImageElement;
  const imageDimensions=['width','height'];
  for(const dimension of imageDimensions)defineProperty(ImageElement.prototype,dimension,{
    enumerable:true,configurable:true,
    get(){
      checkImage(this);
      const value=apply(elementGetAttribute,this,[dimension]);
      const digits=value?.match(/^[\t\n\f\r ]*\+?([0-9]+)/)?.[1];
      const size=digits===undefined?0:+digits;
      return size<=2147483647?size:0;
    },
    set(value){
      checkImage(this);
      apply(elementSetAttribute,this,[dimension,(+value>>>0)+'']);
    },
  });
  // How pictures fared: the source each one had when its file arrived, and the size of that.
  const pictures=new PrivateWeakMap();
  const pictureKey=node=>(node.attrs.src??'')+'\n'+(node.attrs.srcset??'');
  function pictureState(node){
    const state=pictures.get(node);
    return state && state.key===pictureKey(node)?state:null;
  }
  function checkImage(node){
    const name=elementNames.get(node);
    if(name?.namespaceURI!==HTML_NS || name.localName!=='img')throw new TypeError('Illegal HTMLImageElement invocation');
  }
  function Image(){
    if(!new.target)throw new TypeError('Image requires new');
    const attrs=createObject(null);
    for(let i=0;i<imageDimensions.length && i<arguments.length;i++){
      if(arguments[i]!==undefined)attrs[imageDimensions[i]]=(+arguments[i]>>>0)+'';
    }
    const node=allocateNode(ImageElement,{tag:'img',attrs},document);
    if(new.target!==Image){
      const prototype=new.target.prototype;
      if(prototype!==null && (typeof prototype==='object' || typeof prototype==='function'))setNodePrototype(node,prototype);
    }
    return node;
  }
  defineProperty(Image,'prototype',{value:ImageElement.prototype,writable:false});
  const AudioElement=htmlElements.classes.HTMLAudioElement;
  function Audio(src){
    if(!new.target)throw new TypeError('Audio requires new');
    const attrs=createObject(null);
    attrs.preload='auto';
    if(src!==undefined)attrs.src=domString(src);
    const node=allocateNode(AudioElement,{tag:'audio',attrs},document);
    if(new.target!==Audio){
      const prototype=new.target.prototype;
      if(prototype!==null && (typeof prototype==='object' || typeof prototype==='function'))setNodePrototype(node,prototype);
    }
    return node;
  }
  defineProperty(Audio,'prototype',{value:AudioElement.prototype,writable:false});
  function templateDocument(owner){
    const state=documentData(owner);if(state.templateOwner)return owner;
    if(!state.templateDocument)state.templateDocument=createDocument({html:state.html,templateOwner:true});
    return state.templateDocument;
  }
  class SVGElement extends Element {constructor(){throw new TypeError('Illegal constructor');}}
  const svgElements=globalThis.__metisSVGFactory(SVGElement,Element,{
    WeakMap:PrivateWeakMap,parent:parentOf,name:elementName,element:node=>elementNames.get(node),
  });
  globalThis.SVGAnimatedString=svgElements.SVGAnimatedString;
  for(const name of Object.keys(svgElements.types))
    Object.defineProperty(globalThis,name,{value:svgElements.types[name],writable:true,configurable:true});
  delete globalThis.__metisSVGFactory;
  class MathMLElement extends Element {constructor(){throw new TypeError('Illegal constructor');}}
  const focusableControls=new Set(['button','input','select','textarea','summary']);
  function focusable(node){
    const {namespaceURI,localName}=elementName(node),attrs=node.attrs;
    const html=namespaceURI===HTML_NS, control=html && focusableControls.has(localName);
    if(control && (ownProperty(attrs,'disabled') || localName==='input' && selectors.lower(attrs.type??'')==='hidden'))return false;
    const explicit=/^[\t\n\f\r ]*[+-]?\d/.test(attrs.tabindex??'');
    const link=(html && (localName==='a'||localName==='area') ||
                namespaceURI==='http://www.w3.org/2000/svg' && localName==='a') && ownProperty(attrs,'href');
    const editable=html && ['','true','plaintext-only'].includes(selectors.lower(attrs.contenteditable??'false'));
    if(!explicit && !control && !link && !editable)return false;
    for(let current=node;current;current=composedParent(current)){
      if(current===document)return true;
      if(elementNames.has(current) && (ownProperty(current.attrs,'hidden') || ownProperty(current.attrs,'inert')))return false;
    }
    return false;
  }
  function clearDetachedFocus(removed,childrenOnly=false){
    for(let current=focusedElement;current;current=composedParent(current)){
      // Replacing a host's light children leaves its shadow root attached.
      if(childrenOnly && shadowHosts.get(current)===removed)return;
      if(current===removed){focusedElement=null;focusGeneration++;restyleAll();return;}
    }
  }
  function changeFocus(next){
    if(focusedElement===next)return;
    const previous=focusedElement, generation=++focusGeneration;
    focusedElement=null;restyleAll();
    const emit=(node,type,relatedTarget,bubbles)=>events.dispatchTrusted(node,
      new events.FocusEvent(type,{view:globalThis,relatedTarget,bubbles,composed:true}));
    if(previous){
      emit(previous,'blur',next,false);
      if(focusGeneration!==generation)return;
      emit(previous,'focusout',next,true);
      if(focusGeneration!==generation)return;
    }
    if(next && focusable(next)){
      focusedElement=next;restyleAll();
      emit(next,'focus',previous,false);
      if(focusGeneration===generation)emit(next,'focusin',previous,true);
    }
  }
  // A host that delegates its focus passes it to the first control inside.
  function focusTarget(node,depth=0){
    const root=shadow.delegates(node);
    if(!root)return focusable(node)?node:null;
    if(depth>=32 || focusIn(root))return null;
    let first=null;
    for(const inner of collectElements(root,()=>true)){
      const target=focusTarget(inner,depth+1);
      if(!target)continue;
      if(ownProperty(inner.attrs,'autofocus'))return target;
      first??=target;
    }
    return first;
  }
  function checkFocusReceiver(node){
    if(![HTML_NS,'http://www.w3.org/2000/svg','http://www.w3.org/1998/Math/MathML'].includes(elementName(node).namespaceURI))
      throw new TypeError('Illegal focus invocation');
  }
  for(const Type of [HTMLElement,SVGElement,MathMLElement]){
    defineProperty(Type.prototype,'focus',{value:function focus(){checkFocusReceiver(this);const target=focusTarget(this);if(target)changeFocus(target);},configurable:true,writable:true});
    defineProperty(Type.prototype,'blur',{value:function blur(){checkFocusReceiver(this);if(focusedElement===this)changeFocus(null);},configurable:true,writable:true});
  }

  for(const Type of [HTMLElement,SVGElement])defineProperty(Type.prototype,'dataset',{
    get(){return datasetFor(this);},configurable:true,enumerable:true,
  });
  const characterData=characterDataFactory(Node,DOMException,{allocate:allocateNode,domString,document:()=>document,update:updateTextValue,split:ranges.textSplit});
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
      appendParsedChildren(result,data.children,owner);
      appendParsedChildren(content,data.template_content?.children,inert);
      return result;
    }
    const Type=namespace===HTML_NS?htmlElements.type(data.tag):namespace==='http://www.w3.org/2000/svg'?svgElements.type(data.tag):namespace==='http://www.w3.org/1998/Math/MathML'?MathMLElement:Element;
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
    const visit=node=>{for(const child of childrenOf(node)){if(child.nodeType===1 && child.id===id)return child;const found=visit(child);if(found)return found;}return null;};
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
    // A name the snapshot cannot carry (`_`, `a:b`) is still a valid DOM name: feature tests
    // create such elements and look at them. They stay detached; see validInsertion.
    return {tag:localName,namespace,prefix};
  }
  function cloneChildren(source,target,owner,depth){
    const destination=childrenOf(target);
    for(const child of childrenOf(source)){
      if(parentOf(child)!==source)throw new TypeError('Invalid source tree');
      const copy=clone(child,owner,true,depth+1);
      validInsertion(target,copy,null);
      // The new tree has never been exposed. Its nodes already have the
      // target owner and cannot have observers, live ranges or previous parents.
      apply(arrayPush,destination,[copy]);
      parents.set(copy,target);
    }
  }
  // DOM "equals": same type, same name/namespace/attributes (order independent) or data, and equal children in order.
  // Iterative with a bounded stack so deep trees cannot exhaust the native one.
  function equalNodes(first,second){
    nodeCheck(second);
    const pending=[first,second];
    let budget=100000;
    while(pending.length){
      const right=pending.pop(),left=pending.pop();
      if(--budget<0)return false;
      if(left===right)continue;
      const type=left.nodeType;
      if(type!==right.nodeType)return false;
      if(type===10){
        if(left.text!==right.text || (left.attrs.publicId||'')!==(right.attrs.publicId||'') || (left.attrs.systemId||'')!==(right.attrs.systemId||''))return false;
      }else if(type===1){
        const a=elementNames.get(left),b=elementNames.get(right);
        if(a.namespaceURI!==b.namespaceURI || a.prefix!==b.prefix || a.localName!==b.localName)return false;
        const names=attributeNames(left.attrs);
        if(names.length!==attributeNames(right.attrs).length)return false;
        const leftSpaces=attributeNamespaces.get(left),rightSpaces=attributeNamespaces.get(right);
        for(const name of names){
          if(!ownProperty(right.attrs,name) || right.attrs[name]!==left.attrs[name])return false;
          if((leftSpaces?.[name]?.[0]??null)!==(rightSpaces?.[name]?.[0]??null))return false;
        }
      }else if(type===7){
        if(left.target!==right.target || left.text!==right.text)return false;
      }else if(type===3 || type===4 || type===8){
        if(left.text!==right.text)return false;
      }
      const a=childrenOf(left),b=childrenOf(right);
      if(a.length!==b.length)return false;
      if(pending.length+2*a.length>200000)return false;
      for(let at=a.length-1;at>=0;at--){pending.push(a[at],b[at]);}
    }
    return true;
  }
  function cloneTree(node,owner,deep){
    if(shadowHosts.has(node))fail('NotSupportedError');
    const copy=clone(node,owner,deep);
    if(customs.active())reacting(customs.cloned,[copy]);
    return copy;
  }
  function clone(node,owner,deep,depth=0){
    if(depth>256)throw new RangeError('DOM clone depth limit');
    let copy;
    if(node.nodeType===9){
      const state=documentData(node);copy=createDocument({html:state.html,url:node.URL});owner=copy;
    }else{
      const name=elementNames.get(node);
      copy=makeNode({tag:node.tag,text:name?'':node.text,namespace:name?.namespaceURI ?? null,prefix:name?.prefix ?? null,attrs:node.attrs,attribute_namespaces:attributeNamespaces.get(node),skipHandlers:true},owner);
      const handlers=inlineHandlers.get(node);
      if(handlers)handlers.forEach((handler,name)=>{if(node.attrs[name]===handler.source){copy[name]=handler.callback;let copied=inlineHandlers.get(copy);if(!copied){copied=new PrivateMap();inlineHandlers.set(copy,copied);}copied.set(name,handler);}});
    }
    const inner=elementNames.has(node)?shadow.cloned(node,copy):null;
    if(inner)cloneChildren(shadowRoots.get(node),inner,owner,depth);
    if(deep){
      cloneChildren(node,copy,owner,depth);
      if(node.tag==='template'){
        const source=templates.get(node),target=templates.get(copy);
        if(source)cloneChildren(source,target,owners.get(target),depth);
      }
    }
    return copy;
  }
  function createDocument(state,Type=Document){
    const tree=state.tree||{tag:'#document'};
    const result=allocateNode(Type,assignObject({},tree,{children:[]}),null);
    const implementation=createObject(DOMImplementation.prototype);implementations.set(implementation,result);
    documents.set(result,{html:!!state.html,type:state.type,url:state.url||'about:blank',view:state.view||null,implementation,readyState:state.view?'loading':'complete',templateOwner:!!state.templateOwner,templateDocument:null});
    for(const child of tree.children || [])apply(insertNode,result,[makeNode(child,result),null]);
    return result;
  }
  function parentChildren(parent) {
    if(!elementNames.has(parent) && !documents.has(parent) && !(ids.has(parent) && apply(nativeNodeType,parent,[])===11))
      throw new TypeError('Expected Document, DocumentFragment or Element');
    return childrenOf(parent);
  }
  function firstElement(parent) {
    const children=parentChildren(parent);
    for(let i=0;i<children.length;i++)if(elementNames.has(children[i]))return children[i];
    return null;
  }
  function htmlDocumentChild(document, firstName, secondName) {
    const root=firstElement(document);
    const name=elementNames.get(root);
    if(name?.namespaceURI!==HTML_NS || name.localName!=='html')return null;
    const children=parentChildren(root);
    for(let i=0;i<children.length;i++){
      const child=children[i],name=elementNames.get(child);
      if(name?.namespaceURI===HTML_NS && (name.localName===firstName || name.localName===secondName))return child;
    }
    return null;
  }
  const parentNodeMembers={
    querySelectorAll(selector){
      parentChildren(this);
      if(!arguments.length)throw new TypeError('querySelectorAll requires a selector');
      const match=selectors.compile(selector)(documents.has(this)?firstElement(this):this);
      return lists.fixed(collectElements(this,match));
    },
    querySelector(selector){
      parentChildren(this);
      if(!arguments.length)throw new TypeError('querySelector requires a selector');
      const match=selectors.compile(selector)(documents.has(this)?firstElement(this):this);
      const visit=node=>{
        const children=childrenOf(node);
        for(let i=0;i<children.length;i++){
          const child=children[i];
          if(!elementNames.has(child))continue;
          if(match(child))return child;
          const found=visit(child);if(found)return found;
        }
        return null;
      };
      return visit(this);
    },
    get children(){
      parentChildren(this);
      return lists.keep(this,'children',lists.HTMLCollection,()=>childElements(this));
    },
    get childElementCount(){
      let count=0;
      const children=parentChildren(this);
      for(let i=0;i<children.length;i++)if(elementNames.has(children[i]))count++;
      return count;
    },
    get firstElementChild(){return firstElement(this);},
    get lastElementChild(){
      const children=parentChildren(this);
      for(let i=children.length-1;i>=0;i--)if(elementNames.has(children[i]))return children[i];
      return null;
    }
  };
  class Document extends Node {
    constructor(){return createDocument({},new.target);}
    get activeElement(){
      if(documentData(this).view===null)return null;
      return focusIn(this)??htmlDocumentChild(this,'body','frameset')??firstElement(this);
    }
    get documentElement(){documentData(this);return firstElement(this);}
    get doctype(){documentData(this);return childrenOf(this).find(node=>node.nodeType===10)||null;}
    get head(){documentData(this);return htmlDocumentChild(this,'head');}
    get body(){documentData(this);return htmlDocumentChild(this,'body','frameset');}
    get title(){documentData(this);return this.head?.querySelector('title')?.textContent.replace(/[\t\n\f\r ]+/g,' ').trim()||'';}
    set title(value){documentData(this);value=domString(value);const head=this.head;if(!head)return;let title=head.querySelector('title');if(!title){title=this.createElement('title');head.appendChild(title);}title.textContent=value;}
    get defaultView(){return documentData(this).view;}
    get readyState(){return documentData(this).readyState;}
    get visibilityState(){return documentData(this).view===null ? 'hidden' : 'visible';}
    get hidden(){return documentData(this).view===null;}
    // HTML documents expose every element through one stable live collection. Pages compare values with it, so it must never be undefined.
    get all(){const state=documentData(this);return state.html?(state.all??=makeAllCollection(this)):undefined;}
    get scripts(){const state=documentData(this);return state.html?documentList(this,'script'):undefined;}
    get images(){const state=documentData(this);return state.html?documentList(this,'img'):undefined;}
    get forms(){const state=documentData(this);return state.html?documentList(this,'form'):undefined;}
    get embeds(){const state=documentData(this);return state.html?documentList(this,'embed'):undefined;}
    get currentScript(){documentData(this);return this===document ? runningDynamicScript??initialScripts.get(scriptState.index)??null : null;}
    get implementation(){return documentData(this).implementation;}
    get URL(){return documentData(this).url;}
    get documentURI(){return this.URL;}
    get contentType(){const state=documentData(this);return state.html?'text/html':state.type??'application/xml';}
    get characterSet(){documentData(this);return 'UTF-8';}
    // The broker sends no Referer to scripts' view of the world, and nothing here is a cross-site frame.
    get referrer(){documentData(this);return '';}
    // The broker decides which cookies a script may see. A document without a window has none.
    get cookie(){documentData(this);return this===document?cookies.get():'';}
    set cookie(value){documentData(this);if(this===document)cookies.write(value);}
    get domain(){const state=documentData(this);return state.html && this===document?locationParts.hostname:'';}
    set domain(value){documentData(this);domString(value);}
    get compatMode(){return this.doctype?'CSS1Compat':'BackCompat';}
    get lastModified(){documentData(this);const d=new Date(),two=n=>String(n).padStart(2,'0');return two(d.getMonth()+1)+'/'+two(d.getDate())+'/'+d.getFullYear()+' '+two(d.getHours())+':'+two(d.getMinutes())+':'+two(d.getSeconds());}
    get dir(){documentData(this);return this.documentElement?.getAttribute('dir')??'';}
    set dir(value){documentData(this);this.documentElement?.setAttribute('dir',domString(value));}
    get location(){documentData(this);return null;}
    createElement(tag,options){
      const state=documentData(this);if(arguments.length<1)throw new TypeError('createElement requires a name');
      tag=domString(tag);if(state.html)tag=selectors.lower(tag);creationOptions(options);
      const data=elementData(state.html?HTML_NS:null,tag);
      const custom=state.html && customs.createElement(data.tag,this);if(custom)return custom;
      return rememberScript(makeNode(data,this));
    }
    createElementNS(namespace,qualifiedName,options){
      documentData(this);if(arguments.length<2)throw new TypeError('createElementNS requires namespace and qualified name');
      const data=elementData(namespace,qualifiedName);creationOptions(options);return rememberScript(makeNode(data,this));
    }
    createTextNode(data){documentData(this);if(arguments.length<1)throw new TypeError('createTextNode requires data');return characterData.make({tag:'#text',text:domString(data)},this);}
    createCDATASection(data){
      const state=documentData(this);if(arguments.length<1)throw new TypeError('createCDATASection requires data');
      data=domString(data);if(state.html)fail('NotSupportedError');if(data.includes(']]>'))fail('InvalidCharacterError');
      return characterData.make({tag:'#cdata-section',text:data},this);
    }
    createAttribute(name){const state=documentData(this);if(arguments.length<1)throw new TypeError('createAttribute requires a name');name=domString(name);return makeAttribute(state.html?selectors.lower(name):name);}
    createAttributeNS(namespace,name){documentData(this);if(arguments.length<2)throw new TypeError('createAttributeNS requires two arguments');name=domString(name);return makeAttribute(name,normalizeAttributeNamespace(namespace),name.slice(name.indexOf(':')+1));}
    createComment(data){documentData(this);if(arguments.length<1)throw new TypeError('createComment requires data');return characterData.make({tag:'#comment',text:domString(data)},this);}
    createProcessingInstruction(target,data){
      documentData(this);if(arguments.length<2)throw new TypeError('createProcessingInstruction requires target and data');
      target=domString(target);data=domString(data);
      if(!/^[A-Za-z_:][A-Za-z0-9_.:-]*$/.test(target))fail('InvalidCharacterError');
      if(data.includes('?>'))fail('InvalidCharacterError');
      return characterData.make({tag:'#processing-instruction',text:data,attrs:{target}},this);
    }
    createRange(){documentData(this);return ranges.create(this);}
    createDocumentFragment(){documentData(this);return allocateNode(DocumentFragment,{tag:'#document-fragment'},this);}
    createTreeWalker(root,whatToShow=0xFFFFFFFF,filter=null){documentData(this);if(arguments.length<1)throw new TypeError('createTreeWalker requires a root');return traversal.create(root,whatToShow,filter);}
    createEvent(name){documentData(this);if(arguments.length<1)throw new TypeError('createEvent requires an interface');return events.createEvent(name);}
    getElementById(id){
      documentData(this);if(arguments.length<1)throw new TypeError('getElementById requires an ID');id=domString(id);if(!id)return null;
      let index=idIndexes.get(this);
      if(!index){
        const map=new PrivateMap();
        const visit=node=>{
          const children=childrenOf(node);
          for(let i=0;i<children.length;i++){
            const child=children[i];
            if(!elementNames.has(child))continue;
            const key=child.attrs.id;
            if(key && !attributeNamespaces.get(child)?.id && !map.has(key))map.set(key,ids.get(child));
            visit(child);
          }
        };
        visit(this);
        index=map;idIndexes.set(this,index);
      }
      return nodeById(index.get(id))??null;
    }
    getElementsByTagName(tag){documentData(this);if(arguments.length<1)throw new TypeError('getElementsByTagName requires a name');return liveTags(this,tag);}
    getElementsByClassName(names){documentData(this);if(arguments.length<1)throw new TypeError('getElementsByClassName requires names');return liveClasses(this,names);}
    importNode(node,options=false){
      documentData(this);if(arguments.length<1)throw new TypeError('importNode requires a node');nodeCheck(node);if(node.nodeType===9)fail('NotSupportedError');
      let deep;
      if(options===null || typeof options==='object' || typeof options==='function'){
        if(options?.customElementRegistry!==undefined)fail('NotSupportedError');deep=!options?.selfOnly;
      }else deep=!!options;
      return cloneTree(node,this,deep);
    }
    adoptNode(node){
      documentData(this);
      if(arguments.length<1)throw new TypeError('adoptNode requires a node');
      nodeCheck(node);
      if(node.nodeType===9)fail('NotSupportedError');
      if(shadowHosts.has(node))fail('HierarchyRequestError');
      const adopt=()=>{detachNode(node);changeOwner(node,this);return node;};
      return customs.active()?reacting(adopt,[]):adopt();
    }
  }
  const elementById=Document.prototype.getElementById;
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
  for(const Type of [Document,DocumentFragment,Element]){
    for(const name of attributeNames(parentNodeMembers))
      defineProperty(Type.prototype,name,Object.getOwnPropertyDescriptor(parentNodeMembers,name));
  }
  for(const [Type,name] of [[Node,'Node'],[Element,'Element'],[HTMLElement,'HTMLElement'],[SVGElement,'SVGElement'],[MathMLElement,'MathMLElement'],[Document,'Document'],[DocumentFragment,'DocumentFragment'],[DocumentType,'DocumentType'],[DOMImplementation,'DOMImplementation']])Object.defineProperty(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
  for(const [name,value] of Object.entries({ELEMENT_NODE:1,ATTRIBUTE_NODE:2,TEXT_NODE:3,CDATA_SECTION_NODE:4,ENTITY_REFERENCE_NODE:5,ENTITY_NODE:6,PROCESSING_INSTRUCTION_NODE:7,COMMENT_NODE:8,DOCUMENT_NODE:9,DOCUMENT_TYPE_NODE:10,DOCUMENT_FRAGMENT_NODE:11,NOTATION_NODE:12,DOCUMENT_POSITION_DISCONNECTED:1,DOCUMENT_POSITION_PRECEDING:2,DOCUMENT_POSITION_FOLLOWING:4,DOCUMENT_POSITION_CONTAINS:8,DOCUMENT_POSITION_CONTAINED_BY:16,DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC:32})){
    Object.defineProperty(Node,name,{value,enumerable:true});
    Object.defineProperty(Node.prototype,name,{value,enumerable:true});
  }
  methodOf(Document.prototype,'getAnimations',function(){documentData(this);return [];});
  // Definite CSS sizes give no positioned pixel geometry for hit testing.
  methodOf(Document.prototype,'elementFromPoint',function elementFromPoint(x,y){documentData(this);if(arguments.length<2)throw new TypeError('elementFromPoint requires x and y');
    x=Number(x);y=Number(y);
    if(!places || this!==document || !(x>=0 && y>=0 && x<media.width() && y<media.height()))return null;
    const column=Math.floor(x/CELL),row=Math.floor(y/ROW)+scrolledTo;
    // The smallest box there is the innermost one.
    let found=null,least=Infinity;
    for(let at=0;at<places.length;at+=5){
      if(column<places[at+1] || row<places[at+2] || column>=places[at+1]+places[at+3] || row>=places[at+2]+places[at+4])continue;
      const area=places[at+3]*places[at+4];
      if(area>least)continue;
      const node=nodeById(places[at]);
      if(node && connected(node) && !computedStyles.measure(node).omitted){found=node;least=area;}
    }
    return found??document.documentElement;
  });
  methodOf(Document.prototype,'elementsFromPoint',function elementsFromPoint(x,y){documentData(this);if(arguments.length<2)throw new TypeError('elementsFromPoint requires x and y');Number(x);Number(y);return [];});
  const handlerTypes='click dblclick slotchange submit formdata beforeinput input change cancel close selectionchange keydown keyup keypress focus blur focusin focusout load error DOMContentLoaded mouseover mouseout mousemove mousedown mouseup wheel resize scroll hashchange popstate animationstart animationend animationiteration animationcancel transitionrun transitionstart transitionend transitioncancel'.split(' ');
  events.defineHandlers(Node.prototype,handlerTypes);
  events.defineHandlers(Document.prototype,['visibilitychange']);
  defineProperty(Document.prototype,'styleSheets',{get(){
    if(this!==document)return [];
    return [...this.querySelectorAll('style')].map(node=>styleSheets.sheet(node));
  },enumerable:true,configurable:true});
  const fragments=htmlFragmentFactory(htmlParser,DOMException,{
    name:elementName,type:node=>apply(nativeNodeType,node,[]),text:node=>textValues.get(node),
    children:childrenOf,parent:parentOf,attrs:node=>node.attrs,
    content:node=>templates.get(node),owner:nodeDocument,isHTML:node=>documentData(nodeDocument(node)).html,
    string:domString,inertDocument:()=>createDocument({html:true,url:locations.location.href}),xmlDocument:type=>createDocument({html:false,type,url:locations.location.href}),
    make:makeNode,createFragment:owner=>allocateNode(DocumentFragment,{tag:'#document-fragment'},owner),
    append:(parent,node)=>apply(insertNode,parent,[node,null]),replace:replaceAll,allocated:()=>count,
  });
  const shadow=shadowFactory(Element,Text,DocumentFragment,htmlElements.classes.HTMLSlotElement,{
    html:HTML_NS,name:elementName,names:elementNames,validName:htmlElements.validName,lower:selectors.lower,id:node=>ids.get(node),
    roots:shadowRoots,hosts:shadowHosts,children:childrenOf,parent:parentOf,rootOf,
    check:nodeCheck,type:node=>apply(nativeNodeType,node,[]),focus:focusIn,template:node=>templates.get(node),
    allocate:(Type,host)=>allocateNode(Type,{tag:'#document-fragment'},nodeDocument(host)),empty:root=>replaceAll(root,null),
    map:PrivateMap,weakMap:PrivateWeakMap,changed:()=>{treeVersion++;restyleAll();},string:domString,fail,fragments,
    signal:mutations.signalSlots,dispatch:slot=>events.dispatchTrusted(slot,new Event('slotchange',{bubbles:true})),
  });
  globalThis.ShadowRoot=shadow.ShadowRoot;
  styleSheets.defineAdopted(Document.prototype,node=>documentData(node));
  styleSheets.defineAdopted(shadow.ShadowRoot.prototype,node=>{if(!shadowHosts.has(node))throw new TypeError('Illegal ShadowRoot invocation');});
  customs=customElementsFactory(HTMLElement,DOMException,{
    shadow:node=>shadowRoots.get(node),
    HTML:HTML_NS,map:PrivateMap,weakMap:PrivateWeakMap,domString,validName:htmlElements.validName,reportError:events.reportError,
    document:()=>document,owner:node=>owners.get(node),name:elementName,isElement:node=>elementNames.has(node),check:nodeCheck,
    parent:parentOf,children:childrenOf,connected,hasContent:node=>childrenOf(node).length!==0 || attributeNames(node.attrs).length!==0,
    attributes:(node,visit)=>{for(const key of attributeNames(node.attrs)){const metadata=attributeNamespaces.get(node)?.[key];visit(metadata?.[1]??key,node.attrs[key],metadata?.[0]??null);}},
    allocate:(tag,prototype)=>allocateNode({prototype},{tag},document),
    allocateUnknown:tag=>allocateNode(htmlElements.classes.HTMLUnknownElement,{tag},document),
  });
  document=createDocument({tree:initial,html:true,view:globalThis});
  buildingInitialTree=false;

  methodOf(htmlElements.classes.HTMLScriptElement,'supports',function supports(type){
    if(!arguments.length)throw new TypeError('supports requires a type');
    type=domString(type);return type==='classic' || type==='module' || type==='importmap';
  });
  // Scripts made by a script are async unless the page says otherwise.
  defineProperty(htmlElements.classes.HTMLScriptElement.prototype,'async',{
    get(){elementName(this);return ownProperty(this.attrs,'async') || createdScripts.has(this) && !orderedScripts.get(this);},
    set(value){elementName(this);orderedScripts.set(this,!value);if(value)this.setAttribute('async','');else this.removeAttribute('async');},
    enumerable:true,configurable:true,
  });
  // element.click(): a synthetic click and its default action.
  const clickStates=new PrivateWeakMap();
  const isHTML=(node,...names)=>{const name=elementNames.get(node);return name?.namespaceURI===HTML_NS && names.includes(name.localName);};
  const inputType=node=>selectors.lower(node.attrs.type??'');
  function formOf(node){
    const id=node.attrs.form;
    if(id!==undefined){
      const owner=findId(node.getRootNode(),id);
      return isHTML(owner,'form') ? owner : null;
    }
    for(let at=parentOf(node);at;at=parentOf(at))if(isHTML(at,'form'))return at;
    return null;
  }
  function isSubmitter(node){
    if(isHTML(node,'button'))return !['button','reset'].includes(inputType(node));
    return isHTML(node,'input') && ['submit','image'].includes(inputType(node));
  }
  function excludedControl(node){
    if(ownProperty(node.attrs,'disabled'))return true;
    let child=node;
    for(let at=parentOf(node);at;child=at,at=parentOf(at)){
      if(isHTML(at,'datalist'))return true;
      if(isHTML(at,'fieldset') && ownProperty(at.attrs,'disabled')){
        // The first legend is exempt from its own fieldset's disabled state.
        if(!isHTML(child,'legend') || childrenOf(at).find(item=>isHTML(item,'legend'))!==child)return true;
      }
    }
    return false;
  }
  const noSelection=new PrivateWeakMap(),choiceState=new PrivateWeakMap();
  function setChoice(node,chosen){
    choiceState.set(node,chosen);
    styleVersion++;restyleAll();
  }
  const optionValue=option=>option.attrs.value??option.textContent.replace(/[\t\n\f\r ]+/g,' ').replace(/^ | $/g,'');
  const enabledOption=option=>!ownProperty(option.attrs,'disabled') &&
    !(isHTML(parentOf(option),'optgroup') && ownProperty(parentOf(option).attrs,'disabled'));
  function selectedOptions(select){
    const options=collectElements(select,node=>isHTML(node,'option'));
    const selected=options.filter(option=>choiceState.get(option)??ownProperty(option.attrs,'selected'));
    if(ownProperty(select.attrs,'multiple'))return selected;
    if(selected.length)return selected.slice(-1);
    if(Number(select.attrs.size)>1 || noSelection.get(select))return [];
    const first=options.find(enabledOption);
    return first ? [first] : [];
  }
  defineProperty(htmlElements.classes.HTMLOptionElement.prototype,'selected',{
    enumerable:true,configurable:true,
    get(){
      if(!isHTML(this,'option'))throw new TypeError('Expected an option');
      const select=this.closest('select');
      return select ? selectedOptions(select).includes(this) : choiceState.get(this)??ownProperty(this.attrs,'selected');
    },
    set(value){
      if(!isHTML(this,'option'))throw new TypeError('Expected an option');
      const select=this.closest('select');
      if(select && !ownProperty(select.attrs,'multiple')){
        if(value)for(const option of collectElements(select,node=>isHTML(node,'option') && node!==this))setChoice(option,false);
        if(value || this.selected)noSelection.set(select,!value);
      }
      setChoice(this,!!value);
    },
  });
  const nativeValue=Object.getOwnPropertyDescriptor(Node.prototype,'value');
  const nativeChecked=Object.getOwnPropertyDescriptor(Node.prototype,'checked');
  const checkedOf=node=>apply(nativeChecked.get,node,[]);
  const setChecked=(node,value)=>apply(nativeChecked.set,node,[value]);
  const controls=formControlsFactory(htmlElements.classes,{
    events,focusable,focus:changeFocus,focused:node=>focusedElement===node,
    excluded:excludedControl,click:node=>apply(activateClick,node,[]),
    enabled:enabledOption,optionValue,
    value:nativeValue,checked:nativeChecked,
    lists,isHTML,collect:collectElements,parent:parentOf,formOf,selectedOptions,inputType,root:rootOf,
    string:domString,fail,noSelection,setChoice,WeakMap:PrivateWeakMap,insert:insertInternal,detach:detachNode,
    isElement:node=>elementNames.has(node),makeOption:()=>makeNode(elementData(HTML_NS,'option'),document),
  });
  Object.assign(globalThis,controls.classes);
  function collectFormEntries(form,submitter,append){
    if(!isHTML(form,'form'))throw new TypeError('Expected an HTML form');
    if(submitter!=null){
      if(!isSubmitter(submitter))throw new TypeError('Expected a submit button');
      if(formOf(submitter)!==form)fail('NotFoundError');
    }
    // Include controls outside the form in document order. Resolve the form ID
    // once, including the case where another element has the same ID.
    const root=form.getRootNode(),id=form.attrs.id;
    const explicit=id && findId(root,id)===form;
    const controls=collectElements(root,node=>isHTML(node,'input','textarea','select','button'));
    for(const node of controls){
      const attrs=node.attrs;
      if(attrs.form===undefined ? formOf(node)!==form : !explicit || attrs.form!==id)continue;
      if(excludedControl(node))continue;
      const name=attrs.name,type=isHTML(node,'input') ? inputType(node) : '';
      if(isHTML(node,'button') || type==='submit' || type==='image'){
        if(node!==submitter)continue;
        if(type==='image'){
          const prefix=name ? name+'.' : '';
          append(prefix+'x','0');append(prefix+'y','0');continue;
        }
      }
      if(!name || type==='reset' || type==='button')continue;
      if(type==='file')throw new TypeError('FormData file values are unsupported');
      if(type==='checkbox' || type==='radio'){
        if(ownProperty(attrs,'checked'))append(name,attrs.value??'on');
      }else if(isHTML(node,'select')){
        for(const option of selectedOptions(node))if(enabledOption(option))append(name,optionValue(option));
      }else append(name,isHTML(node,'textarea') ? node.textContent : attrs.value??'');
    }
  }
  const submitters=new PrivateWeakMap();
  class SubmitEvent extends Event {
    constructor(type,options={}){
      if(!arguments.length)throw new TypeError('SubmitEvent requires a type');
      super(type,options);
      const submitter=options?.submitter??null;
      if(submitter!==null && elementNames.get(submitter)?.namespaceURI!==HTML_NS)throw new TypeError('Expected an HTMLElement');
      submitters.set(this,submitter);
    }
    get submitter(){
      if(!submitters.has(this))throw new TypeError('Illegal SubmitEvent invocation');
      return submitters.get(this);
    }
  }
  globalThis.SubmitEvent=SubmitEvent;
  // A form with method=dialog closes its dialog and sends nothing.
  function closesDialog(form,submitter){
    const method=(submitter && submitter.attrs.formmethod) ?? form.attrs.method ?? '';
    if(selectors.lower(method)!=='dialog')return false;
    for(let node=form;node;node=parentOf(node))if(isHTML(node,'dialog')){
      htmlElements.closeDialog(node,submitter?.attrs.value);
      break;
    }
    return true;
  }
  const wellFormed=String.prototype.toWellFormed;
  const formText=text=>apply(wellFormed,text,[]).replace(/\r\n|\r|\n/g,'\r\n');
  // Hand a form to the broker, which checks its address, policy and size like any other.
  function sendForm(form,submitter){
    const setting=name=>(submitter && submitter.attrs['form'+name]) ?? form.attrs[name] ?? '';
    const refuse=reason=>events.reportError(new TypeError('Form not sent: '+reason),'reportError');
    if(rootOf(form)!==document)return;
    const method=selectors.lower(setting('method'))==='post'?'POST':'GET';
    if(method==='POST' && !['','application/x-www-form-urlencoded'].includes(selectors.lower(setting('enctype'))))return refuse('unsupported encoding');
    const target=setting('target');
    // The answer would belong in a frame, not in place of this page.
    if(target && target[0]!=='_' && collectElements(document,node=>isHTML(node,'iframe') && node.attrs.name===target).length)return refuse('its answer goes to a frame');
    const fields=[];let size=0;
    try{
      const entries=new FormData(form,submitter);
      for(const [name,value] of entries){
        if(typeof value!=='string')return refuse('files are unsupported');
        const pair=[formText(domString(name)),formText(value)];
        for(const text of pair)for(let i=0;i<text.length;i++){const code=text.charCodeAt(i);size+=code<128?1:code<2048?2:3;}
        if(fields.length>=256 || size>65536)return refuse('too much data');
        fields.push(pair);
      }
      locations.submit(setting('action').trim(),{method,fields});
    }catch(error){refuse(error instanceof Error?error.message:'invalid data');}
  }
  const submitting=new PrivateWeakMap();
  function requestSubmit(form,submitter){
    if(submitting.get(form) || rootOf(form)!==document)return;
    submitting.set(form,true);
    try{
      if(events.dispatchTrusted(form,new SubmitEvent('submit',{bubbles:true,cancelable:true,submitter})) && !closesDialog(form,submitter))sendForm(form,submitter);
    }finally{submitting.set(form,false);}
  }
  for(const [name,value] of [
    ['submit',function submit(){
      if(!isHTML(this,'form'))throw new TypeError('Expected a form');
      if(!closesDialog(this,null))sendForm(this,null);
    }],
    ['requestSubmit',function requestSubmitMethod(submitter=null){
      if(!isHTML(this,'form'))throw new TypeError('Expected a form');
      if(submitter!==null){
        if(!isSubmitter(submitter))throw new TypeError('Expected a submit button');
        if(formOf(submitter)!==this)fail('NotFoundError');
      }
      requestSubmit(this,submitter);
    }],
  ])defineProperty(htmlElements.classes.HTMLFormElement.prototype,name,{value,writable:true,enumerable:true,configurable:true});
  function activate(node,origin){
    if(isHTML(node,'a') && node.attrs.href!==undefined){
      if(node.attrs.download!==undefined)events.reportError(new TypeError('Scripted downloads are not supported; use the download key'),'reportError');
      else locations.location.assign(readLinkHref(node));
    }else if(isHTML(node,'button','input')){
      popovers.press(node);
      const form=formOf(node),type=inputType(node)||(isHTML(node,'button')?'submit':'text');
      if(type==='checkbox' || type==='radio'){
        for(const name of ['input','change'])events.dispatchTrusted(node,new Event(name,{bubbles:true}));
      }else if(form && isSubmitter(node)){
        requestSubmit(form,node);
      }else if(form && type==='reset')form.reset();
    }else if(isHTML(node,'label')){
      const id=node.attrs.for,control=id===undefined?collectElements(node,child=>isHTML(child,'input','button','select','textarea'))[0]:findId(node.getRootNode(),id);
      // Reached from inside the control itself, the click has already happened.
      if(control && !control.contains(origin) && isHTML(control,'input','button','select','textarea'))control.click();
    }else if(isHTML(node,'summary')){
      const details=parentOf(node);
      if(!details || !isHTML(details,'details'))return;
      // A nested disclosure may appear before this one's first direct summary.
      const children=childrenOf(details);
      for(let i=0;i<children.length;i++){
        if(!isHTML(children[i],'summary'))continue;
        if(children[i]===node)details.toggleAttribute('open');
        break;
      }
    }
  }
  function focusInside(node){
    const previous=focusedElement;
    let target=null;
    for(const child of collectElements(node,child=>focusable(child))){
      if(ownProperty(child.attrs,'autofocus')){target=child;break;}
      target??=child;
    }
    if(target)changeFocus(target);
    return previous;
  }
  const popovers=popoverFactory(DOMException,HTMLElement,htmlElements.classes.HTMLButtonElement,htmlElements.classes.HTMLInputElement,{
    Event,weakMap:()=>new PrivateWeakMap(),lower:selectors.lower,domString,
    isElement:node=>elementNames.has(node),
    get:(node,name)=>node.attrs[name]??null,
    set:(node,name,value)=>apply(elementSetAttribute,node,[name,value]),
    remove:(node,name)=>apply(elementRemoveAttribute,node,[name]),
    connected:node=>rootOf(node,true)===document,
    contains:(node,other)=>{for(let at=other;at;at=composedParent(at))if(at===node)return true;return false;},
    byId:(node,id)=>findId(rootOf(node),id),
    changed:()=>{styleVersion++;restyleAll();},
    dispatch:(node,event)=>events.dispatchTrusted(node,event),
    later:callback=>scheduling.queueMicrotask(callback),
    hasAutofocus:node=>collectElements(node,child=>ownProperty(child.attrs,'autofocus')).length>0,
    focusInside,focusAgain:node=>{if(focusable(node))changeFocus(node);},
  });
  globalThis.ToggleEvent=popovers.ToggleEvent;
  const readLinkHref=node=>resolveReflectedURL(node,node.attrs.href,false);
  defineProperty(HTMLElement.prototype,'click',{value:function click(){
    elementName(this);
    if(isHTML(this,'button','input','select','textarea') && ownProperty(this.attrs,'disabled') || clickStates.get(this))return;
    clickStates.set(this,true);
    try{
      const toggles=isHTML(this,'input') && ['checkbox','radio'].includes(inputType(this)),before=toggles && checkedOf(this);
      let previous=null;
      if(toggles){
        if(inputType(this)==='radio'){
          const form=formOf(this),name=this.attrs.name;
          if(name)previous=collectElements(this.getRootNode(),other=>other!==this && isHTML(other,'input') && inputType(other)==='radio' && other.attrs.name===name && checkedOf(other) && formOf(other)===form)[0]??null;
          if(previous)setChecked(previous,false);
          setChecked(this,true);
        }else setChecked(this,!before);
      }
      const allowed=events.dispatchTrusted(this,new MouseEvent('click',{bubbles:true,cancelable:true,composed:true,view:globalThis}));
      if(!allowed){if(toggles){setChecked(this,before);if(previous)setChecked(previous,true);}return;}
      if(toggles && checkedOf(this)===before)return;
      for(let node=this;node;node=parentOf(node)){
        if(isHTML(node,'a','button','input','label') && (!isHTML(node,'a') || node.attrs.href!==undefined) || isHTML(node,'summary')){activate(node,this);return;}
      }
    }finally{clickStates.set(this,false);}
  },configurable:true,writable:true,enumerable:true});
  const activateClick=HTMLElement.prototype.click;
  // import() of a module the broker still has to deliver. The loader hands QuickJS
  // a stub whose namespace is thenable; the call's promise settles through it.
  const imports=(()=>{
    const pending=new PrivateMap(),then=Promise.prototype.then,NativeTypeError=TypeError;
    function settle(id,promise){
      const entry=pending.get(id);if(!entry)return;
      entry.promise=promise;
      if(entry.resolve){pending.delete(id);apply(then,promise,[entry.resolve,entry.reject]);}
    }
    return {
      stub(id){
        const entry={promise:null,resolve:null,reject:null};pending.set(id,entry);
        return (resolve,reject)=>{entry.resolve=resolve;entry.reject=reject;if(entry.promise)settle(id,entry.promise);};
      },
      settle,
      fail(id,address,error){settle(id,new Promise((_,reject)=>{reject(error===undefined?new NativeTypeError('Failed to load module '+address):error);}));},
    };
  })();
  const xhr=xhrFactory(DOMException,events,{
    string:domString,requestURL:value=>requestURL(value),bodyBytes:value=>fetchPlatform.bodyBytes(value),
    encodedBody:value=>queryParams.encodedBody(value),
    progress:(type,loaded,total=0)=>new ProgressEventInterface(type,{lengthComputable:total>0,loaded,total}),
    blob:(bytes,type)=>new blobs.classes.Blob([bytes],{type}),
    parseXML:text=>{
      const parsed=new XMLParser().parseFromString(text,'text/xml');
      return parsed.getElementsByTagName('parsererror').length?null:parsed;
    },
  });
  const mediaStates=new PrivateWeakMap(), pendingMedia=new PrivateMap();
  let activeMedia=null;
  function readMediaState(node,property){
    const state=mediaStates.get(node);
    if(property==='currentSrc')return state?.url??'';
    if(property==='error')return state?.error??null;
    if(property==='networkState')return state?.networkState??0;
    return 0;
  }
  function loadMedia(node){
    if(!pendingMedia.has(node) && pendingMedia.size>=8)throw new DOMException('Media request limit','QuotaExceededError');
    const state={networkState:0,url:'',error:null,candidates:null,index:0};
    mediaStates.set(node,state);
    pendingMedia.set(node,state);
  }
  function mediaFailure(node,state){
    state.networkState=3;
    state.error=freezeObject({code:4,message:'Media source unavailable'});
    events.dispatchTrusted(node,new Event('error'));
  }
  function mediaCandidates(node){
    const read=(element,name)=>apply(elementGetAttribute,element,[name]);
    const direct=read(node,'src');
    if(direct!==null)return [{raw:direct,source:null}];
    const candidates=[];
    for(const child of childrenOf(node)){
      const name=elementNames.get(child);
      if(name?.namespaceURI!==HTML_NS || name.localName!=='source')continue;
      const raw=read(child,'src');
      const type=read(child,'type')?.split(';')[0].trim().toLowerCase();
      if(raw===null || type && !/^(?:audio\/|video\/|application\/ogg$)/.test(type))continue;
      candidates.push({raw,source:child});
      if(candidates.length===4)break;
    }
    return candidates;
  }
  function rejectMediaCandidate(node,state,source){
    if(source)events.dispatchTrusted(source,new Event('error'));
    if(mediaStates.get(node)!==state)return;
    if(state.index<state.candidates.length && pendingMedia.size<8)pendingMedia.set(node,state);
    else mediaFailure(node,state);
  }
  function takeMediaProbe(){
    if(activeMedia)return null;
    let remaining=pendingMedia.size;
    for(const [node,state] of pendingMedia){
      if(remaining--===0)break;
      pendingMedia.delete(node);
      state.candidates??=mediaCandidates(node);
      const candidate=state.candidates[state.index++];
      if(!candidate)continue;
      const {raw,source}=candidate;
      const target=resolveReflectedURL(node,raw,false);
      if(!raw || !/^https?:/i.test(target) || target.length>8192){
        rejectMediaCandidate(node,state,source);continue;
      }
      const id=xhr.reserveRequest();
      if(id===null){mediaFailure(node,state);continue;}
      state.url=target;
      if(state.networkState!==2){
        state.networkState=2;
        events.dispatchTrusted(node,new Event('loadstart'));
      }
      if(mediaStates.get(node)!==state)continue;
      activeMedia={id,node,state,source};
      return {id,method:'HEAD',target,base:null,headers:{},body:null,timeout_ms:0,
        interactive:false,allow_cors:true,omit_credentials:true,media_probe:true};
    }
    return null;
  }
  function completeMediaProbe(result){
    if(activeMedia?.id!==result.id)return false;
    const {node,state,source}=activeMedia;activeMedia=null;
    if(mediaStates.get(node)===state){
      if(result.status>=200 && result.status<300){
        state.networkState=1;
        events.dispatchTrusted(node,new Event('suspend'));
      }else rejectMediaCandidate(node,state,source);
    }
    return true;
  }
  let ProgressEventInterface=Event,XMLParser=null;
  globalThis.XMLHttpRequest=xhr.XMLHttpRequest;globalThis.XMLHttpRequestUpload=xhr.XMLHttpRequestUpload;
  defineProperty(globalThis,'XMLHttpRequestEventTarget',{value:xhr.XMLHttpRequestEventTarget,writable:true,configurable:true});
  const fetchPlatform=fetchFactory(xhr.XMLHttpRequest,xhr.wasRedirected,xhr.isCors,xhr.decodedText,xhr.restrictOrigin,xhr.omitCredentials,domString,DOMException,events,{
    requestURL:value=>requestURL(value),open:xhr.openCaptured,unread:xhr.unread,isOpaque:xhr.isOpaque,timeout:(callback,delay)=>scheduleTimeout(callback,delay),
    encodedBody:value=>queryParams.encodedBody(value),
    blob:(bytes,type)=>new blobs.classes.Blob([bytes],{type}),
    blobBody:value=>value!==null && typeof value==='object' && blobs.bytes(value)?{bytes:blobs.bytes(value).slice().buffer,type:value.type}:null,
    blobAt:url=>blobs.at(url),
    formData(text){const data=new queryParams.FormData();for(const [name,value] of new queryParams.URLSearchParams(text))data.append(name,value);return data;},
    streams:text=>streamsFactory(domString,text),
  });
  assignObject(globalThis,fetchPlatform.globals);
  {
    const {TransformStream}=fetchPlatform.globals,names=['CompressionStream','DecompressionStream'];
    const place=(name,value)=>defineProperty(globalThis,name,{value,writable:true,configurable:true});
    let made;
    for(const name of names)defineProperty(globalThis,name,{
      get(){
        made??=evaluateScript(compressionSource)(domString,TransformStream);
        place(name,made[name]);return made[name];
      },
      set(value){place(name,value);},configurable:true,
    });
  }
  const blobs=blobFactory(DOMException,events,{encodeUtf8:fetchPlatform.encodeUtf8,decodeUtf8:fetchPlatform.decodeUtf8,string:domString});
  assignObject(globalThis,blobs.classes);
  defineProperty(globalThis,'structuredClone',{value:function structuredClone(value,options){
    if(!arguments.length)throw new TypeError('structuredClone requires a value');
    return messaging.structured(value,options==null?undefined:{transfer:options.transfer});
  },writable:true,enumerable:true,configurable:true});
  const queryParams=urlSearchParamsFactory(domString,fetchPlatform.decodeUtf8,collectFormEntries,events,DOMException);
  globalThis.URLSearchParams=queryParams.URLSearchParams;
  globalThis.FormData=queryParams.FormData;
  globalThis.FormDataEvent=queryParams.FormDataEvent;
  // The parser encodes one character at a time, nearly always an ASCII one, and only reads the result.
  const asciiBytes=[];
  for(let code=0;code<128;code++)asciiBytes[code]=new Uint8Array([code]);
  const characterCode=String.prototype.charCodeAt;
  const urlCore=urlParserFactory(
    class {encode(value){return (value.length===1?asciiBytes[apply(characterCode,value,[0])]:undefined)??fetchPlatform.encodeUtf8(value);}},
    class {decode(bytes){return fetchPlatform.decodeUtf8(bytes.buffer,false);}},
    urlMappingTable
  );
  const URLInterface=urlFactory(urlCore,queryParams,domString);
  globalThis.URL=URLInterface;
  const sockets=socketsFactory(DOMException,events,{
    string:domString,encodeUtf8:fetchPlatform.encodeUtf8,blobBytes:value=>value!==null && typeof value==='object'?blobs.bytes(value):undefined,
    makeBlob:bytes=>new blobs.classes.Blob([bytes]),parse:value=>{try{return new URLInterface(value,document.baseURI);}catch{return null;}},
  });
  globalThis.WebSocket=sockets.WebSocket;globalThis.CloseEvent=sockets.CloseEvent;
  const urlProperties=Object.getOwnPropertyDescriptors(URLInterface.prototype);
  const {locations,baseAddress,baseCandidate,layoutBase,resolveReflectedURL,readLinkPart,writeLinkPart,resolveHistory,requestURL}
    =documentURLsFactory(URLInterface,urlCore,locationFactory,DOMException,Event,locationParts,admittedBase,document,
      {elementsByTag,elementGetAttribute,elementSetAttribute,nodeDocument,documentData,domString,isHTML,mayHaveBase:()=>mayHaveBase});
  const sessionHistory=historyFactory(DOMException,Event,globalThis,{
    clone:cloneMessage,dispatch:events.dispatchTrusted,location:locations.location,
    reload:()=>locations.location.reload(),string:domString,
    commit:locations.commit,stageHistory:locations.stageHistory,resolve:resolveHistory,
  });
  globalThis.Range=ranges.Range;
  globalThis.History=sessionHistory.History;
  globalThis.PopStateEvent=sessionHistory.PopStateEvent;
  defineProperty(globalThis,'history',{get:()=>sessionHistory.history,enumerable:true,configurable:true});
  globalThis.Location=locations.Location;globalThis.HashChangeEvent=locations.HashChangeEvent;
  for(const object of [globalThis,document])Object.defineProperty(object,'location',{get:()=>locations.location,set:value=>{locations.location.href=value;},enumerable:true,configurable:false});
  for(const key of ['URL','documentURI'])Object.defineProperty(document,key,{get:()=>locations.location.href,enumerable:true});
  // This realm is the one active browsing context. Give its actual global
  // object the Window/EventTarget chain; inert documents have no Window.
  class Window extends EventTarget {constructor(){throw new TypeError('Illegal constructor');}}
  Object.defineProperty(Window.prototype,Symbol.toStringTag,{value:'Window',configurable:true});
  Object.setPrototypeOf(namedElements,EventTarget.prototype);
  Object.setPrototypeOf(Window.prototype,namedElements);
  Object.setPrototypeOf(globalThis,Window.prototype);
  Object.defineProperty(globalThis,Symbol.toStringTag,{value:'Window',configurable:true});
  globalThis.Window=Window;
  globalThis.document=document;globalThis.window=globalThis;globalThis.self=globalThis;
  // Frames are not supported, so this window is always the top one.
  for(const name of ['top','parent','frames'])defineProperty(globalThis,name,{get:()=>globalThis,enumerable:true,configurable:true});
  globalThis.Node=Node;globalThis.Element=Element;globalThis.HTMLElement=HTMLElement;globalThis.HTMLTemplateElement=HTMLTemplateElement;globalThis.SVGElement=SVGElement;globalThis.MathMLElement=MathMLElement;globalThis.Event=Event;
  Object.assign(globalThis,htmlElements.classes);globalThis.FileList=htmlElements.FileList;
  globalThis.DOMStringMap=DOMStringMap;
  globalThis.CustomElementRegistry=customs.CustomElementRegistry;defineProperty(globalThis,'customElements',{get:()=>customs.customElements,enumerable:true,configurable:true});
  globalThis.Image=Image;globalThis.Audio=Audio;globalThis.CanvasRenderingContext2D=canvas.CanvasRenderingContext2D;
  globalThis.CanvasGradient=canvas.CanvasGradient;globalThis.CanvasPattern=canvas.CanvasPattern;globalThis.Path2D=canvas.Path2D;
  globalThis.Document=Document;globalThis.DocumentType=DocumentType;globalThis.DOMImplementation=DOMImplementation;
  globalThis.DOMParser=fragments.DOMParser;
  // Written once for every kind of node; a script finds them where the standard has them.
  const {getOwnPropertyDescriptor}=Object;
  const relocate=(names,from,to)=>{
    for(const name of names){
      const descriptor=getOwnPropertyDescriptor(from,name);
      for(const Type of to)defineProperty(Type.prototype,name,descriptor);
      delete from[name];
    }
  };
  relocate(['before','after','replaceWith','remove'],Node.prototype,[Element,CharacterData,DocumentType]);
  relocate(['append','prepend','replaceChildren'],Node.prototype,[Element,Document,DocumentFragment]);
  relocate(['previousElementSibling','nextElementSibling'],Node.prototype,[Element,CharacterData]);
  relocate(['style'],Element.prototype,[HTMLElement,SVGElement]);
  // Where a press was, on the page and in the element it met.
  const mouseX=getOwnPropertyDescriptor(MouseEvent.prototype,'clientX').get,mouseY=getOwnPropertyDescriptor(MouseEvent.prototype,'clientY').get;
  const eventTarget=getOwnPropertyDescriptor(Event.prototype,'target').get;
  const inTarget=(event,side)=>{const target=apply(eventTarget,event,[]);return target instanceof Element?view(target)[side]:0;};
  for(const [name,value] of [['pageX',event=>apply(mouseX,event,[])],['pageY',event=>apply(mouseY,event,[])+scrolledTo*ROW],
    ['offsetX',event=>apply(mouseX,event,[])-inTarget(event,'x')],['offsetY',event=>apply(mouseY,event,[])-inTarget(event,'y')],
    ['movementX',event=>apply(mouseX,event,[])*0],['movementY',event=>apply(mouseY,event,[])*0]])
    defineProperty(MouseEvent.prototype,name,{get(){return value(this);},enumerable:true,configurable:true});
  defineProperty(globalThis,'event',{get:events.current,set(value){defineProperty(globalThis,'event',{value,writable:true,enumerable:true,configurable:true});},enumerable:true,configurable:true});
  globalThis.CharacterData=CharacterData;globalThis.Text=Text;globalThis.CDATASection=CDATASection;globalThis.Comment=Comment;globalThis.ProcessingInstruction=ProcessingInstruction;
  globalThis.DocumentFragment=DocumentFragment;globalThis.DOMException=DOMException;
  Object.assign(globalThis,events.bind(globalThis));
  events.defineHandlers(globalThis,[...handlerTypes,'unhandledrejection','rejectionhandled','storage']);
  globalThis.NodeFilter=traversal.NodeFilter;globalThis.TreeWalker=traversal.TreeWalker;
  globalThis.MutationObserver=mutations.MutationObserver;globalThis.MutationRecord=mutations.MutationRecord;
  globalThis.EventTarget=EventTarget;globalThis.CustomEvent=CustomEvent;
  globalThis.ErrorEvent=events.ErrorEvent;
  globalThis.PromiseRejectionEvent=events.PromiseRejectionEvent;
  globalThis.reportError=function(error){if(!arguments.length)throw new TypeError('reportError requires an argument');events.reportError(error,'reportError');};
  globalThis.AnimationEvent=events.AnimationEvent;globalThis.TransitionEvent=events.TransitionEvent;globalThis.WheelEvent=events.WheelEvent;globalThis.PointerEvent=events.PointerEvent;
  globalThis.UIEvent=UIEvent;globalThis.MouseEvent=MouseEvent;globalThis.KeyboardEvent=events.KeyboardEvent;globalThis.FocusEvent=events.FocusEvent;globalThis.MessageEvent=events.MessageEvent;
  globalThis.matchMedia=media.matchMedia;globalThis.MediaQueryList=media.MediaQueryList;globalThis.MediaQueryListEvent=media.MediaQueryListEvent;
  for(const dim of ['innerWidth','outerWidth','innerHeight','outerHeight'])
    defineProperty(globalThis,dim,{get:dim.endsWith('Width')?media.width:media.height,enumerable:true,configurable:true});
  // One CSS pixel is one device pixel here, and a browsing context starts without a name.
  defineProperty(globalThis,'devicePixelRatio',{get:()=>1,enumerable:true,configurable:true});
  {let windowName='';defineProperty(globalThis,'name',{get:()=>windowName,set:value=>{windowName=domString(value);},enumerable:true,configurable:true});}
  // No web fonts are loaded in a terminal, so every font set is already settled.
  const fontSetToken={};
  class FontFaceSet extends EventTarget {
    constructor(token){if(token!==fontSetToken)throw new TypeError('Illegal constructor');super();}
    get status(){return 'loaded';}
    get size(){return 0;}
    check(){return true;}
    load(){return Promise.resolve([]);}
    add(){return this;}
    delete(){return false;}
    clear(){}
    forEach(){}
    entries(){return [][Symbol.iterator]();}
    values(){return [][Symbol.iterator]();}
    [Symbol.iterator](){return [][Symbol.iterator]();}
  }
  {
    const fonts=new FontFaceSet(fontSetToken);
    const ready=Promise.resolve(fonts);
    defineProperty(fonts,'ready',{get:()=>ready,enumerable:true,configurable:true});
    defineProperty(Document.prototype,'fonts',{get(){documentData(this);return fonts;},enumerable:true,configurable:true});
    globalThis.FontFaceSet=FontFaceSet;
  }
  Object.defineProperty(globalThis,'NodeList',{value:lists.NodeList,writable:true,configurable:true});
  // A terminal has no pixel geometry beyond the viewport scale, so the screen is the window.
  const screenObject={
    get width(){return media.width();},get height(){return media.height();},
    get availWidth(){return this.width;},get availHeight(){return this.height;},
    colorDepth:24,pixelDepth:24,orientation:{get type(){return media.width()>media.height()?'landscape-primary':'portrait-primary';},angle:0},
  };
  Object.defineProperty(globalThis,'screen',{value:Object.freeze(screenObject),enumerable:true,configurable:true});
  globalThis.MessageChannel=messaging.MessageChannel;globalThis.MessagePort=messaging.MessagePort;
  defineProperty(globalThis,'postMessage',{value:function postMessage(message,targetOrigin,transfer){
    if(this!==globalThis && this!==undefined && this!==null)throw new TypeError('Illegal invocation');
    if(!arguments.length)throw new TypeError("Failed to execute 'postMessage' on 'Window': 1 argument required, but only 0 present.");
    let target='/',options;
    if(targetOrigin!==null && typeof targetOrigin==='object')target=targetOrigin.targetOrigin===undefined?'/':String(targetOrigin.targetOrigin),options=targetOrigin;
    else{if(targetOrigin!==undefined)target=String(targetOrigin);options=transfer;}
    if(target!=='*' && target!=='/'){
      let parsed;try{parsed=new URLInterface(target).origin;}catch{throw new DOMException("Invalid target origin '"+target+"' in a call to 'postMessage'.",'SyntaxError');}
      if(parsed!==locationParts.origin)return;
    }
    messaging.postToWindow(globalThis,message,options,locationParts.origin);
  },writable:true,enumerable:true,configurable:true});
  globalThis.CSSStyleDeclaration=styles.CSSStyleDeclaration;
  globalThis.CSS=styles.CSS;
  globalThis.getComputedStyle=computedStyles.getComputedStyle;
  // Page output is kept for diagnostics. Only text, numbers and an error's own
  // description are read; no other object runs page code to be printed.
  const consoleKept=200,consoleWidth=500,consoleText=String;
  let consoleLines='',consoleCount=0;
  const consoleSlice=Function.prototype.call.bind(String.prototype.slice);
  const consoleIsError=Function.prototype.call.bind(Object.prototype.isPrototypeOf,Error.prototype);
  const consoleValue=value=>{
    try{
      const type=typeof value;
      if(type==='string')return consoleSlice(value,0,consoleWidth);
      if(value===null || (type!=='object' && type!=='function'))return consoleText(value);
      if(consoleIsError(value)){
        const name=value.name,message=value.message,stack=value.stack;
        return (typeof name==='string'?name:'Error')+': '+(typeof message==='string'?message:'')+
          (typeof stack==='string'?' '+consoleSlice(stack,0,300):'');
      }
      return type==='function'?'[function]':'[object]';
    }catch{return '[unreadable]';}
  };
  const writeConsole=(level,values,first=0)=>{
    if(consoleCount>=consoleKept)return;
    let line=level+':';
    if(++consoleCount===consoleKept)line='Further console output omitted';
    else for(let i=first;i<values.length && line.length<consoleWidth;i++)line+=' '+consoleValue(values[i]);
    consoleLines+=consoleSlice(line,0,consoleWidth)+'\u0000';
  };
  const quiet=()=>{};
  // Pages replace its methods to watch or silence the output, so it is an ordinary object.
  const pageConsole={
    log(...values){writeConsole('log',values);},info(...values){writeConsole('info',values);},
    warn(...values){writeConsole('warn',values);},error(...values){writeConsole('error',values);},
    debug(...values){writeConsole('debug',values);},trace(...values){writeConsole('trace',values);},
    dir(...values){writeConsole('log',values);},dirxml(...values){writeConsole('log',values);},
    table(...values){writeConsole('log',values);},group(...values){writeConsole('log',values);},
    groupCollapsed(...values){writeConsole('log',values);},
    assert(...values){if(!values[0])writeConsole('assert',values,1);},
    groupEnd:quiet,count:quiet,countReset:quiet,time:quiet,timeEnd:quiet,timeLog:quiet,clear:quiet,
  };
  Object.defineProperty(pageConsole,Symbol.toStringTag,{value:'console',configurable:true});
  Object.defineProperty(globalThis,'console',{value:pageConsole,writable:true,configurable:true});
  let id=0;const timers=new PrivateMap();
  const scheduleTimeout=(callback,delay=0,...args)=>{
    if(typeof callback!=='function')throw new TypeError('Timer callback must be a function');
    if(timers.size>=timerLimit)throw new RangeError('Timer limit');
    const token=++id;
    timers.set(token,{callback,args,due:now+Math.max(0,Number(delay)||0)});
    return token;
  };
  globalThis.setTimeout=scheduleTimeout;
  globalThis.clearTimeout=token=>timers.delete(token);
  globalThis.setInterval=(callback,delay=0,...args)=>{const token=setTimeout(callback,delay,...args);timers.get(token).interval=Math.max(1,Number(delay)||0);return token;};
  globalThis.clearInterval=globalThis.clearTimeout;
  const scheduling=schedulingFactory({now:()=>now+navigationOffset,window:globalThis,reportError:events.reportError,timeOrigin,navigationTiming,documentURL:locationParts.href,
    timeline:parts=>timelineFactory(DOMException,{...parts,clone:cloneMessage,report:events.reportError,defer:task=>scheduleTimeout(task,0)})});
  assignObject(globalThis,scheduling.timing);
  // Pages wrap its methods and listen on it, so it is an ordinary object and an event target.
  class Performance extends events.EventTarget{constructor(key){if(key!==scheduling)throw new TypeError('Illegal constructor');super();}}
  defineProperty(Performance.prototype,Symbol.toStringTag,{value:'Performance',configurable:true});
  assignObject(globalThis,{Performance});
  globalThis.performance=assignObject(new Performance(scheduling),scheduling.performance);
  // ---- Blank frames. A connected iframe with no document of its own still has a window in every
  // browser, with built-ins the page has not patched, and scripts create one to get them. Frame
  // documents are never loaded, so this window has no document. The host makes the realms.
  const spareFrames=[],frameWindows=new PrivateWeakMap(),frameExec=RegExp.prototype.exec;
  let spareFrameCount=0,frameGlobals=null;
  function blankFrame(node){
    const source=apply(elementGetAttribute,node,['src']),sandbox=apply(elementGetAttribute,node,['sandbox']);
    if(apply(elementGetAttribute,node,['srcdoc'])!==null)return false;
    if(sandbox!==null && !apply(frameExec,/(?:^|[\t\n\f\r ])allow-same-origin(?:[\t\n\f\r ]|$)/i,[sandbox]))return false;
    return source===null || !!apply(frameExec,/^[\t\n\f\r ]*(?:about:blank(?:[?#][^]*)?)?[\t\n\f\r ]*$/i,[source]);
  }
  function frameWindow(frame){
    if(rootOf(frame,true)!==document || !blankFrame(frame))return null;
    let view=frameWindows.get(frame);
    if(view)return view;
    if(!spareFrameCount)return null;
    view=spareFrames[--spareFrameCount];spareFrames[spareFrameCount]=undefined;
    const define=(name,descriptor)=>defineProperty(view,name,{configurable:true,enumerable:true,...descriptor});
    const location=Object.freeze({href:'about:blank',protocol:'about:',pathname:'blank',host:'',hostname:'',
      port:'',search:'',hash:'',origin:locations.location.origin,toString(){return 'about:blank';}});
    for(const [name,value] of [['window',view],['self',view],['frames',view],['parent',globalThis],
      ['top',globalThis],['frameElement',frame],['location',location],['length',0],['closed',false]])
      define(name,{value,writable:true});
    for(let index=0;index<frameGlobals.length;index++)define(frameGlobals[index][0],frameGlobals[index][1]);
    frameWindows.set(frame,view);
    return view;
  }
  {
    let announced=false;
    const selections=selectionFactory(DOMException,{document,Range:ranges.Range,create:ranges.create,
      inDocument:node=>{nodeCheck(node);return rootOf(node)===document;},
      childCount:node=>{nodeCheck(node);return childrenOf(node).length;},
      changed:()=>{
        if(announced)return;
        announced=true;scheduling.queueMicrotask(()=>{announced=false;events.dispatchTrusted(document,new Event('selectionchange'));});
      }});
    globalThis.Selection=selections.Selection;
    for(const target of [globalThis,Document.prototype])defineProperty(target,'getSelection',{
      value:function getSelection(){return this===undefined || this===globalThis || this===document?selections.getSelection():null;},
      writable:true,enumerable:true,configurable:true});
    // A script cannot wait for the reader here. Each prompt is answered as if dismissed, and
    // its text goes to the page notices.
    const dismissed=(kind,answer)=>function(message=''){events.note('Page '+kind+': '+domString(message));return answer;};
    for(const [name,ask] of [['alert',dismissed('alert',undefined)],['confirm',dismissed('asked, answered No',false)],['prompt',dismissed('asked for text, none given',null)]])
      defineProperty(globalThis,name,{value:ask,writable:true,enumerable:true,configurable:true});
  }
  const idb=installIdb(events,DOMException,storedData.databases,cloneMessage);
  // As in every browser, crypto.subtle belongs to HTTPS pages and local development ones.
  const setCryptoLater=globalThis.__metisCryptoLater;delete globalThis.__metisCryptoLater;
  const cryptoTimer=globalThis.setTimeout;
  setCryptoLater(resume=>cryptoTimer(resume,0));
  const secureContext=locations.location.protocol==='https:' || /^(localhost|.*\.localhost|127(\.[0-9]+){3}|\[::1\])$/.test(locations.location.hostname);
  defineProperty(globalThis,'isSecureContext',{value:secureContext,enumerable:true,configurable:true});
  if(!secureContext){delete globalThis.Crypto.prototype.subtle;delete globalThis.SubtleCrypto;delete globalThis.CryptoKey;}
  const cookies=installCookies({initial:storedData.cookies,domString,location:locations.location,Date});
  const storage=installStorage({Event,dispatch:events.dispatchTrusted,PrivateMap,PrivateWeakMap,domString,DOMException,initial:storedData});
  globalThis.requestAnimationFrame=scheduling.requestAnimationFrame;
  globalThis.cancelAnimationFrame=scheduling.cancelAnimationFrame;
  globalThis.queueMicrotask=scheduling.queueMicrotask;
  const viewportObservers=globalThis.__metisViewportObservers(DOMException,DOMRectReadOnly,{
    Map:PrivateMap,WeakMap:PrivateWeakMap,element:node=>elementNames.has(node),
    string:domString,view,near,pushed,row:rowOf,reading:()=>reading,content:node=>room(node,true),steady:()=>moves<=16,version:()=>treeVersion+styleVersion,
    available:xhr.available,queue:scheduling.queueMicrotask,time:scheduling.performance.now,report:events.reportError,
  });
  delete globalThis.__metisViewportObservers;
  assignObject(globalThis,viewportObservers.classes);
  {
    // Idle callbacks run from a short timer; the page is never idle for long
    // in a terminal, so each deadline is a fixed 10 ms slice.
    const idle=new PrivateMap(),idleLimit=100;let idleId=0;
    const deadline=timeout=>Object.freeze({didTimeout:timeout,timeRemaining:()=>timeout?0:10});
    defineProperty(globalThis,'requestIdleCallback',{value:function requestIdleCallback(callback,options){
      if(typeof callback!=='function')throw new TypeError('Idle callback must be a function');
      if(idle.size>=idleLimit)throw new RangeError('Idle callback limit');
      const timeout=options!==undefined&&options!==null&&Number(options.timeout)>0?Number(options.timeout):0;
      const handle=++idleId;
      const timer=setTimeout(()=>{idle.delete(handle);callback(deadline(false));},Math.min(timeout>0?1:1,timeout||1));
      idle.set(handle,timer);return handle;
    },writable:true,enumerable:true,configurable:true});
    defineProperty(globalThis,'cancelIdleCallback',{value:function cancelIdleCallback(handle){
      const timer=idle.get(handle);if(timer!==undefined){idle.delete(handle);clearTimeout(timer);}
    },writable:true,enumerable:true,configurable:true});
  }
  function interactive(){
    const state=documentData(document);
    if(state.readyState!=='loading')return;
    state.readyState='interactive';scheduling.stage('domInteractive');
    events.dispatchTrusted(document,new Event('readystatechange'));
  }
  function rememberScript(node){
    const name=elementNames.get(node);
    if(name.namespaceURI===HTML_NS && name.localName==='script' && createdScripts.size<64){
      createdScripts.set(node,true);
      scannedScriptTree=-1;
    }
    if(name.namespaceURI===HTML_NS && name.localName==='link' && createdSheets.size<64){
      createdSheets.set(node,true);
      scannedSheetTree=-1;
    }
    return node;
  }
  // The types the HTML standard runs. `nomodule` marks a script for browsers without modules.
  const scriptType=/^(?:(?:text|application)\/(?:x-)?(?:java|ecma)script|text\/(?:javascript1\.[0-5]|jscript|livescript))$/;
  function isClassic(node){
    const attr=name=>apply(elementGetAttribute,node,[name]);
    if(attr('nomodule')!==null)return false;
    const type=attr('type'),language=attr('language');
    if(type==='' || type===null && !language)return true;
    return scriptType.test(selectors.lower(type===null?'text/'+language:type.trim()));
  }
  // A script with its own text runs as soon as it is in the document.
  function runInlineScripts(){
    for(const [node] of createdScripts){
      if(ownProperty(node.attrs,'src') || !connected(node))continue;
      if(!isClassic(node))continue;
      let source='';
      for(const child of childrenOf(node))if(child.nodeType===3)source+=child.data;
      if(!source)continue;
      createdScripts.delete(node);
      const nonce=apply(elementGetAttribute,node,['nonce']);
      if(!inlineScripts && !inlineNonces.includes(nonce)){events.note('Inline script blocked by CSP');continue;}
      if(source.length>1048576){events.note('Inline script is too large');continue;}
      const outer=runningDynamicScript;runningDynamicScript=node;
      try{evaluateScript(source);}
      catch(error){events.reportError(error,'Script');}
      finally{runningDynamicScript=outer;}
    }
  }
  // Module scripts a script created: addresses for the module graph, then what waits for it.
  const queuedModules=new PrivateMap(),activeModules=new PrivateMap(),promiseThen=Promise.prototype.then;
  let moduleSequence=0;
  function queueModule(node){
    const attr=name=>apply(elementGetAttribute,node,[name]);
    let address=null;
    try{address=new URLInterface(attr('src'),baseAddress(document)).href;}catch{}
    if(address===null || address.length>8192){events.dispatchTrusted(node,new Event('error'));return;}
    const id=++moduleSequence;
    activeModules.set(id,node);
    queuedModules.set(id,{id,address,nonce:attr('nonce'),integrity:attr('integrity')});
  }
  function takeModuleScript(){
    for(const [id,entry] of queuedModules){queuedModules.delete(id);return stringify(entry);}
    return null;
  }
  // An evaluation that throws is an error of the window; the element itself has loaded.
  function finishModuleScript(id,promise,error){
    const node=activeModules.get(id);if(!node)return;
    activeModules.delete(id);
    const report=error=>{events.reportError(error,'Module script');};
    if(promise)apply(promiseThen,promise,[undefined,report]);
    else if(error!==null && error!==undefined)report(error);
    events.dispatchTrusted(node,new Event(promise?'load':'error'));
  }
  function nextDynamicScript(){
    if(scannedScriptTree===treeVersion && scannedScriptAttributes===styleVersion)return scriptCandidate;
    scannedScriptTree=treeVersion;scannedScriptAttributes=styleVersion;scriptCandidate=null;
    for(const [node] of createdScripts){
      if(orderedScript!==null && orderedScripts.get(node))continue;
      const src=apply(elementGetAttribute,node,['src']);
      if(!src || !isClassic(node) && !isModule(node))continue;
      let root=node;
      for(let depth=0;depth<=256 && parentOf(root);depth++)root=parentOf(root);
      if(root!==document)continue;
      scriptCandidate=node;break;
    }
    return scriptCandidate;
  }
  function nextStylesheet(){
    if(scannedSheetTree===treeVersion && scannedSheetAttributes===styleVersion)return sheetCandidate;
    scannedSheetTree=treeVersion;scannedSheetAttributes=styleVersion;sheetCandidate=null;
    for(const [node] of createdSheets){
      const rel=apply(elementGetAttribute,node,['rel'])??'';
      if(!apply(elementGetAttribute,node,['href']) || !/(^|[\t\n\f\r ])stylesheet([\t\n\f\r ]|$)/.test(selectors.lower(rel)))continue;
      let root=node;
      for(let depth=0;depth<=256 && parentOf(root);depth++)root=parentOf(root);
      if(root!==document)continue;
      sheetCandidate=node;break;
    }
    return sheetCandidate;
  }
  function takeStylesheet(){
    const node=nextStylesheet();
    if(!node)return null;
    createdSheets.delete(node);scannedSheetTree=-1;
    const id=xhr.reserveRequest();
    if(id===null){
      createdSheets.clear();
      events.dispatchTrusted(node,new Event('error'));
      return null;
    }
    const attr=name=>apply(elementGetAttribute,node,[name]);
    const crossOrigin=attr('crossorigin'),href=attr('href');
    activeSheets.set(id,{node,href});
    const base=baseCandidate();
    return {id,method:'GET',target:href,base,document_url:base===null?null:locations.location.href,headers:{},body:null,
      timeout_ms:0,interactive:false,
      allow_cors:crossOrigin!==null && selectors.lower(crossOrigin)!=='use-credentials',
      stylesheet:{nonce:attr('nonce'),integrity:attr('integrity')}};
  }
  const isModule=node=>selectors.lower(apply(elementGetAttribute,node,['type'])??'')==='module';
  function takeDynamicScript(){
    let node;
    for(;;){
      node=nextDynamicScript();
      if(!node)return null;
      createdScripts.delete(node);scannedScriptTree=-1;
      if(!isModule(node))break;
      queueModule(node);
    }
    const id=xhr.reserveRequest();
    if(id===null){
      createdScripts.clear();
      events.dispatchTrusted(node,new Event('error'));
      return null;
    }
    const attr=name=>apply(elementGetAttribute,node,[name]);
    const crossOrigin=attr('crossorigin');
    activeDynamicScripts.set(id,node);if(orderedScripts.get(node))orderedScript=node;
    const base=baseCandidate();
    return {id,method:'GET',target:attr('src'),base,document_url:base===null?null:locations.location.href,headers:{},body:null,
      timeout_ms:0,interactive:false,
      allow_cors:crossOrigin!==null && selectors.lower(crossOrigin)!=='use-credentials',
      script:{nonce:attr('nonce'),integrity:attr('integrity'),allow_embedding:crossOrigin===null}};
  }
  // Adopted sheets are drawn from a style element that exists in the snapshot only: at the end of
  // the head, or before the content of a shadow root.
  const adoptedStyles=new PrivateWeakMap(),adoptedRoots=new PrivateWeakMap(),adoptedFrom=new PrivateWeakMap();
  function withAdopted(node,children,shadowRoot){
    const root=shadowRoot??(node.tag==='head' && rootOf(node)===document?document:null);
    const sheets=root?styleSheets.adoptedSheets(root):[];
    if(!sheets.length)return children;
    let styles=adoptedStyles.get(root);
    if(!styles){styles=new PrivateMap();adoptedStyles.set(root,styles);}
    const list=[],push=value=>defineProperty(list,list.length,{value});
    if(!shadowRoot)for(let i=0;i<children.length;i++)push(children[i]);
    for(let i=0;i<sheets.length;i++){
      let style=styles.get(sheets[i]);
      if(!style){style=makeNode({tag:'style'},document);styles.set(sheets[i],style);adoptedRoots.set(style,root);adoptedFrom.set(style,sheets[i]);}
      push(style);
    }
    if(shadowRoot)for(let i=0;i<children.length;i++)push(children[i]);
    return list;
  }
  // Components share their sheets, so a snapshot holds the text of each once.
  let snapshotSheets=null;
  let snapshotFrames=null,snapshotDepth=0,snapshotRows=0,projection=null;
  // Roles that tell a reader to press the element, wherever the listener that hears it is.
  const controlRoles={__proto__:null,button:1,link:1,tab:1,menuitem:1,menuitemcheckbox:1,menuitemradio:1,option:1,checkbox:1,radio:1,switch:1,treeitem:1};
  const controlRole=node=>{const role=node.attrs.role;return typeof role==='string' && role.length<=32 && controlRoles[selectors.lower(role)]===1;};
  function serializeSnapshot(restart,batchSize){
    const push=(list,value)=>defineProperty(list,list.length,{value,writable:true,configurable:true,enumerable:true});
    function enter(node,hidden){
      // A listener anywhere on the event path can distinguish links with
      // identical hrefs by their target, including delegated handlers.
      const root=projection?.get(node)?.root;
      const click=(snapshotDepth?snapshotFrames[snapshotDepth-1].click:events.hasClick(globalThis)) || events.hasClick(node) || !!root && events.hasClick(root);
      if(snapshotDepth===snapshotFrames.length){
        push(snapshotFrames,{node,nextChild:0,hidden,click});
      }else{
        const frame=snapshotFrames[snapshotDepth];
        frame.node=node;frame.nextChild=0;frame.hidden=hidden;frame.click=click;
      }
      snapshotDepth++;
    }
    if(restart){
      snapshotFrames=[];
      snapshotDepth=0;
      snapshotRows=0;
      projection=shadow.projection(document);
      snapshotSheets=new PrivateMap();
      enter(document,false);
    }
    if(!snapshotDepth){
      snapshotFrames=null;projection=null;snapshotSheets=null;
      return null;
    }
    const rows=[];
    defineProperty(rows,'toJSON',{value:undefined});
    let visited=0;
    while(snapshotDepth && visited<batchSize){
      const frame=snapshotFrames[snapshotDepth-1],node=frame.node;
      const view=projection?.get(node),replacement=view && ownProperty(view,'tag')?view.tag:null;
      const children=withAdopted(node,view?.children??childrenOf(node),view?.root),content=templates.get(node);
      const adopter=adoptedRoots.get(node);
      const adoptedSheet=adoptedFrom.get(node),shared=adoptedSheet?snapshotSheets.get(adoptedSheet):undefined;
      const inserted=adoptedSheet?shared===undefined || shared===ids.get(node)?styleSheets.sheetText(adoptedSheet):'':!replacement && node.tag==='style' && !frame.hidden?styleSheets.override(node):null;
      const hiddenChildren=frame.hidden || node.tag==='script' || inserted!==null;
      if(frame.nextChild===0){
        visited++;
        if(snapshotDepth>257 || ++snapshotRows>50000)throw new RangeError('Mutated DOM exceeds limits');
        if(!frame.hidden){
          const name=elementNames.get(node),row=createObject(null),data=createObject(null);
          row.child_count=inserted!==null?1:hiddenChildren?0:children.length;row.node=data;
          if(projection && name)data.shadow_scope=projection.scope(adopter??node);
          data.node_id=ids.get(node);data.tag=node.tag;data.namespace=name?.namespaceURI??null;data.prefix=name?.prefix??null;
          data.text=name?'':node.text;
          if(name && (node.tag==='a' && node.attrs.href!==undefined?frame.click:events.hasClick(node) || frame.click && controlRole(node) || snapshotDepth===2 && frame.click))data.clickable=true;
          // A script waits to hear that this picture is here.
          if(node.tag==='img' && events.awaitsLoad(node) && !pictureState(node))data.awaited=true;
          data.attrs=node.attrs;data.attribute_namespaces=attributeNamespaces.get(node);
          if(adoptedSheet){
            if(shared===undefined)snapshotSheets.set(adoptedSheet,data.node_id);
            else data.attrs=assignObject(createObject(null),{'data-metis-same':shared+''});
          }
          if(node.tag==='base'){
            const href=layoutBase(node);
            if(href!==null)data.attrs=assignObject(createObject(null),node.attrs,{href});
          }
          if(node.tag==='option' && choiceState.has(node)){
            data.attrs=assignObject(createObject(null),node.attrs);
            if(choiceState.get(node))data.attrs.selected='';
            else delete data.attrs.selected;
          }
          if(node.tag==='select' && noSelection.get(node)){
            data.attrs=assignObject(createObject(null),node.attrs);
            data.attrs['data-metis-no-selection']='';
          }
          if(node.attrs.popover!==undefined || node.attrs['data-metis-popover']!==undefined){
            data.attrs=assignObject(createObject(null),data.attrs);
            if(popovers.isOpen(node))data.attrs['data-metis-popover']='';
            else delete data.attrs['data-metis-popover'];
          }
          if(replacement){
            const shown=data.attrs;
            data.tag=replacement;data.namespace=null;data.prefix=null;
            data.attrs=createObject(null);data.attribute_namespaces=undefined;
            // Retain presentation and accessibility hints without associating
            // a shadow control with a light DOM form in the flattened markup.
            if(replacement!=='#comment'){
              for(const key of ['hidden','disabled','class','id','style','part','slot','title','aria-label','aria-hidden','popover','data-metis-popover'])
                if(ownProperty(shown,key))data.attrs[key]=shown[key];
              if(replacement==='button')data.attrs.type='button';
            }
          }
          push(rows,row);
          if(inserted!==null){
            snapshotRows++;
            push(rows,{node:{tag:'#text',text:inserted},child_count:0});
          }
        }
      }
      const index=frame.nextChild++;
      if(index<children.length)enter(children[index],hiddenChildren);
      else if(index===children.length && content!==undefined)enter(content,true);
      else{frame.node=null;snapshotDepth--;}
    }
    return stringify(rows);
  }
  let lastScheduledTimer=0;
  function startTimerTurn(time=now){
    now=time;
    lastScheduledTimer=id;
  }
  function runDueTimer(){
    for(const [token,timer] of timers){
      // Timers queued by a callback belong to a later event-loop turn.
      if(token>lastScheduledTimer)break;
      if(!(timer.due<=now))continue;
      timers.delete(token);
      if(timer.interval)timers.set(token,{...timer,due:now+timer.interval});
      try{apply(timer.callback,globalThis,timer.args);}
      catch(error){events.reportError(error,'Timer callback');}
      return true;
    }
    return false;
  }
  function ready(time){
    if(messaging.pending())return true;
    for(const [,timer] of timers)if(timer.due<=time)return true;
    return false;
  }
  let lastUse=-Infinity;
  installPlatform({
    DOMException,events,lists,string:domString,lower:selectors.lower,isHTML,HTML:HTML_NS,collect:collectElements,fail,tokens:tokensOf,
    pictureState,note:events.note,stateChanged:()=>{styleVersion++;restyleAll();},classes:htmlElements.classes,origin:locationParts.origin,secure:secureContext,active:()=>now-lastUse<5000,
    resolveURL:(node,value)=>resolveReflectedURL(node,value,false),
    blobs:{
      publish(blob,origin){if(blob===null || typeof blob!=='object' || !blobs.bytes(blob))throw new TypeError('createObjectURL requires a Blob');return blobs.publish(blob,origin);},
      revoke:blobs.revoke,
    },
    controls:{
      firstValue:node=>firstValues.has(node)?firstValues.get(node)??'':isHTML(node,'textarea','output')?node.textContent:node.attrs.value??'',
      restore:{
        default(node,value){firstValues.set(node,value);},
        control(node){
          if(isHTML(node,'select')){
            for(const option of collectElements(node,child=>isHTML(child,'option')))setChoice(option,ownProperty(option.attrs,'selected'));
            noSelection.set(node,false);
          }else if(isHTML(node,'input') && ['checkbox','radio'].includes(inputType(node))){
            if(firstChecks.has(node))setChecked(node,firstChecks.get(node));
          }else if(isHTML(node,'input','textarea') && firstValues.has(node)){
            const first=firstValues.get(node);
            if(first===null && isHTML(node,'input')){htmlElements.valueChanged(node,'');apply(elementRemoveAttribute,node,['value']);}
            else apply(nativeValue.set,node,[first??'']);
          }
        },
      },
    },
    writeBefore(script,markup){
      const parent=parentOf(script),fragment=fragments.parseAt(parent,markup);
      for(const node of collectElements(fragment,child=>isHTML(child,'script')))rememberScript(node);
      const body=document.body;
      if(isHTML(parent,'head') && body){
        // The first thing that is not for the head opens the body, with all that follows it.
        const written=childrenOf(fragment).slice(),forHead=node=>node.nodeType===8 || node.nodeType===3 && !/[^\t\n\f\r ]/.test(node.text) ||
          isHTML(node,'base','link','meta','noscript','script','style','template','title');
        const first=written.findIndex(node=>!forHead(node));
        if(first>=0){
          if(bodyStart===undefined || bodyStart && parentOf(bodyStart)!==body)bodyStart=childrenOf(body)[0]??null;
          for(let i=first;i<written.length;i++)apply(insertNode,body,[written[i],bodyStart]);
        }
      }
      if(childrenOf(fragment).length)apply(insertNode,parent,[fragment,script]);
    },
  },globalThis,document);
  ProgressEventInterface=globalThis.ProgressEvent;XMLParser=globalThis.DOMParser;
  // Record built-in prototypes before the first page script. A class instance
  // can be copied as data, but an unsupported built-in must not become {}.
  for(const name of Object.getOwnPropertyNames(globalThis)){
    const type=Object.getOwnPropertyDescriptor(globalThis,name)?.value;
    if(typeof type!=='function' || type===Object)continue;
    const prototype=Object.getOwnPropertyDescriptor(type,'prototype')?.value;
    if(prototype && typeof prototype==='object')platformPrototypes.add(prototype);
  }
  let outboundScriptHttp=null;
  const settled=Promise.prototype.then;
  // What a blank frame shares with this window, taken before page scripts can replace it.
  // Each of these works the same whichever realm calls it.
  frameGlobals=['navigator','clientInformation','Navigator','performance','console','crypto','Crypto','CryptoKey','SubtleCrypto','isSecureContext',
    'setTimeout','clearTimeout','setInterval','clearInterval','requestAnimationFrame','cancelAnimationFrame','queueMicrotask']
    .flatMap(name=>{const descriptor=Object.getOwnPropertyDescriptor(globalThis,name);return descriptor?[[name,descriptor]]:[];});
  return {
    scriptState,
    // A module fails in the promise of its evaluation, at once or after an `await`.
    watchModule(promise,label){apply(settled,promise,[undefined,error=>{events.reportError(error,label);}]);},
    scriptEvent(slot,type){
      const node=initialScripts.get(slot);
      if(node)events.dispatchTrusted(node,new Event(type));
    },
    interactive,
    viewport(columns,rows){
      const changed=media.update(columns,rows);
      if(changed){moves=0;viewportObservers.changed();viewportObservers.moved();}
      return changed;
    },
    // Where the layout put every element. A page that answers each layout with another change of
    // size is told 16 times in five seconds, or until the reader does something.
    placed(list){
      places=list;placedAt=treeVersion+styleVersion;
      if(now-movesSince>=5000){moves=0;movesSince=now;}
      moves++;viewportObservers.changed();viewportObservers.moved();
    },
    scrolled(row){
      if(!places)return false;
      const first=!reading;reading=true;
      if(row===scrolledTo && !first)return false;
      const same=row===scrolledTo;
      scrolledTo=row;moves=0;viewportObservers.moved();
      if(same)return true;
      if(events.followsScroll())events.dispatchTrusted(document,new Event('scroll',{bubbles:true}));
      return true;
    },
    followsScroll:()=>!!places && (events.followsScroll() || viewportObservers.follows()),
    focused(){return focusedElement && focusable(focusedElement)?ids.get(focusedElement):null;},
    importStub:imports.stub,settleImport:imports.settle,failImport:imports.fail,
    takeScriptHttp(){
      outboundScriptHttp??=xhr.take()??takeDynamicScript()??takeStylesheet()??takeMediaProbe();
      return stringify(outboundScriptHttp);
    },
    acknowledgeScriptHttp(){outboundScriptHttp=null;},
    takeModuleScript,finishModuleScript,
    startStylesheet(id){
      const sheet=activeSheets.get(id);if(!sheet)return null;
      activeSheets.delete(id);runningSheet=sheet.node;return sheet.href;
    },
    finishStylesheet(type){
      const node=runningSheet;runningSheet=null;
      events.dispatchTrusted(node,new Event(type));
    },
    startDynamicScript(id){
      const node=activeDynamicScripts.get(id);if(!node)return false;
      runningDynamicScript=node;activeDynamicScripts.delete(id);return true;
    },
    finishDynamicScript(type){
      const node=runningDynamicScript;runningDynamicScript=null;
      if(orderedScript===node){orderedScript=null;scannedScriptTree=-1;}
      events.dispatchTrusted(node,new Event(type));
    },
    completeScriptHttp(encoded,bytes,decoded){const result=JSON.parse(encoded);result.bytes=bytes??null;result.decoded=decoded??null;if(!completeMediaProbe(result))xhr.complete(result);},
    refreshLocal(entries,source,cleared,databases){storage.refresh(entries,source,cleared);idb.refresh(databases);},
    runStorageTask:storage.tick,
    runDatabaseTask:idb.tick,
    takeStorage(){return storage.take(idb.take(),cookies.take());},
    setCookies:cookies.set,
    takeSockets(){const actions=sockets.take();return actions?stringify(actions):null;},
    socketEvents(text){sockets.deliver(JSON.parse(text));},
    takeNavigation(){return stringify(sessionHistory.takeNavigation() ?? locations.takeNavigation());},
    addFrameRealm(view){spareFrames[spareFrameCount++]=view;},
    commitLocation(encoded,kind){sessionHistory.commit(JSON.parse(encoded),JSON.parse(kind));},
    setField(id,value,checked){
      const node=nodeById(id);
      if(!node)throw new Error('Unknown field');
      const changed=apply(nativeValue.get,node,[])!==value || (checked!=null && checkedOf(node)!==checked);
      apply(nativeValue.set,node,[value]);
      if(checked!=null)setChecked(node,checked);
      return changed;
    },
    editControl(id,kind,value){
      xhr.activate();lastUse=now;moves=0;
      return controls.edit(nodeById(id),kind,value);
    },
    pictureArrived(id,width,height){
      const node=nodeById(id);
      if(!node || node.tag!=='img' || pictureState(node))return;
      pictures.set(node,{key:pictureKey(node),width,height});
      styleVersion++;
      events.dispatchTrusted(node,new Event(width && height?'load':'error'));
    },
    press(id,type){
      const node=nodeById(id);if(!node)throw new Error('Unknown event target');
      xhr.activate();lastUse=now;moves=0;
      pressStep(node,type);
    },
    event(id,type,value){
      if(type==='escape')return pressEscape();
      const node=nodeById(id);if(!node)throw new Error('Unknown event target');
      xhr.activate();lastUse=now;moves=0;
      const given=value!==null && value!==undefined;
      // A submit names the button that caused it, not a value.
      const submitter=type==='submit' && given?nodeById(Number(value))??null:null;
      if(given && type!=='submit')node.value=value;
      const kept=pointer?.node===node && pointer.kept;pointer=null;
      if(type==='click' && !kept && focusable(node))changeFocus(node);
      const event=type==='click'
        ? pointerEvent(node,type,false)
        : type==='submit' ? new SubmitEvent(type,{bubbles:true,cancelable:true,submitter})
        : new Event(type,{bubbles:true});
      if(type==='click')popovers.dismiss(node);
      const allowed=events.dispatchTrusted(node,event);
      if(allowed && type==='click' && isHTML(node,'button','input'))popovers.press(node);
      if(allowed && type==='click' && isHTML(node,'summary'))activate(node,node);
      if(allowed && type==='submit' && closesDialog(node,submitter))return true;
      if(allowed && type==='click' && isSubmitter(node)){
        const form=formOf(node);
        if(form && selectors.lower(node.attrs.formmethod??form.attrs.method??'')==='dialog'){activate(node,node);return true;}
      }
      return !allowed;
    },
    contentLoaded(){
      initialScripts.clear();
      scheduling.stage('domContentLoadedEventStart');
      events.dispatchTrusted(document,new Event('DOMContentLoaded',{bubbles:true}));
      scheduling.stage('domContentLoadedEventEnd');
    },
    complete(){
      documentData(document).readyState='complete';scheduling.stage('domComplete');
      events.dispatchTrusted(document,new Event('readystatechange'));
      scheduling.stage('loadEventStart');
      events.dispatchTrusted(globalThis,new Event('load'));
      scheduling.stage('loadEventEnd');
    },
    startTimerTurn,
    runDueTimer,
    ready,
    startFrame(){viewportObservers.frame();return scheduling.startFrame();},
    runFrameCallback:scheduling.runFrameCallback,
    runMessageTask:messaging.tick,
    runHistoryTask:sessionHistory.tick,
    tick(time,messageTask=true){
      startTimerTurn(time);
      for(let i=0;i<8 && runDueTimer();i++){}
      viewportObservers.frame();
      scheduling.tick();
      if(messageTask){messaging.tick();sessionHistory.tick();}
      return timers.size;
    },
    promiseRejection(promise,reason,handled){
      if(events.promiseRejection(promise,reason,handled))writeConsole('error',['Uncaught (in promise)',reason]);
    },
    emitScriptError(error,message){return events.emitError(error,message);},
    // Joined by hand: a page's `Array.prototype.toJSON` must not break diagnostics.
    takeErrors(){const list=events.takeErrors();let out='';for(let i=0;i<list.length;i++)out+=list[i]+'\u0000';return out;},
    takeConsole(){const lines=consoleLines;consoleLines='';return lines;},
    pending(){return idb.pending() || storage.pending() || timers.size>0 || viewportObservers.pending() || mutations.pending() || locations.pending() || xhr.pending() || sockets.pending() || activeDynamicScripts.size>0 || !!nextDynamicScript() || queuedModules.size>0 || activeSheets.size>0 || !!nextStylesheet() || pendingMedia.size>0 || !!activeMedia || sessionHistory.pending() || scheduling.pending() || messaging.pending();},
    domVersion:()=>treeVersion+styleVersion+events.clickVersion(),
    serialize:serializeSnapshot
  };
})
