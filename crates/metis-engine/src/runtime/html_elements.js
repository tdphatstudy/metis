((HTMLElement, HTMLTemplateElement, dom) => {
  'use strict';
  const define=Object.defineProperty,create=Object.create,apply=Reflect.apply;
  const TypeErrorClass=TypeError,HTML='http://www.w3.org/1999/xhtml',lower=String.prototype.toLowerCase,exec=RegExp.prototype.exec;
  const classes=create(null),byTag=create(null),brands=create(null);
  function make(name,tags,Base=HTMLElement){
    const Type=class extends Base {constructor(){throw new TypeErrorClass('Illegal constructor');}};
    define(Type,'name',{value:name,configurable:true});
    define(Type.prototype,Symbol.toStringTag,{value:name,configurable:true});
    classes[name]=Type;brands[name]=tags;
    for(let index=0;index<tags.length;index++)byTag[tags[index]]=Type;
    return Type;
  }
  make('HTMLUnknownElement',[]);
  const media=make('HTMLMediaElement',['audio','video']);
  make('HTMLAudioElement',['audio'],media);make('HTMLVideoElement',['video'],media);
  const definitions=[
    ['HTMLAnchorElement','a'],['HTMLAreaElement','area'],['HTMLBaseElement','base'],
    ['HTMLBodyElement','body'],['HTMLBRElement','br'],['HTMLButtonElement','button'],
    ['HTMLCanvasElement','canvas'],['HTMLDataElement','data'],['HTMLDataListElement','datalist'],
    ['HTMLDetailsElement','details'],['HTMLDialogElement','dialog'],['HTMLDirectoryElement','dir'],
    ['HTMLDivElement','div'],['HTMLDListElement','dl'],['HTMLEmbedElement','embed'],
    ['HTMLFieldSetElement','fieldset'],['HTMLFontElement','font'],['HTMLFormElement','form'],
    ['HTMLFrameElement','frame'],['HTMLFrameSetElement','frameset'],['HTMLHeadElement','head'],
    ['HTMLHeadingElement','h1 h2 h3 h4 h5 h6'],['HTMLHRElement','hr'],['HTMLHtmlElement','html'],
    ['HTMLIFrameElement','iframe'],['HTMLImageElement','img'],['HTMLInputElement','input'],
    ['HTMLLabelElement','label'],['HTMLLegendElement','legend'],['HTMLLIElement','li'],
    ['HTMLLinkElement','link'],['HTMLMapElement','map'],['HTMLMarqueeElement','marquee'],
    ['HTMLMenuElement','menu'],['HTMLMetaElement','meta'],['HTMLMeterElement','meter'],
    ['HTMLModElement','del ins'],['HTMLObjectElement','object'],['HTMLOListElement','ol'],
    ['HTMLOptGroupElement','optgroup'],['HTMLOptionElement','option'],['HTMLOutputElement','output'],
    ['HTMLParagraphElement','p'],['HTMLParamElement','param'],['HTMLPictureElement','picture'],
    ['HTMLPreElement','pre listing xmp'],['HTMLProgressElement','progress'],['HTMLQuoteElement','blockquote q'],
    ['HTMLScriptElement','script'],['HTMLSelectElement','select'],['HTMLSlotElement','slot'],
    ['HTMLSourceElement','source'],['HTMLSpanElement','span'],['HTMLStyleElement','style'],
    ['HTMLTableCaptionElement','caption'],['HTMLTableCellElement','td th'],
    ['HTMLTableColElement','col colgroup'],['HTMLTableElement','table'],
    ['HTMLTableRowElement','tr'],['HTMLTableSectionElement','thead tbody tfoot'],
    ['HTMLTextAreaElement','textarea'],['HTMLTimeElement','time'],['HTMLTitleElement','title'],
    ['HTMLTrackElement','track'],['HTMLUListElement','ul'],
  ];
  for(let index=0;index<definitions.length;index++){const [name,tags]=definitions[index];make(name,tags.split(' '));}
  classes.HTMLTemplateElement=HTMLTemplateElement;byTag.template=HTMLTemplateElement;brands.HTMLTemplateElement=['template'];
  const generic='abbr acronym address article aside b basefont bdi bdo big center cite code dd dfn dt em figcaption figure footer header hgroup i kbd main mark nav nobr noembed noframes noscript plaintext rb rp rt rtc ruby s samp search section small strike strong sub summary sup tt u var wbr'.split(' ');
  for(let index=0;index<generic.length;index++)byTag[generic[index]]=HTMLElement;
  const reserved='annotation-xml color-profile font-face font-face-src font-face-uri font-face-format font-face-name missing-glyph'.split(' ');
  const custom=/^[a-z][.0-9_a-z\-\u00B7\u00C0-\u00D6\u00D8-\u00F6\u00F8-\u037D\u037F-\u1FFF\u200C-\u200D\u203F-\u2040\u2070-\u218F\u2C00-\u2FEF\u3001-\uD7FF\uF900-\uFDCF\uFDF0-\uFFFD\u{10000}-\u{EFFFF}]*$/u;
  function validName(name){
    if(name.indexOf('-')===-1 || apply(exec,custom,[name])===null)return false;
    for(let index=0;index<reserved.length;index++)if(name===reserved[index])return false;
    return true;
  }
  function type(name){
    if(byTag[name])return byTag[name];
    return validName(name)?HTMLElement:classes.HTMLUnknownElement;
  }
  function check(node,name){
    const data=dom.name(node);if(data.namespaceURI!==HTML)throw new TypeErrorClass('Illegal '+name+' invocation');
    if(name==='HTMLElement')return;
    const tags=brands[name];for(let index=0;index<tags.length;index++)if(data.localName===tags[index])return;
    throw new TypeErrorClass('Illegal '+name+' invocation');
  }
  function reflect(name,property,attribute=property,boolean=false){
    const Type=name==='HTMLElement'?HTMLElement:classes[name];
    define(Type.prototype,property,{
      enumerable:true,configurable:true,
      get(){check(this,name);const value=dom.get(this,attribute);return boolean?value!==null:value??'';},
      set(value){check(this,name);if(boolean){if(value)dom.set(this,attribute,'');else dom.remove(this,attribute);}else dom.set(this,attribute,dom.domString(value));},
    });
  }
  for(const property of ['title','lang','accessKey'])reflect('HTMLElement',property,property==='accessKey'?'accesskey':property);
  define(HTMLElement.prototype,'dir',{
    enumerable:true,configurable:true,
    get(){
      check(this,'HTMLElement');
      const value=apply(lower,dom.get(this,'dir')??'',[]);
      return value==='rtl' || value==='ltr' || value==='auto'?value:'';
    },
    set(value){check(this,'HTMLElement');dom.set(this,'dir',dom.domString(value));},
  });
  define(HTMLElement.prototype,'hidden',{
    enumerable:true,configurable:true,
    get(){check(this,'HTMLElement');const value=dom.get(this,'hidden');return value!==null && apply(lower,value,[])==='until-found'?'until-found':value!==null;},
    set(value){
      check(this,'HTMLElement');
      // Nullable (boolean or unrestricted double or DOMString): undefined is
      // null, objects and BigInts use DOMString, Symbols reject conversion.
      if(value===undefined)value=null;
      else {const kind=typeof value;if(value!==null && kind!=='boolean' && kind!=='number' && kind!=='string')value=dom.domString(value);}
      if(typeof value==='string' && apply(lower,value,[])==='until-found')dom.set(this,'hidden','until-found');
      else if(value===false || value==='' || value===null || value===0 || typeof value==='number' && value!==value)dom.remove(this,'hidden');
      else dom.set(this,'hidden','');
    },
  });
  for(const [name,types] of [
    ['HTMLButtonElement',['submit','reset','button']],
    ['HTMLInputElement','text hidden search tel url email password date month week time datetime-local number range color checkbox radio file submit image reset button'.split(' ')],
  ])define(classes[name].prototype,'type',{
    enumerable:true,configurable:true,
    get(){
      check(this,name);
      const type=apply(lower,dom.get(this,'type')??'',[]);
      return types.includes(type)?type:types[0];
    },
    set(value){check(this,name);dom.set(this,'type',dom.domString(value));},
  });
  // Text controls use UTF-16 offsets, independent of terminal cell widths.
  const selections=dom.selections;
  const inputType=Object.getOwnPropertyDescriptor(classes.HTMLInputElement.prototype,'type').get;
  // A terminal cannot drive a file chooser, so `files` is always an empty, read-only list.
  const fileListToken=create(null),emptyFileLists=new WeakMap();
  class FileList{
    constructor(token){if(token!==fileListToken)throw new TypeErrorClass('Illegal constructor');}
    get length(){return 0;}
    item(index){if(arguments.length<1)throw new TypeErrorClass('FileList.item requires an index');return null;}
    [Symbol.iterator](){return [][Symbol.iterator]();}
  }
  define(FileList.prototype,Symbol.toStringTag,{value:'FileList',configurable:true});
  define(classes.HTMLInputElement.prototype,'files',{
    get(){
      check(this,'HTMLInputElement');
      if(apply(inputType,this,[])!=='file')return null;
      let list=emptyFileLists.get(this);
      if(!list){list=new FileList(fileListToken);emptyFileLists.set(this,list);}
      return list;
    },
    enumerable:true,configurable:true,
  });
  function selection(node,name,write=false){
    check(node,name);
    const input=name==='HTMLInputElement';
    if(input && !['text','search','tel','url','password'].includes(apply(inputType,node,[]))){
      if(write)dom.fail('InvalidStateError');
      return null;
    }
    const value=input?dom.get(node,'value')??'':apply(dom.textGet,node,[]);
    let range=selections.get(node);
    if(!range){range={start:0,end:0,direction:'none'};selections.set(node,range);}
    range.end=Math.min(range.end,value.length);range.start=Math.min(range.start,range.end);
    return range;
  }
  function setRange(node,name,start,end,direction){
    start=start>>>0;end=end>>>0;direction=dom.domString(direction);
    const range=selection(node,name,true);
    range.start=Math.min(start,end);range.end=end;
    range.direction=direction==='backward'||direction==='forward'?direction:'none';
    selection(node,name);
  }
  function valueChanged(node,value){
    selections.set(node,{start:value.length,end:value.length,direction:'none'});
  }
  for(const name of ['HTMLInputElement','HTMLTextAreaElement']){
    const proto=classes[name].prototype;
    for(const [key,property] of [['start','selectionStart'],['end','selectionEnd'],['direction','selectionDirection']]){
      define(proto,property,{configurable:true,enumerable:true,
        get(){return selection(this,name)?.[key]??null;},
        set(value){
          const {start,end,direction}=selection(this,name,true);
          if(key==='direction')setRange(this,name,start,end,value);
          else if(key==='start'){value=value>>>0;setRange(this,name,value,Math.max(value,end),direction);}
          else setRange(this,name,start,value,direction);
        },
      });
    }
    define(proto,'setSelectionRange',{configurable:true,enumerable:true,writable:true,
      value:function setSelectionRange(start,end,direction='none'){
        if(arguments.length<2)throw new TypeErrorClass('Two selection offsets required');
        setRange(this,name,start,end,direction);
      }});
    define(proto,'select',{configurable:true,enumerable:true,writable:true,
      value:function select(){if(selection(this,name))setRange(this,name,0,0xffffffff,'none');}});
  }
  const strings={
    HTMLAnchorElement:'target download rel hreflang type name',HTMLAreaElement:'alt coords target download rel',
    HTMLBaseElement:'target',HTMLBodyElement:'text link vLink aLink bgColor',HTMLBRElement:'clear',
    HTMLButtonElement:'name',HTMLDataElement:'value',HTMLDetailsElement:'name',
    HTMLDivElement:'align',HTMLEmbedElement:'type width height',HTMLFieldSetElement:'name',
    HTMLFontElement:'color face size',HTMLFormElement:'name target acceptCharset rel',
    HTMLFrameElement:'name scrolling frameBorder marginHeight marginWidth',HTMLFrameSetElement:'cols rows',
    HTMLHeadingElement:'align',HTMLHRElement:'align color size width',HTMLHtmlElement:'version',
    HTMLIFrameElement:'name width height allow',HTMLImageElement:'alt name useMap srcset sizes',
    HTMLInputElement:'name accept alt placeholder pattern min max step',
    HTMLLabelElement:'htmlFor',HTMLLegendElement:'align',HTMLLIElement:'type',
    HTMLLinkElement:'rel media hreflang type integrity',HTMLMapElement:'name',
    HTMLMetaElement:'name httpEquiv content media scheme',HTMLModElement:'dateTime',HTMLObjectElement:'name type width height useMap',
    HTMLOListElement:'type',HTMLOptGroupElement:'label',HTMLParagraphElement:'align',
    HTMLParamElement:'name value type valueType',HTMLScriptElement:'type integrity',
    HTMLSelectElement:'name',HTMLSlotElement:'name',HTMLSourceElement:'type media sizes srcset',
    HTMLStyleElement:'media type',HTMLTableCaptionElement:'align',HTMLTableCellElement:'abbr headers align vAlign bgColor',
    HTMLTableColElement:'align vAlign',HTMLTableElement:'align bgColor border cellPadding cellSpacing frame rules summary width',
    HTMLTableRowElement:'align vAlign bgColor',HTMLTableSectionElement:'align vAlign',
    HTMLTextAreaElement:'name placeholder',HTMLTimeElement:'dateTime',HTMLTrackElement:'label srclang',
    HTMLUListElement:'type',
  };
  const aliases={acceptCharset:'accept-charset',htmlFor:'for',httpEquiv:'http-equiv'};
  for(const name of Object.keys(strings))for(const property of strings[name].split(' '))reflect(name,property,aliases[property]||property.toLowerCase());
  const urls={
    HTMLAnchorElement:'href',HTMLAreaElement:'href',HTMLBaseElement:'href',HTMLLinkElement:'href',
    HTMLImageElement:'src',HTMLMediaElement:'src',HTMLScriptElement:'src',HTMLSourceElement:'src',
  };
  for(const [name,property] of Object.entries(urls))define(classes[name].prototype,property,{
    enumerable:true,configurable:true,
    get(){
      check(this,name);
      const value=dom.get(this,property);
      return value===null ? '' : dom.resolveURL(this,value,name==='HTMLBaseElement');
    },
    set(value){check(this,name);dom.set(this,property,dom.domString(value));},
  });
  for(const name of ['HTMLAnchorElement','HTMLAreaElement']){
    const prototype=classes[name].prototype;
    for(const part of ['origin','protocol','username','password','host','hostname','port','pathname','search','hash']){
      const descriptor={enumerable:true,configurable:true,get(){check(this,name);return dom.readLinkPart(this,part);}};
      if(part!=='origin')descriptor.set=function(value){check(this,name);dom.writeLinkPart(this,part,value);};
      define(prototype,part,descriptor);
    }
  }
  for(const [property,read] of [
    ['contentWindow',node=>dom.frameWindow(node)],
    // Frames never load a document.
    ['contentDocument',()=>null],
  ])define(classes.HTMLIFrameElement.prototype,property,{
    enumerable:true,configurable:true,get(){check(this,'HTMLIFrameElement');return read(this);},
  });
  const mediaPrototype=classes.HTMLMediaElement.prototype;
  define(mediaPrototype,'canPlayType',{
    enumerable:true,configurable:true,writable:true,
    value:function canPlayType(type){
      check(this,'HTMLMediaElement');
      if(!arguments.length)throw new TypeError('canPlayType requires a MIME type');
      dom.domString(type);
      // Terminal previews do not decode into an HTML media element.
      return '';
    },
  });
  // A preview and a broker HEAD probe never make the element a playback
  // device. Pause is idempotent and play rejects without starting a transfer.
  define(mediaPrototype,'pause',{
    enumerable:true,configurable:true,writable:true,
    value:function pause(){check(this,'HTMLMediaElement');},
  });
  define(mediaPrototype,'play',{
    enumerable:true,configurable:true,writable:true,
    value:async function play(){check(this,'HTMLMediaElement');dom.fail('NotSupportedError');},
  });
  for(const [name,values] of [
    ['HTMLMediaElement',{paused:true,ended:false,seeking:false,duration:NaN}],
    ['HTMLVideoElement',{videoWidth:0,videoHeight:0}],
  ])for(const [property,value] of Object.entries(values))define(classes[name].prototype,property,{
    enumerable:true,configurable:true,get(){check(this,name);return value;},
  });
  // A terminal page has one column, so a modal dialog stays at its place in the document. It
  // takes the focus, which also scrolls to it. The rest of the page is not made inert.
  const dialogs=new WeakMap(),dialogState=node=>{
    check(node,'HTMLDialogElement');
    let state=dialogs.get(node);
    if(!state){state={value:'',modal:false,previous:null};dialogs.set(node,state);}
    return state;
  };
  function openDialog(node,modal){
    const state=dialogState(node);
    if(dom.get(node,'open')!==null){if(state.modal===modal)return;dom.fail('InvalidStateError');}
    if(modal && !dom.connected(node))dom.fail('InvalidStateError');
    state.modal=modal;dom.set(node,'open','');state.previous=dom.focusInside(node);
  }
  function closeDialog(node,value){
    const state=dialogState(node);
    if(dom.get(node,'open')===null)return;
    const previous=state.previous;
    dom.remove(node,'open');state.modal=false;state.previous=null;
    if(value!==undefined)state.value=value;
    if(previous)dom.focusAgain(previous);
    dom.dialogClosed(node);
  }
  for(const [property,value] of Object.entries({
    show(){openDialog(this,false);},showModal(){openDialog(this,true);},
    close(value){dialogState(this);closeDialog(this,value===undefined?undefined:dom.domString(value));},
    requestClose(value){
      dialogState(this);value=value===undefined?undefined:dom.domString(value);
      if(dom.get(this,'open')!==null && dom.dialogCancel(this))closeDialog(this,value);
    },
  }))define(classes.HTMLDialogElement.prototype,property,{value,enumerable:true,configurable:true,writable:true});
  define(classes.HTMLDialogElement.prototype,'returnValue',{
    enumerable:true,configurable:true,
    get(){return dialogState(this).value;},set(value){dialogState(this).value=dom.domString(value);},
  });
  const audioSettings=new WeakMap();
  for(const property of ['muted','volume'])define(mediaPrototype,property,{
    enumerable:true,configurable:true,
    get(){
      check(this,'HTMLMediaElement');
      return audioSettings.get(this)?.[property]??(property==='volume'?1:dom.get(this,'muted')!==null);
    },
    set(value){
      check(this,'HTMLMediaElement');
      if(property==='volume'){
        value=+value;
        if(!Number.isFinite(value))throw new TypeErrorClass('Volume must be finite');
        if(value<0 || value>1)dom.fail('IndexSizeError');
      }else value=Boolean(value);
      const prior=audioSettings.get(this)??{muted:dom.get(this,'muted')!==null,volume:1};
      if(prior[property]===value)return;
      prior[property]=value;
      audioSettings.set(this,prior);
      dom.volumeChanged(this);
    },
  });
  define(mediaPrototype,'load',{
    configurable:true,writable:true,
    value:function load(){check(this,'HTMLMediaElement');dom.loadMedia(this);},
  });
  for(const property of ['networkState','readyState','currentSrc','error'])define(mediaPrototype,property,{
    enumerable:true,configurable:true,
    get(){check(this,'HTMLMediaElement');return dom.mediaState(this,property);},
  });
  define(classes.HTMLMediaElement.prototype,'preload',{
    enumerable:true,configurable:true,
    get(){
      check(this,'HTMLMediaElement');
      const value=dom.get(this,'preload');
      if(value===null)return '';
      const keyword=apply(lower,value,[]);
      return keyword===''?'auto':['none','metadata','auto'].includes(keyword)?keyword:'';
    },
    set(value){check(this,'HTMLMediaElement');dom.set(this,'preload',dom.domString(value));},
  });
  for(const type of ['HTMLScriptElement','HTMLLinkElement'])define(classes[type].prototype,'crossOrigin',{
    enumerable:true,configurable:true,
    get(){
      check(this,type);
      const value=dom.get(this,'crossorigin');
      if(value===null)return null;
      return apply(lower,value,[])==='use-credentials' ? 'use-credentials' : 'anonymous';
    },
    set(value){
      check(this,type);
      if(value===null || value===undefined)dom.remove(this,'crossorigin');
      else dom.set(this,'crossorigin',dom.domString(value));
    },
  });
  const booleans={
    HTMLButtonElement:'disabled formNoValidate',HTMLDetailsElement:'open',HTMLDialogElement:'open',
    HTMLDirectoryElement:'compact',HTMLDListElement:'compact',HTMLFieldSetElement:'disabled',
    HTMLFrameElement:'noResize',HTMLHRElement:'noShade',HTMLImageElement:'isMap',
    HTMLInputElement:'disabled multiple required readOnly defaultChecked formNoValidate',
    HTMLLinkElement:'disabled',HTMLMediaElement:'autoplay controls loop defaultMuted',HTMLMenuElement:'compact',
    HTMLObjectElement:'declare',HTMLOListElement:'reversed compact',HTMLOptGroupElement:'disabled',
    HTMLOptionElement:'disabled defaultSelected',HTMLScriptElement:'defer noModule',
    HTMLSelectElement:'disabled multiple required',HTMLTextAreaElement:'disabled readOnly required',
    HTMLTrackElement:'default',HTMLUListElement:'compact',HTMLFormElement:'noValidate',
  };
  const booleanAliases={defaultChecked:'checked',defaultSelected:'selected',defaultMuted:'muted'};
  for(const name of Object.keys(booleans))for(const property of booleans[name].split(' '))reflect(name,property,booleanAliases[property]||property.toLowerCase(),true);
  for(const name of ['HTMLTitleElement','HTMLScriptElement'])define(classes[name].prototype,'text',{
    enumerable:true,configurable:true,
    get(){check(this,name);let text='';for(const child of dom.children(this)){const type=dom.type(child);if(type===3 || type===4)text+=dom.text(child);}return text;},
    set(value){check(this,name);apply(dom.textSet,this,[dom.domString(value)]);},
  });
  define(classes.HTMLAnchorElement.prototype,'text',{
    enumerable:true,configurable:true,
    get(){check(this,'HTMLAnchorElement');return apply(dom.textGet,this,[]);},
    set(value){check(this,'HTMLAnchorElement');apply(dom.textSet,this,[dom.domString(value)]);},
  });
  const isModal=node=>dom.get(node,'open')!==null && dialogs.get(node)?.modal===true;
  // What Escape does to a modal dialog, unless the page objects.
  const escapeDialog=node=>{if(isModal(node) && dom.dialogCancel(node))closeDialog(node);};
  return {classes,FileList,type,validName,valueChanged,closeDialog,isModal,escapeDialog};
})
