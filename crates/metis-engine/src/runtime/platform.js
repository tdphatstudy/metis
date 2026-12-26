// Window, document and element members that rest on the ones built in dom.js. They run before
// any page script, so what they capture here is the platform's own.
((env, window, document) => {
  'use strict';
  const {DOMException,events,lists,string,lower,isHTML,HTML,collect,fail,tokens,controls,note,classes}=env;
  const define=Object.defineProperty,apply=Reflect.apply,own=Object.getOwnPropertyDescriptor;
  const {Event,UIEvent,MouseEvent,EventTarget,dispatchTrusted}=events;
  const getter=(target,name,get,set)=>define(target,name,{get,set,enumerable:true,configurable:true});
  const collection=(target,name,entries)=>getter(target,name,function(){return lists.keep(this,name,lists.HTMLCollection,()=>entries(this));});
  const method=(target,name,value)=>define(target,name,{value,writable:true,enumerable:true,configurable:true});
  const methods=(target,table)=>{for(const name of Object.keys(table))method(target,name,table[name]);};
  const tag=(Type,name=Type.name)=>define(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
  const expose=(name,value)=>define(window,name,{value,writable:true,configurable:true});
  const element=Element.prototype,html=HTMLElement.prototype,page=Document.prototype;
  const read=element.getAttribute,write=element.setAttribute,drop=element.removeAttribute;
  const attr=(node,name)=>apply(read,node,[name]),put=(node,name,value)=>apply(write,node,[name,value]);
  const need=(count,least,name)=>{if(count<least)throw new TypeError(name+' requires '+least+' argument'+(least>1?'s':''));};
  const text=(proto,property,name=property.toLowerCase())=>getter(proto,property,function(){return attr(this,name)??'';},function(value){put(this,name,string(value));});
  const flag=(proto,property,name=property.toLowerCase())=>getter(proto,property,function(){return attr(this,name)!==null;},function(value){if(value)put(this,name,'');else apply(drop,this,[name]);});
  const number=(proto,property,fallback,least=0,name=property.toLowerCase())=>getter(proto,property,function(){
    const value=/^[\t\n\f\r ]*([+-]?\d+)/.exec(attr(this,name)??'');
    return value && +value[1]>=least && +value[1]<=2147483647?+value[1]:fallback;
  },function(value){put(this,name,string(value|0));});
  const choice=(proto,property,values,missing,invalid=missing,name=property.toLowerCase())=>getter(proto,property,function(){
    const value=attr(this,name);
    return value===null?missing:values.includes(lower(value))?lower(value):invalid;
  },function(value){put(this,name,string(value));});
  const link=(proto,property,name=property.toLowerCase())=>getter(proto,property,function(){
    const value=attr(this,name);
    return value===null || value===''?name==='action' || name==='formaction'?document.URL:'':env.resolveURL(this,value);
  },function(value){put(this,name,string(value));});
  const type=name=>classes[name].prototype;

  // ARIA and other attributes every element reflects.
  for(const [property,name] of [['role','role'],...'Atomic AutoComplete BrailleLabel BrailleRoleDescription Busy Checked ColCount ColIndex ColIndexText ColSpan Current Description Disabled Expanded HasPopup Hidden Invalid KeyShortcuts Label Level Live Modal MultiLine MultiSelectable Orientation Placeholder PosInSet Pressed ReadOnly Relevant Required RoleDescription RowCount RowIndex RowIndexText RowSpan Selected SetSize Sort ValueMax ValueMin ValueNow ValueText'.split(' ').map(name=>['aria'+name,'aria-'+name.toLowerCase()])])
    getter(element,property,function(){return attr(this,name);},function(value){if(value===null || value===undefined)apply(drop,this,[name]);else put(this,name,string(value));});
  for(const [Type,property,name] of [[element,'part','part'],[type('HTMLAnchorElement'),'relList','rel'],[type('HTMLAreaElement'),'relList','rel'],[type('HTMLLinkElement'),'relList','rel'],[type('HTMLFormElement'),'relList','rel'],[type('HTMLIFrameElement'),'sandbox','sandbox'],[type('HTMLOutputElement'),'htmlFor','for']])
    getter(Type,property,function(){return tokens(this,name);},function(value){put(this,name,string(value));});
  methods(element,{
    webkitMatchesSelector:element.matches,
    async requestFullscreen(){throw new TypeError('Fullscreen is not available');},
    requestPointerLock(){return Promise.reject(new DOMException('Pointer lock is not available','NotSupportedError'));},
    getElementsByTagNameNS(namespace,name){need(arguments.length,2,'getElementsByTagNameNS');return named(this,namespace,name);},
    checkVisibility(options){
      if(!this.isConnected)return false;
      for(let node=this;node instanceof Element;node=node.parentNode ?? null)if(getComputedStyle(node).display==='none')return false;
      if((options?.visibilityProperty || options?.checkVisibilityCSS) && getComputedStyle(this).visibility!=='visible')return false;
      if(options?.opacityProperty || options?.checkOpacity)for(let node=this;node instanceof Element;node=node.parentNode)if(getComputedStyle(node).opacity==='0')return false;
      return true;
    },
    setHTMLUnsafe(value){this.innerHTML=value;},
    computedStyleMap(){const style=getComputedStyle(this);return {get:name=>({toString:()=>style.getPropertyValue(name),value:style.getPropertyValue(name)}),has:name=>style.getPropertyValue(name)!==''};},
  });
  function named(root,namespace,name){
    namespace=namespace===''?null:namespace;name=string(name);
    return lists.live(lists.HTMLCollection,()=>[...root.getElementsByTagName('*')].filter(node=>(namespace==='*' || node.namespaceURI===namespace) && (name==='*' || node.localName===name)));
  }
  const node=Node.prototype;
  methods(node,{
    normalize(){
      let previous=null;
      for(const child of [...this.childNodes]){
        if(child.nodeType!==3){previous=null;child.normalize();continue;}
        if(!child.data){child.remove();continue;}
        if(previous){previous.appendData(child.data);child.remove();}else previous=child;
      }
    },
    lookupNamespaceURI(prefix=null){
      prefix=prefix===''?null:prefix;
      for(let at=this.nodeType===9?this.documentElement:this.nodeType===1?this:this.parentElement;at;at=at.parentElement){
        if(at.namespaceURI!==null && at.prefix===prefix)return at.namespaceURI;
        const value=attr(at,prefix===null?'xmlns':'xmlns:'+prefix);
        if(value!==null)return value || null;
      }
      return null;
    },
    lookupPrefix(namespace){
      if(!namespace)return null;
      for(let at=this.nodeType===9?this.documentElement:this.nodeType===1?this:this.parentElement;at;at=at.parentElement)if(at.namespaceURI===namespace && at.prefix!==null)return at.prefix;
      return null;
    },
    isDefaultNamespace(namespace){return this.lookupNamespaceURI(null)===(namespace || null);},
  });

  // Attributes of HTML elements.
  const focusTags=['a','area','button','input','select','textarea','iframe','summary'];
  getter(html,'tabIndex',function(){
    const value=/^[\t\n\f\r ]*([+-]?\d+)/.exec(attr(this,'tabindex')??'');
    if(value)return +value[1];
    return isHTML(this,...focusTags) && (!isHTML(this,'a','area') || attr(this,'href')!==null)?0:-1;
  },function(value){put(this,'tabindex',string(value|0));});
  flag(html,'autofocus');flag(html,'inert');text(html,'nonce');text(html,'autocapitalize');
  choice(html,'enterKeyHint',['enter','done','go','next','previous','search','send'],'');
  choice(html,'inputMode',['none','text','tel','url','email','numeric','decimal','search'],'');
  getter(html,'draggable',function(){const value=lower(attr(this,'draggable')??'');return value==='true' || value!=='false' && (isHTML(this,'img') || isHTML(this,'a') && attr(this,'href')!==null);},function(value){put(this,'draggable',String(!!value));});
  getter(html,'spellcheck',function(){return lower(attr(this,'spellcheck')??'')!=='false';},function(value){put(this,'spellcheck',String(!!value));});
  getter(html,'translate',function(){for(let at=this;at;at=at.parentElement){const value=attr(at,'translate');if(value!==null)return lower(value)!=='no';}return true;},function(value){put(this,'translate',value?'yes':'no');});
  getter(html,'contentEditable',function(){const value=attr(this,'contenteditable');return value===null?'inherit':value==='' || lower(value)==='true'?'true':['false','plaintext-only'].includes(lower(value))?lower(value):'inherit';},function(value){
    value=lower(string(value));
    if(value==='inherit')apply(drop,this,['contenteditable']);
    else if(['true','false','plaintext-only'].includes(value))put(this,'contenteditable',value);
    else fail('SyntaxError');
  });
  getter(html,'isContentEditable',function(){for(let at=this;at;at=at.parentElement){const value=at.contentEditable;if(value && value!=='inherit')return value!=='false';}return false;});
  getter(html,'outerText',function(){return this.innerText;},function(value){this.replaceWith(document.createTextNode(string(value)));});
  for(const [name,list] of Object.entries({
    HTMLInputElement:'autocomplete dirName formTarget formEnctype',HTMLTextAreaElement:'autocomplete dirName wrap',HTMLSelectElement:'autocomplete',
    HTMLButtonElement:'value formTarget',HTMLFormElement:'autocomplete',HTMLAnchorElement:'ping referrerPolicy',HTMLIFrameElement:'srcdoc referrerPolicy',
    HTMLImageElement:'referrerPolicy',HTMLScriptElement:'charset event referrerPolicy',HTMLLinkElement:'as referrerPolicy imageSrcset imageSizes',HTMLTrackElement:'kind',
  }))for(const property of list.split(' '))text(type(name),property);
  flag(type('HTMLIFrameElement'),'allowFullscreen');flag(type('HTMLVideoElement'),'playsInline');
  for(const name of ['HTMLImageElement','HTMLIFrameElement'])choice(type(name),'loading',['lazy','eager'],'eager');
  choice(type('HTMLImageElement'),'decoding',['sync','async','auto'],'auto');
  for(const name of ['HTMLImageElement','HTMLScriptElement','HTMLLinkElement'])choice(type(name),'fetchPriority',['high','low','auto'],'auto');
  link(type('HTMLIFrameElement'),'src');link(type('HTMLVideoElement'),'poster');link(type('HTMLFormElement'),'action');
  link(type('HTMLButtonElement'),'formAction');link(type('HTMLInputElement'),'formAction');link(type('HTMLInputElement'),'src');link(type('HTMLEmbedElement'),'src');link(type('HTMLTrackElement'),'src');
  for(const name of ['HTMLFormElement'])choice(type(name),'method',['get','post','dialog'],'get');
  for(const name of ['HTMLButtonElement','HTMLInputElement'])choice(type(name),'formMethod',['get','post','dialog'],'','get');
  for(const property of ['enctype','encoding'])choice(type('HTMLFormElement'),property,['application/x-www-form-urlencoded','multipart/form-data','text/plain'],'application/x-www-form-urlencoded','application/x-www-form-urlencoded','enctype');
  for(const name of ['HTMLInputElement','HTMLTextAreaElement']){number(type(name),'maxLength',-1);number(type(name),'minLength',-1);}
  number(type('HTMLInputElement'),'size',20,1);number(type('HTMLSelectElement'),'size',0);
  number(type('HTMLTextAreaElement'),'rows',2,1);number(type('HTMLTextAreaElement'),'cols',20,1);
  number(type('HTMLOListElement'),'start',1,-2147483648);number(type('HTMLLIElement'),'value',0,-2147483648);
  number(type('HTMLTableCellElement'),'colSpan',1,1);number(type('HTMLTableCellElement'),'rowSpan',1);number(type('HTMLTableColElement'),'span',1,1);

  // A picture is loaded for the terminal when it comes near the view. A page that listens for
  // it learns its size then, as in any browser; until then the picture is not complete.
  const picture=type('HTMLImageElement');
  getter(picture,'complete',function(){return !attr(this,'src') && !attr(this,'srcset') || !!env.pictureState(this);});
  getter(picture,'currentSrc',function(){return this.src;});
  getter(picture,'naturalWidth',function(){return env.pictureState(this)?.width??0;});
  getter(picture,'naturalHeight',function(){return env.pictureState(this)?.height??0;});
  for(const name of ['x','y'])getter(picture,name,function(){return 0;});
  getter(picture,'crossOrigin',function(){const value=attr(this,'crossorigin');return value===null?null:lower(value)==='use-credentials'?'use-credentials':'anonymous';},function(value){if(value==null)apply(drop,this,['crossorigin']);else put(this,'crossorigin',string(value));});
  method(picture,'decode',function decode(){return this.src?Promise.resolve():Promise.reject(new DOMException('The image has no source','EncodingError'));});
  const media=type('HTMLMediaElement'),emptyRanges=Object.freeze({length:0,start(){fail('IndexSizeError');},end(){fail('IndexSizeError');}});
  for(const name of ['buffered','played','seekable'])getter(media,name,()=>emptyRanges);
  for(const [name,value] of [['currentTime',0],['playbackRate',1],['defaultPlaybackRate',1],['srcObject',null]]){
    const values=new WeakMap();
    getter(media,name,function(){return values.has(this)?values.get(this):value;},function(next){values.set(this,name==='srcObject'?next:Number(next));});
  }
  // Captions: the tracks of a player and the cues that a script adds. No file is loaded for
  // them, so the cues of a <track> stay empty and its state says that nothing was read.
  const secret={},made=(token,name)=>{if(token!==secret)throw new TypeError(`Illegal constructor: ${name}`);};
  const CUES=10000,TRACKS=64,modes=['disabled','hidden','showing'],kinds=['subtitles','captions','descriptions','chapters','metadata'];
  const refill=(list,items)=>{
    for(let at=0;at<items.length;at++)define(list,at,{value:items[at],enumerable:true,configurable:true});
    for(let at=items.length;at<list.length;at++)delete list[at];
    define(list,'length',{value:items.length,configurable:true});
    return list;
  };
  class TextTrackCue extends EventTarget{
    constructor(start,end){super();this.id='';this.startTime=+start;this.endTime=+end;this.pauseOnExit=false;define(this,'track',{value:null,configurable:true,enumerable:true});}
  }
  class VTTCue extends TextTrackCue{
    constructor(start,end,words){
      need(arguments.length,3,'VTTCue');super(start,end);
      Object.assign(this,{text:string(words),region:null,vertical:'',snapToLines:true,line:'auto',lineAlign:'start',position:'auto',positionAlign:'auto',size:100,align:'center'});
    }
    getCueAsHTML(){const part=document.createDocumentFragment();part.append(this.text.replace(/<[^>]*>/g,''));return part;}
  }
  class TextTrackCueList{
    constructor(token){made(token,'TextTrackCueList');refill(this,[]);}
    getCueById(id){id=string(id);return id===''?null:Array.prototype.find.call(this,cue=>cue.id===id)??null;}
  }
  class TextTrack extends EventTarget{
    #kind;#label;#language;#id;#mode;#cues=[];#all=new TextTrackCueList(secret);#active=new TextTrackCueList(secret);
    constructor(token,{kind,label,language,id,mode}){made(token,'TextTrack');super();this.#kind=kind;this.#label=label;this.#language=language;this.#id=id;this.#mode=mode;}
    get kind(){return this.#kind;}get label(){return this.#label;}get language(){return this.#language;}get id(){return this.#id;}
    get inBandMetadataTrackDispatchType(){return '';}
    get mode(){return this.#mode;}set mode(value){value=string(value);if(modes.includes(value))this.#mode=value;}
    get cues(){return this.#mode==='disabled'?null:this.#all;}
    get activeCues(){return this.#mode==='disabled'?null:this.#active;}
    addCue(cue){
      if(!(cue instanceof TextTrackCue))throw new TypeError('addCue requires a cue');
      cue.track?.removeCue(cue);
      if(this.#cues.length>=CUES)throw new DOMException('Too many cues','QuotaExceededError');
      let at=this.#cues.length;while(at && this.#cues[at-1].startTime>cue.startTime)at--;
      this.#cues.splice(at,0,cue);define(cue,'track',{value:this,configurable:true,enumerable:true});refill(this.#all,this.#cues);
    }
    removeCue(cue){
      const at=this.#cues.indexOf(cue);if(at<0)fail('NotFoundError');
      this.#cues.splice(at,1);define(cue,'track',{value:null,configurable:true,enumerable:true});refill(this.#all,this.#cues);
    }
  }
  class TextTrackList extends EventTarget{
    constructor(token){made(token,'TextTrackList');super();refill(this,[]);}
    getTrackById(id){id=string(id);return Array.prototype.find.call(this,track=>track.id===id)??null;}
  }
  for(const Type of [TextTrackCueList,TextTrackList])define(Type.prototype,Symbol.iterator,{value:Array.prototype.values,writable:true,configurable:true});
  for(const Type of [TextTrackCue,VTTCue,TextTrackCueList,TextTrack,TextTrackList]){tag(Type);expose(Type.name,Type);}
  const trackOf=new WeakMap(),trackLists=new WeakMap(),added=new WeakMap();
  const trackFor=node=>{
    if(!trackOf.has(node)){
      const kind=lower(attr(node,'kind')??'subtitles');
      trackOf.set(node,new TextTrack(secret,{kind:kinds.includes(kind)?kind:'metadata',label:attr(node,'label')??'',language:attr(node,'srclang')??'',id:attr(node,'id')??'',mode:attr(node,'default')===null?'disabled':'showing'}));
    }
    return trackOf.get(node);
  };
  getter(type('HTMLTrackElement'),'track',function(){return trackFor(this);});
  getter(type('HTMLTrackElement'),'readyState',()=>0);
  'NONE LOADING LOADED ERROR'.split(' ').forEach((name,index)=>{define(type('HTMLTrackElement'),name,{value:index,enumerable:true});define(classes.HTMLTrackElement,name,{value:index,enumerable:true});});
  getter(media,'textTracks',function(){
    if(!trackLists.has(this))trackLists.set(this,new TextTrackList(secret));
    return refill(trackLists.get(this),[...children(this,'track').slice(0,TRACKS).map(trackFor),...added.get(this)??[]]);
  });
  method(media,'addTextTrack',function addTextTrack(kind,label='',language=''){
    need(arguments.length,1,'addTextTrack');kind=string(kind);
    if(!kinds.includes(kind))throw new TypeError('Unknown kind of text track');
    const own=added.get(this)??[];if(own.length>=TRACKS)throw new DOMException('Too many tracks','QuotaExceededError');
    const track=new TextTrack(secret,{kind,label:string(label),language:string(language),id:'',mode:'hidden'});
    own.push(track);added.set(this,own);return track;
  });
  'HAVE_NOTHING HAVE_METADATA HAVE_CURRENT_DATA HAVE_FUTURE_DATA HAVE_ENOUGH_DATA'.split(' ').forEach((name,index)=>{define(media,name,{value:index,enumerable:true});define(classes.HTMLMediaElement,name,{value:index,enumerable:true});});

  // Tables.
  const table=type('HTMLTableElement'),section=type('HTMLTableSectionElement'),row=type('HTMLTableRowElement'),cell=type('HTMLTableCellElement');
  const children=(parent,...names)=>[...parent.children].filter(child=>isHTML(child,...names));
  const rowsOf=owner=>isHTML(owner,'table')?[...children(owner,'thead').flatMap(part=>children(part,'tr')),...[...owner.children].flatMap(part=>isHTML(part,'tr')?[part]:isHTML(part,'tbody')?children(part,'tr'):[]),...children(owner,'tfoot').flatMap(part=>children(part,'tr'))]:children(owner,'tr');
  const place=(length,index)=>{index=index===undefined?-1:index|0;if(index<-1 || index>length)fail('IndexSizeError');return index===-1?length:index;};
  const cut=(list,index)=>{index|=0;if(index===-1)index=list.length-1;else if(index<-1 || index>=list.length)fail('IndexSizeError');list[index]?.remove();};
  collection(table,'rows',rowsOf);collection(section,'rows',rowsOf);
  collection(table,'tBodies',owner=>children(owner,'tbody'));
  for(const [property,name] of [['caption','caption'],['tHead','thead'],['tFoot','tfoot']]){
    const first=owner=>children(owner,name)[0]??null;
    const add=(owner,part)=>{if(name==='caption')owner.prepend(part);else if(name==='tfoot')owner.append(part);else owner.insertBefore(part,[...owner.children].find(child=>!isHTML(child,'caption','colgroup'))??null);return part;};
    getter(table,property,function(){return first(this);},function(value){first(this)?.remove();if(value)add(this,value);});
    const word=property[0].toUpperCase()+property.slice(1);
    method(table,'create'+word,function(){return first(this)??add(this,document.createElement(name));});
    method(table,'delete'+word,function(){first(this)?.remove();});
  }
  methods(table,{
    createTBody(){const body=document.createElement('tbody'),last=children(this,'tbody').at(-1);if(last)last.after(body);else this.append(body);return body;},
    insertRow(index){
      const rows=rowsOf(this),at=place(rows.length,index),added=document.createElement('tr');
      if(rows[at])rows[at].before(added);else if(rows.length)rows.at(-1).after(added);else (children(this,'tbody').at(-1)??this.createTBody()).append(added);
      return added;
    },
    deleteRow(index){need(arguments.length,1,'deleteRow');cut(rowsOf(this),index);},
  });
  methods(section,{
    insertRow(index){const rows=rowsOf(this),at=place(rows.length,index),added=document.createElement('tr');this.insertBefore(added,rows[at]??null);return added;},
    deleteRow(index){need(arguments.length,1,'deleteRow');cut(rowsOf(this),index);},
  });
  const cellsOf=owner=>children(owner,'td','th');
  collection(row,'cells',cellsOf);
  getter(row,'rowIndex',function(){const owner=this.closest('table');return owner?rowsOf(owner).indexOf(this):-1;});
  getter(row,'sectionRowIndex',function(){return this.parentElement?children(this.parentElement,'tr').indexOf(this):-1;});
  methods(row,{
    insertCell(index){const cells=cellsOf(this),at=place(cells.length,index),added=document.createElement('td');this.insertBefore(added,cells[at]??null);return added;},
    deleteCell(index){need(arguments.length,1,'deleteCell');cut(cellsOf(this),index);},
  });
  getter(cell,'cellIndex',function(){return isHTML(this.parentElement,'tr')?cellsOf(this.parentElement).indexOf(this):-1;});

  // Form controls: labels, limits and validation.
  const input=type('HTMLInputElement'),area=type('HTMLTextAreaElement'),select=type('HTMLSelectElement'),form=type('HTMLFormElement');
  const button=type('HTMLButtonElement'),fieldset=type('HTMLFieldSetElement'),output=type('HTMLOutputElement'),label=type('HTMLLabelElement');
  const labelable=node=>isHTML(node,'button','input','meter','output','progress','select','textarea') && !(isHTML(node,'input') && node.type==='hidden');
  const controlOf=node=>{
    const id=attr(node,'for');
    if(id===null)return [...node.querySelectorAll('button,input,meter,output,progress,select,textarea')].find(labelable)??null;
    const found=id?node.getRootNode().querySelector('#'+CSS.escape(id)):null;
    return labelable(found)?found:null;
  };
  getter(label,'control',function(){return controlOf(this);});
  getter(label,'form',function(){return controlOf(this)?.form??null;});
  for(const name of ['HTMLButtonElement','HTMLInputElement','HTMLMeterElement','HTMLOutputElement','HTMLProgressElement','HTMLSelectElement','HTMLTextAreaElement'])
    getter(type(name),'labels',function(){return labelable(this)?lists.keep(this,'labels',lists.NodeList,()=>[...this.getRootNode().querySelectorAll('label')].filter(node=>controlOf(node)===this)):null;});
  getter(input,'list',function(){const id=attr(this,'list');const found=id?this.getRootNode().querySelector('#'+CSS.escape(id)):null;return isHTML(found,'datalist')?found:null;});
  collection(classes.HTMLDataListElement.prototype,'options',owner=>[...owner.querySelectorAll('option')]);
  const mixed=new WeakSet();
  getter(input,'indeterminate',function(){return mixed.has(this);},function(value){if(!!value===mixed.has(this))return;if(value)mixed.add(this);else mixed.delete(this);env.stateChanged();});
  getter(area,'type',()=>'textarea');getter(area,'textLength',function(){return this.value.length;});
  getter(fieldset,'type',()=>'fieldset');collection(fieldset,'elements',owner=>[...owner.querySelectorAll('button,fieldset,input,object,output,select,textarea')]);
  getter(output,'type',()=>'output');getter(output,'value',function(){return this.textContent;},function(value){this.textContent=string(value);});
  for(const name of ['HTMLProgressElement','HTMLMeterElement']){
    const real=(node,key,fallback)=>{const value=parseFloat(attr(node,key)??'');return Number.isFinite(value)?value:fallback;};
    const proto=type(name),progress=name==='HTMLProgressElement';
    for(const [key,fallback] of progress?[['max',1]]:[['min',0],['max',1],['low',0],['high',1],['optimum',0.5]])getter(proto,key,function(){return real(this,key,fallback);},function(value){put(this,key,string(+value));});
    getter(proto,'value',function(){return Math.min(this.max,Math.max(this.min??0,real(this,'value',0)));},function(value){put(this,'value',string(+value));});
    if(progress)getter(proto,'position',function(){return attr(this,'value')===null?-1:this.value/this.max;});
  }
  // The value a control had before anyone changed it.
  const {firstValue,restore}=controls;
  for(const proto of [input,area,output])getter(proto,'defaultValue',function(){return firstValue(this);},function(value){
    value=string(value);const untouched=this.value===firstValue(this);
    restore.default(this,value);if(untouched)this.value=value;
  });
  const DAY=86400000,timed={date:/^\d{4,}-\d\d-\d\d$/,month:/^\d{4,}-\d\d$/,time:/^\d\d:\d\d(?::\d\d(?:\.\d{1,3})?)?$/,'datetime-local':/^\d{4,}-\d\d-\d\d[T ]\d\d:\d\d(?::\d\d(?:\.\d{1,3})?)?$/};
  function numberOf(kind,value){
    if(kind==='number' || kind==='range')return /^-?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(value)?+value:NaN;
    if(!timed[kind]?.test(value))return NaN;
    if(kind==='time')return Date.parse('1970-01-01T'+value+'Z');
    if(kind==='month'){const [year,month]=value.split('-');return (year-1970)*12+(month-1);}
    return Date.parse(kind==='date'?value+'T00:00:00Z':value.replace(' ','T')+'Z');
  }
  function textOf(kind,value){
    if(kind==='number' || kind==='range')return String(value);
    if(kind==='month')return String(1970+Math.floor(value/12)).padStart(4,'0')+'-'+String(((value%12)+12)%12+1).padStart(2,'0');
    const iso=new Date(value).toISOString(),time=iso.slice(11,23).replace(/(?::00)?\.000$/,'');
    return kind==='date'?iso.slice(0,10):kind==='time'?time:iso.slice(0,11)+time;
  }
  const numeric=node=>['number','range','date','month','time','datetime-local'].includes(node.type);
  getter(input,'valueAsNumber',function(){return numeric(this)?numberOf(this.type,this.value):NaN;},function(value){if(!numeric(this))fail('InvalidStateError');value=+value;this.value=value!==value?'':textOf(this.type,value);});
  getter(input,'valueAsDate',function(){
    if(!['date','month','time'].includes(this.type))return null;
    const value=numberOf(this.type,this.value);
    return value!==value?null:this.type==='month'?new Date(Date.UTC(1970+Math.floor(value/12),((value%12)+12)%12)):new Date(value);
  },function(value){
    if(!['date','month','time'].includes(this.type))fail('InvalidStateError');
    this.value=value===null?'':this.type==='month'?value.toISOString().slice(0,7):textOf(this.type,+value);
  });
  const scale={date:DAY,time:1000,'datetime-local':1000};
  const stepOf=node=>{const raw=attr(node,'step');if(raw!==null && lower(raw)==='any')return null;const step=+raw;return (raw!==null && step>0?step:node.type==='time' || node.type==='datetime-local'?60:1)*(scale[node.type]??1);};
  function stepBy(node,count){
    if(!numeric(node))fail('InvalidStateError');
    const step=stepOf(node);if(step===null)fail('InvalidStateError');
    const least=numberOf(node.type,node.min),most=numberOf(node.type,node.max);
    let value=(numberOf(node.type,node.value) || 0)+step*count;
    if(value<least)value=least;if(value>most)value=most;
    node.value=textOf(node.type,+value.toPrecision(15));
  }
  methods(input,{stepUp(count=1){stepBy(this,count|0);},stepDown(count=1){stepBy(this,-(count|0));},showPicker(){}});
  method(select,'showPicker',function showPicker(){});
  for(const proto of [input,area])method(proto,'setRangeText',function setRangeText(replacement,start=this.selectionStart,end=this.selectionEnd,mode='preserve'){
    replacement=string(replacement);start>>>=0;end>>>=0;if(start>end)fail('IndexSizeError');
    const value=this.value,from=Math.min(start,value.length),to=Math.min(end,value.length),after=from+replacement.length;
    let first=this.selectionStart,last=this.selectionEnd;
    this.value=value.slice(0,from)+replacement+value.slice(to);
    if(mode==='select')[first,last]=[from,after];else if(mode==='start')first=last=from;else if(mode==='end')first=last=after;
    else{const move=at=>at>to?at+after-to:at>from?after:at;first=move(first);last=move(last);}
    this.setSelectionRange(first,last);
  });
  const messages=new WeakMap(),states=new WeakMap();
  const flags=['valueMissing','typeMismatch','patternMismatch','tooLong','tooShort','rangeUnderflow','rangeOverflow','stepMismatch','badInput','customError'];
  const words={valueMissing:'Please fill out this field.',typeMismatch:'Please enter a valid value.',patternMismatch:'Please match the requested format.',tooLong:'Please shorten this text.',tooShort:'Please lengthen this text.',rangeUnderflow:'Value is too low.',rangeOverflow:'Value is too high.',stepMismatch:'Please enter a valid step.',badInput:'Please enter a number.'};
  function candidate(node){
    if(node.matches(':disabled') || node.closest('datalist'))return false;
    if(isHTML(node,'input'))return !['hidden','button','reset','image'].includes(node.type) && !node.readOnly;
    if(isHTML(node,'textarea'))return !node.readOnly;
    if(isHTML(node,'button'))return node.type==='submit';
    return isHTML(node,'select');
  }
  function problem(node,kind){
    if(kind==='customError')return !!messages.get(node);
    if(!isHTML(node,'input','select','textarea') || !candidate(node))return false;
    const value=node.value,type=node.type,typed=isHTML(node,'textarea') || isHTML(node,'input') && ['text','search','url','tel','email','password'].includes(type);
    switch(kind){
      case 'valueMissing':
        if(!node.required)return false;
        if(type==='checkbox')return !node.checked;
        if(type==='radio')return !node.checked && !(node.name && [...(node.form??node.getRootNode()).querySelectorAll('input')].some(other=>other.type==='radio' && other.name===node.name && other.checked));
        return value==='';
      case 'typeMismatch':
        if(value==='')return false;
        if(type==='url'){try{new URL(value);return false;}catch{return true;}}
        if(type!=='email')return false;
        return !(node.multiple?value.split(','):[value]).every(part=>/^[a-z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)*$/i.test(part.trim()));
      case 'patternMismatch':{
        const pattern=attr(node,'pattern');
        if(!typed || !isHTML(node,'input') || pattern===null || value==='' || pattern.length>1024 || value.length>4096)return false;
        try{return !new RegExp('^(?:'+pattern+')$','v').test(value);}catch{return false;}
      }
      // Only what a person typed can be too long or too short, and that is not known here.
      case 'tooLong':return false;
      case 'tooShort':return typed && value!=='' && node.minLength>0 && value!==firstValue(node) && value.length<node.minLength;
      case 'badInput':return type==='number' && value!=='' && numberOf(type,value)!==numberOf(type,value);
      default:{
        if(!isHTML(node,'input') || !numeric(node))return false;
        const now=numberOf(type,value),least=numberOf(type,node.min),most=numberOf(type,node.max);
        if(now!==now)return false;
        if(kind==='rangeUnderflow')return now<least;
        if(kind==='rangeOverflow')return now>most;
        const step=stepOf(node);if(step===null)return false;
        const parts=(now-(least===least?least:0))/step;
        return Math.abs(parts-Math.round(parts))>1e-7*Math.max(1,Math.abs(parts));
      }
    }
  }
  class ValidityState{constructor(){throw new TypeError('Illegal constructor');}get valid(){const node=stateNode(this);return !flags.some(kind=>problem(node,kind));}}
  const stateNode=state=>{const node=states.get(state);if(!node)throw new TypeError('Illegal ValidityState invocation');return node;};
  for(const kind of flags)getter(ValidityState.prototype,kind,function(){return problem(stateNode(this),kind);});
  tag(ValidityState);expose('ValidityState',ValidityState);
  const validities=new WeakMap();
  const passes=node=>{
    if(!candidate(node) || !flags.some(kind=>problem(node,kind)))return true;
    dispatchTrusted(node,new Event('invalid',{cancelable:true}));
    return false;
  };
  const tell=node=>{node.focus?.();note('Check this field: '+(node.name || node.id || node.type || 'field')+': '+node.validationMessage);};
  for(const proto of [input,area,select,button,fieldset,output]){
    getter(proto,'willValidate',function(){return candidate(this);});
    getter(proto,'validity',function(){let state=validities.get(this);if(!state){state=Object.create(ValidityState.prototype);states.set(state,this);validities.set(this,state);}return state;});
    getter(proto,'validationMessage',function(){if(!candidate(this))return '';const kind=flags.find(name=>problem(this,name));return kind==='customError'?messages.get(this):kind?words[kind]:'';});
    methods(proto,{
      setCustomValidity(message){need(arguments.length,1,'setCustomValidity');messages.set(this,string(message));},
      checkValidity(){return passes(this);},
      reportValidity(){const good=passes(this);if(!good)tell(this);return good;},
    });
  }
  const failing=owner=>[...owner.elements].filter(node=>typeof node.checkValidity==='function' && !passes(node));
  methods(form,{
    checkValidity(){return !failing(this).length;},
    reportValidity(){const bad=failing(this);if(bad.length)tell(bad[0]);return !bad.length;},
    reset(){if(!isHTML(this,'form'))throw new TypeError('Expected a form');if(dispatchTrusted(this,new Event('reset',{bubbles:true,cancelable:true})))for(const node of this.elements)restore.control(node);},
  });

  // Document.
  collection(page,'links',owner=>[...owner.querySelectorAll('a[href],area[href]')]);
  collection(page,'anchors',owner=>[...owner.querySelectorAll('a[name]')]);
  collection(page,'applets',()=>[]);getter(page,'plugins',function(){return this.embeds;});
  getter(page,'scrollingElement',function(){return this.documentElement;});
  getter(page,'rootElement',function(){const root=this.documentElement;return root?.localName==='svg'?root:null;});
  for(const name of ['charset','inputEncoding'])getter(page,name,function(){return this.characterSet;});
  for(const name of ['fullscreenElement','pointerLockElement','pictureInPictureElement'])getter(page,name,()=>null);
  for(const name of ['fullscreenEnabled','pictureInPictureEnabled','prerendering','wasDiscarded'])getter(page,name,()=>false);
  getter(page,'designMode',()=>'off',()=>{});
  methods(page,{
    hasFocus(){return this===document;},
    getElementsByName(name){need(arguments.length,1,'getElementsByName');name=string(name);return lists.live(lists.NodeList,()=>[...this.querySelectorAll('[name]')].filter(node=>attr(node,'name')===name));},
    getElementsByTagNameNS(namespace,name){need(arguments.length,2,'getElementsByTagNameNS');return named(this,namespace,name);},
    execCommand(){return false;},queryCommandSupported(){return false;},queryCommandEnabled(){return false;},queryCommandState(){return false;},queryCommandValue(){return '';},
    async exitFullscreen(){throw new TypeError('Not in fullscreen');},exitPointerLock(){},
    async hasStorageAccess(){return true;},async requestStorageAccess(){},
    createNodeIterator(root,whatToShow=0xFFFFFFFF,filter=null){need(arguments.length,1,'createNodeIterator');return iterator(root,whatToShow,filter);},
    // A page is complete before its scripts run, so text is placed before the script that wrote it.
    write(...parts){const script=this.currentScript;const markup=parts.map(string).join('');if(script?.parentNode && markup)env.writeBefore(script,markup);else if(markup)note('The page tried to replace itself with document.write; ignored');},
    writeln(...parts){this.write(...parts,'\n');},
    open(){return this;},close(){},
  });
  const iterators=new WeakMap();
  class NodeIterator{
    constructor(){throw new TypeError('Illegal constructor');}
    get root(){return iterators.get(this).root;}
    get whatToShow(){return iterators.get(this).walker.whatToShow;}
    get filter(){return iterators.get(this).filter;}
    get referenceNode(){return iterators.get(this).at;}
    get pointerBeforeReferenceNode(){return iterators.get(this).before;}
    nextNode(){
      const state=iterators.get(this);
      if(state.before && state.shown){state.before=false;return state.at;}
      state.walker.currentNode=state.at;
      const next=state.walker.nextNode();
      if(!next)return null;
      state.at=next;state.before=false;state.shown=true;
      return next;
    }
    previousNode(){
      const state=iterators.get(this);
      if(!state.before){state.before=true;if(state.shown)return state.at;}
      state.walker.currentNode=state.at;
      const previous=state.at===state.root?null:state.walker.previousNode();
      if(!previous || previous===state.root && !state.rootShown)return null;
      state.at=previous;state.shown=true;
      return previous;
    }
    detach(){}
  }
  tag(NodeIterator);expose('NodeIterator',NodeIterator);
  function iterator(root,whatToShow,filter){
    // An iterator has no subtrees to reject: a rejected node is only passed over.
    const accept=filter===null || filter===undefined?null:node=>{const verdict=typeof filter==='function'?filter(node):filter.acceptNode(node);return verdict===2?3:verdict;};
    const walker=document.createTreeWalker(root,whatToShow,accept),result=Object.create(NodeIterator.prototype);
    const rootShown=!!(whatToShow>>>0 & 1<<(root.nodeType-1)) && (!accept || accept(root)===1);
    iterators.set(result,{root,walker,filter,at:root,before:true,shown:rootShown,rootShown});
    return result;
  }
  // Taking the contents of a range apart, as the DOM standard lays it out.
  const spans=Range.prototype,isText=at=>at.nodeType===3 || at.nodeType===4 || at.nodeType===7 || at.nodeType===8;
  const sizeOf=at=>isText(at)?at.length:at.childNodes.length,indexOf=at=>[...at.parentNode.childNodes].indexOf(at);
  const part=(at,from,to)=>{const copy=at.cloneNode(false);copy.data=at.data.slice(from,to);return copy;};
  function pull(range,copy,remove,depth=0){
    if(depth>256)fail('QuotaExceededError');
    const {startContainer:first,startOffset:from,endContainer:last,endOffset:to,commonAncestorContainer:common}=range;
    const result=copy?(first.ownerDocument??first).createDocumentFragment():null;
    if(range.collapsed)return result;
    if(first===last && isText(first)){
      if(copy)result.append(part(first,from,to));
      if(remove)first.replaceData(from,to-from,'');
      return result;
    }
    const childOf=at=>{while(at.parentNode!==common)at=at.parentNode;return at;};
    const head=first.contains(last)?null:childOf(first),tail=last.contains(first)?null:childOf(last);
    const nodes=[...common.childNodes],begin=head?nodes.indexOf(head)+1:from,end=tail?nodes.indexOf(tail):to;
    const whole=nodes.slice(begin,end);
    if(copy && whole.some(at=>at.nodeType===10))fail('HierarchyRequestError');
    let left=first,offset=from;
    if(head){while(left.parentNode && !left.parentNode.contains(last))left=left.parentNode;offset=indexOf(left)+1;left=left.parentNode;}
    const edge=(at,a,aOffset,b,bOffset)=>{
      if(isText(at)){
        if(copy)result.append(part(at,aOffset,bOffset));
        if(remove)at.replaceData(aOffset,bOffset-aOffset,'');
        return;
      }
      const inner=document.createRange();inner.setStart(a,aOffset);inner.setEnd(b,bOffset);
      const inside=pull(inner,copy,remove,depth+1);
      if(copy){const shell=at.cloneNode(false);shell.append(inside);result.append(shell);}
    };
    if(head)edge(head,first,from,head,sizeOf(head));
    for(const at of whole){if(copy)result.append(remove?at:at.cloneNode(true));else at.remove();}
    if(tail)edge(tail,tail,0,last,to);
    if(remove){range.setStart(left,Math.min(offset,sizeOf(left)));range.collapse(true);}
    return result;
  }
  methods(spans,{
    cloneContents(){return pull(this,true,false);},
    extractContents(){return pull(this,true,true);},
    deleteContents(){pull(this,false,true);},
    insertNode(added){
      need(arguments.length,1,'insertNode');
      let {startContainer:at,startOffset:offset}=this;
      if(at.nodeType===8 || at.nodeType===7 || at===added || at.nodeType===3 && !at.parentNode)fail('HierarchyRequestError');
      const empty=this.collapsed;
      let before=at.nodeType===3?at.splitText(offset):at.childNodes[offset]??null;
      const parent=before?.parentNode??at;
      if(before===added)before=added.nextSibling;
      parent.insertBefore(added,before);
      if(empty)this.setEnd(parent,before?indexOf(before):parent.childNodes.length);
    },
    surroundContents(wrapper){
      need(arguments.length,1,'surroundContents');
      const outer=at=>at.nodeType===3?at.parentNode:at;
      if(outer(this.startContainer)!==outer(this.endContainer))fail('InvalidStateError');
      if([2,9,10,11].includes(wrapper.nodeType))fail('InvalidNodeTypeError');
      const inside=pull(this,true,true);
      wrapper.replaceChildren();this.insertNode(wrapper);wrapper.append(inside);this.selectNode(wrapper);
    },
    getBoundingClientRect(){const at=this.commonAncestorContainer,owner=at.nodeType===1?at:at.parentElement;return this.collapsed || !owner?new DOMRect():owner.getBoundingClientRect();},
    getClientRects(){const rect=this.getBoundingClientRect();return rect.width || rect.height?[rect]:[];},
  });
  const marked=Object.getPrototypeOf(window.getSelection());
  methods(marked,{
    deleteFromDocument(){if(this.rangeCount)this.getRangeAt(0).deleteContents();},
    modify(){},
  });
  // Well-formed XML: every element says its namespace where the one around it does not.
  const quote=value=>value.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
  const quoted=value=>quote(value).replace(/"/g,'&quot;').replace(/\t/g,'&#9;').replace(/\n/g,'&#10;').replace(/\r/g,'&#13;');
  const inline=new Set('area base br col embed hr img input link meta param source track wbr'.split(' '));
  function writeXML(node,scope,depth,out){
    if(depth>256)fail('NotSupportedError');
    const kind=node.nodeType;
    if(kind===9 || kind===11){for(const child of node.childNodes)writeXML(child,scope,depth+1,out);return;}
    if(kind===3)out.push(quote(node.data));
    else if(kind===4)out.push('<![CDATA['+node.data+']]>');
    else if(kind===8)out.push('<!--'+node.data+'-->');
    else if(kind===10)out.push('<!DOCTYPE '+node.name+(node.publicId?' PUBLIC "'+node.publicId+'" "'+node.systemId+'"':node.systemId?' SYSTEM "'+node.systemId+'"':'')+'>');
    if(kind!==1)return;
    const {prefix,localName,namespaceURI}=node,name=prefix?prefix+':'+localName:localName,inner={__proto__:null,...scope},own=[];
    for(const {name:key,value} of node.attributes){
      if(key==='xmlns'){if((value||null)!==namespaceURI && !prefix)continue;inner['']=value||null;}
      else if(key.startsWith('xmlns:'))inner[key.slice(6)]=value;
      own.push(' '+key+'="'+quoted(value)+'"');
    }
    if((inner[prefix??'']??null)!==namespaceURI && prefix!=='xml'){
      inner[prefix??'']=namespaceURI;own.unshift(' xmlns'+(prefix?':'+prefix:'')+'="'+quoted(namespaceURI??'')+'"');
    }
    out.push('<'+name+own.join(''));
    const parts=node.localName==='template' && node.content?node.content.childNodes:node.childNodes;
    if(!parts.length && (namespaceURI!==HTML || inline.has(localName))){out.push(namespaceURI===HTML?' />':'/>');return;}
    out.push('>');for(const child of parts)writeXML(child,inner,depth+1,out);out.push('</'+name+'>');
  }
  class XMLSerializer{serializeToString(node){
    need(arguments.length,1,'serializeToString');
    if(!(node instanceof Node))throw new TypeError('serializeToString requires a node');
    const out=[];writeXML(node,{__proto__:null},0,out);return out.join('');
  }}
  tag(XMLSerializer);expose('XMLSerializer',XMLSerializer);
  for(const name of ['HTMLDocument','XMLDocument'])expose(name,class extends Document{static get name(){return name;}static [Symbol.hasInstance](value){return value instanceof Document && (value.contentType==='text/html')===(name==='HTMLDocument');}});

  // Window.
  for(const [name,value] of [['closed',false],['length',0],['opener',null],['frameElement',null],['screenX',0],['screenY',0],['screenLeft',0],['screenTop',0]])
    getter(window,name,()=>value,next=>{define(window,name,{value:next,writable:true,enumerable:true,configurable:true});});
  getter(window,'origin',()=>env.origin,next=>{define(window,'origin',{value:next,writable:true,enumerable:true,configurable:true});});
  {let status='';getter(window,'status',()=>status,value=>{status=string(value);});}
  for(const name of ['locationbar','menubar','personalbar','scrollbars','statusbar','toolbar']){const bar=Object.freeze({visible:true});getter(window,name,()=>bar);}
  methods(window,{focus(){},blur(){},stop(){},moveBy(){},moveTo(){},resizeBy(){},resizeTo(){},close(){note('The page asked to close; ignored');},print(){note('The page asked to print; ignored');}});
  expose('external',Object.freeze({AddSearchProvider(){},IsSearchProviderInstalled(){}}));
  // There is one view: a page's new window takes the place of this one, and Back returns here.
  method(window,'open',function open(address=''){
    address=string(address);
    if(!address || lower(address)==='about:blank'){note('The page tried to open an empty window; blocked');return null;}
    let url;try{url=new URL(address,document.baseURI);}catch{fail('SyntaxError');}
    if(!env.active()){note('The page tried to open '+url.href+'; blocked');return null;}
    window.location.assign(url.href);
    return null;
  });
  class VisualViewport extends EventTarget{
    constructor(){throw new TypeError('Illegal constructor');}
    get width(){return window.innerWidth;}get height(){return window.innerHeight;}
    get scale(){return 1;}get offsetLeft(){return 0;}get offsetTop(){return 0;}get pageLeft(){return window.scrollX;}get pageTop(){return window.scrollY;}
  }
  tag(VisualViewport);expose('VisualViewport',VisualViewport);
  {
    const viewport=events.register(Object.create(VisualViewport.prototype));
    events.defineHandlers(VisualViewport.prototype,['resize','scroll','scrollend']);
    window.addEventListener('resize',()=>{dispatchTrusted(viewport,new Event('resize'));});
    getter(window,'visualViewport',()=>viewport);
  }
  const later=window.setTimeout,aborted=signal=>signal.reason;
  method(window,'scheduler',Object.freeze({
    postTask:(callback,options={})=>new Promise((resolve,reject)=>{
      const {signal}=options;if(signal?.aborted){reject(aborted(signal));return;}
      const id=later(()=>{try{resolve(callback());}catch(error){reject(error);}},options.delay??0);
      signal?.addEventListener('abort',()=>{window.clearTimeout(id);reject(aborted(signal));},{once:true});
    }),
    yield:()=>new Promise(resolve=>{later(resolve,0);}),
  }));

  // Events that only pages create, or that carry nothing a terminal can add.
  const values=new WeakMap();
  function event(name,Base,fields,extra={}){
    const Type={[name]:class extends Base{constructor(type,init={}){
      need(arguments.length,1,name);super(type,init);
      const data={};for(const key of Object.keys(fields))data[key]=init?.[key]===undefined?fields[key]:init[key];
      values.set(this,data);
    }}}[name];
    for(const key of Object.keys(fields))getter(Type.prototype,key,function(){const data=values.get(this);if(!data)throw new TypeError('Illegal invocation');return data[key];});
    methods(Type.prototype,extra);tag(Type,name);expose(name,Type);
  }
  event('ProgressEvent',Event,{lengthComputable:false,loaded:0,total:0});
  event('ClipboardEvent',Event,{clipboardData:null});event('CompositionEvent',UIEvent,{data:''});
  event('DragEvent',MouseEvent,{dataTransfer:null});event('PageTransitionEvent',Event,{persisted:false});event('BeforeUnloadEvent',Event,{returnValue:''});
  event('SecurityPolicyViolationEvent',Event,{documentURI:'',blockedURI:'',violatedDirective:'',effectiveDirective:'',originalPolicy:''});
  class DataTransfer{
    #data=new Map();
    dropEffect='none';effectAllowed='none';
    get types(){return Object.freeze([...this.#data.keys()]);}
    get files(){return [];}
    get items(){return Object.freeze([...this.#data].map(([type,value])=>({kind:'string',type,getAsString(callback){callback(value);},getAsFile:()=>null})));}
    getData(type){type=lower(string(type));return this.#data.get(type==='text'?'text/plain':type)??'';}
    setData(type,value){type=lower(string(type));if(this.#data.size<32)this.#data.set(type==='text'?'text/plain':type,string(value));}
    clearData(type){if(type===undefined)this.#data.clear();else this.#data.delete(lower(string(type)));}
    setDragImage(){}
  }
  tag(DataTransfer);expose('DataTransfer',DataTransfer);
  class StaticRange{
    constructor({startContainer,startOffset,endContainer,endOffset}){Object.assign(this,{startContainer,startOffset,endContainer,endOffset,collapsed:startContainer===endContainer && startOffset===endOffset});}
  }
  tag(StaticRange);expose('StaticRange',StaticRange);
  class ImageData{
    constructor(data,width,height){
      if(typeof data==='number')[data,width,height]=[null,data,width];
      width>>>=0;
      if(!width || data && (data.length%(4*width) || !data.length))fail(width?'InvalidStateError':'IndexSizeError');
      height=height===undefined && data?data.length/4/width:height>>>0;
      if(!height || data && data.length!==width*height*4)fail('IndexSizeError');
      if(width*height>4194304)throw new RangeError('ImageData limit');
      for(const [key,value] of [['width',width],['height',height],['data',data??new Uint8ClampedArray(width*height*4)],['colorSpace','srgb']])define(this,key,{value,enumerable:true});
    }
  }
  tag(ImageData);if(!own(window,'ImageData'))expose('ImageData',ImageData);
  class DOMPointReadOnly{
    constructor(x=0,y=0,z=0,w=1){Object.assign(this,{x:+x,y:+y,z:+z,w:+w});}
    static fromPoint(point={}){return new this(point.x,point.y,point.z,point.w);}
    matrixTransform(value={}){const m=DOMMatrix.fromMatrix(value);return new DOMPoint(m.a*this.x+m.c*this.y+m.e*this.w,m.b*this.x+m.d*this.y+m.f*this.w,this.z,this.w);}
    toJSON(){return {x:this.x,y:this.y,z:this.z,w:this.w};}
  }
  class DOMPoint extends DOMPointReadOnly{}
  // Two-dimensional matrices; the third dimension means nothing to a terminal.
  class DOMMatrixReadOnly{
    constructor(init){
      let list=[1,0,0,1,0,0];
      if(typeof init==='string'){
        const found=/^\s*matrix(3d)?\(([^)]*)\)\s*$/.exec(init);
        if(found){list=found[2].split(',').map(Number);}
        else if(init.trim() && init.trim()!=='none')fail('SyntaxError');
      }else if(init!==undefined)list=Array.from(init,Number);
      if(list.length===16)list=[list[0],list[1],list[4],list[5],list[12],list[13]];
      if(list.length!==6 || list.some(value=>value!==value))throw new TypeError('Invalid matrix');
      [this.a,this.b,this.c,this.d,this.e,this.f]=list;
    }
    static fromMatrix(m={}){return new this([m.a??m.m11??1,m.b??m.m12??0,m.c??m.m21??0,m.d??m.m22??1,m.e??m.m41??0,m.f??m.m42??0]);}
    static fromFloat32Array(list){return new this(list);}static fromFloat64Array(list){return new this(list);}
    get is2D(){return true;}get isIdentity(){return this.a===1 && !this.b && !this.c && this.d===1 && !this.e && !this.f;}
    multiply(other){const m=DOMMatrix.fromMatrix(other);return new DOMMatrix([this.a*m.a+this.c*m.b,this.b*m.a+this.d*m.b,this.a*m.c+this.c*m.d,this.b*m.c+this.d*m.d,this.a*m.e+this.c*m.f+this.e,this.b*m.e+this.d*m.f+this.f]);}
    translate(x=0,y=0){return this.multiply({e:x,f:y});}
    scale(x=1,y=x){return this.multiply({a:x,d:y});}
    rotate(degrees=0){const r=degrees*Math.PI/180;return this.multiply({a:Math.cos(r),b:Math.sin(r),c:-Math.sin(r),d:Math.cos(r)});}
    inverse(){const n=this.a*this.d-this.b*this.c;return new DOMMatrix([this.d/n,-this.b/n,-this.c/n,this.a/n,(this.c*this.f-this.d*this.e)/n,(this.b*this.e-this.a*this.f)/n]);}
    transformPoint(point){return DOMPoint.fromPoint(point).matrixTransform(this);}
    toString(){return 'matrix('+[this.a,this.b,this.c,this.d,this.e,this.f].join(', ')+')';}
  }
  class DOMMatrix extends DOMMatrixReadOnly{
    #take(m){[this.a,this.b,this.c,this.d,this.e,this.f]=[m.a,m.b,m.c,m.d,m.e,m.f];return this;}
    multiplySelf(other){return this.#take(this.multiply(other));}preMultiplySelf(other){return this.#take(DOMMatrix.fromMatrix(other).multiply(this));}
    translateSelf(x,y){return this.#take(this.translate(x,y));}scaleSelf(x,y){return this.#take(this.scale(x,y));}rotateSelf(degrees){return this.#take(this.rotate(degrees));}invertSelf(){return this.#take(this.inverse());}
  }
  'a b c d e f'.split(' ').forEach((key,index)=>getter(DOMMatrixReadOnly.prototype,['m11','m12','m21','m22','m41','m42'][index],function(){return this[key];},function(value){this[key]=+value;}));
  for(const Type of [DOMPointReadOnly,DOMPoint,DOMMatrixReadOnly,DOMMatrix]){tag(Type);expose(Type.name,Type);}
  expose('WebKitCSSMatrix',DOMMatrix);
  // Names that pages test with instanceof or patch; nothing here makes one.
  for(const [name,Base] of [['StyleSheet'],['CSSStyleRule',window.CSSRule],['CSSMediaRule',window.CSSRule],['CSSKeyframesRule',window.CSSRule],['IdleDeadline'],['PerformanceResourceTiming',window.PerformanceEntry],['ServiceWorkerContainer',EventTarget]]){
    if(own(window,name))continue;
    const Type={[name]:Base?class extends Base{constructor(){throw new TypeError('Illegal constructor');}}:class{constructor(){throw new TypeError('Illegal constructor');}}}[name];
    tag(Type,name);expose(name,Type);
  }
  for(const [name,value] of [['Performance',window.performance],['Screen',window.screen]])if(!own(window,name)){
    const Type={[name]:class{constructor(){throw new TypeError('Illegal constructor');}static [Symbol.hasInstance](other){return other===value;}}}[name];
    tag(Type,name);expose(name,Type);
  }
  // Messages between channels of one name in this page. Other tabs are other sites to it.
  const channels=new Set();
  class BroadcastChannel extends EventTarget{
    #name;#open=true;
    constructor(name){need(arguments.length,1,'BroadcastChannel');super();if(channels.size>=64)throw new RangeError('BroadcastChannel limit');this.#name=string(name);channels.add(this);}
    get name(){return this.#name;}
    postMessage(message){
      if(!this.#open)fail('InvalidStateError');
      for(const other of channels)if(other!==this && other.#name===this.#name){
        const data=structuredClone(message);
        later(()=>{if(other.#open)dispatchTrusted(other,events.messageEvent(data,env.origin));},0);
      }
    }
    close(){this.#open=false;channels.delete(this);}
  }
  events.defineHandlers(BroadcastChannel.prototype,['message','messageerror']);tag(BroadcastChannel);expose('BroadcastChannel',BroadcastChannel);
  if(!('stream' in Blob.prototype))method(Blob.prototype,'stream',function stream(){return new Response(this).body;});
  methods(URL,{
    createObjectURL(value){need(arguments.length,1,'createObjectURL');return env.blobs.publish(value,env.origin);},
    revokeObjectURL(value){need(arguments.length,1,'revokeObjectURL');env.blobs.revoke(string(value));},
  });

  // What a page may ask the device: answered, and refused where a terminal has nothing to give.
  const refused=(message,name='NotAllowedError')=>Promise.reject(new DOMException(message,name)),device=Object.getPrototypeOf(window.navigator);
  const locks=new Map(),facilities={
    clipboard:{readText:()=>refused('Reading the clipboard is not allowed'),read:()=>refused('Reading the clipboard is not allowed'),writeText:()=>refused('Writing the clipboard is not allowed'),write:()=>refused('Writing the clipboard is not allowed')},
    permissions:{query:async descriptor=>({name:descriptor.name,state:'denied',onchange:null,addEventListener(){},removeEventListener(){}})},
    storage:{estimate:async()=>({usage:0,quota:1048576}),persist:async()=>false,persisted:async()=>false},
    mediaDevices:{enumerateDevices:async()=>[],getUserMedia:()=>refused('No camera or microphone','NotFoundError'),getSupportedConstraints:()=>({}),addEventListener(){},removeEventListener(){}},
    credentials:{get:()=>refused('No saved credentials'),create:()=>refused('Credentials cannot be created'),store:()=>refused('Credentials are not stored'),preventSilentAccess:async()=>{}},
    geolocation:{getCurrentPosition(_,failed){later(()=>failed?.({code:1,message:'Location is not shared',PERMISSION_DENIED:1,POSITION_UNAVAILABLE:2,TIMEOUT:3}),0);},watchPosition(done,failed){this.getCurrentPosition(done,failed);return 1;},clearWatch(){}},
    // One page, one holder at a time; a waiting request gets its turn.
    locks:{
      request(name,options,callback){
        if(typeof options==='function')[options,callback]=[{},options];
        name=string(name);const turn=locks.get(name)??Promise.resolve();
        if(options?.ifAvailable && locks.has(name))return Promise.resolve(callback(null));
        if(!locks.has(name) && locks.size>=256)return refused('Lock limit','QuotaExceededError');
        const run=turn.then(()=>callback(Object.freeze({name,mode:options?.mode??'exclusive'}))),settled=run.then(()=>{},()=>{});
        locks.set(name,settled);settled.then(()=>{if(locks.get(name)===settled)locks.delete(name);});
        return run;
      },
      query:async()=>({held:[...locks.keys()].map(name=>({name,mode:'exclusive'})),pending:[]}),
    },
    userActivation:{get isActive(){return env.active();},get hasBeenActive(){return env.active();}},
  };
  for(const name of Object.keys(facilities))if(!(name in window.navigator)){
    const value=Object.freeze(facilities[name]);
    // As in every browser these belong to HTTPS pages.
    if(env.secure || name==='geolocation' || name==='userActivation')getter(device,name,()=>value);
  }
  if(!('vibrate' in window.navigator))method(device,'vibrate',()=>false);
  if(!('registerProtocolHandler' in window.navigator))method(device,'registerProtocolHandler',()=>{});
  let restoration='auto';
  getter(window.History.prototype,'scrollRestoration',()=>restoration,value=>{if(value==='auto' || value==='manual')restoration=value;});
})
