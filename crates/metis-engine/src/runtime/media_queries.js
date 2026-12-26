((DOMException, events, initialColumns, initialRows) => {
  'use strict';
  const apply=Reflect.apply, create=Object.create, define=Object.defineProperty;
  const NativeWeakMap=WeakMap, weakGet=WeakMap.prototype.get, weakSet=WeakMap.prototype.set;
  const string=String, lower=String.prototype.toLowerCase, replace=String.prototype.replace, trim=String.prototype.trim;
  const add=events.EventTarget.prototype.addEventListener, remove=events.EventTarget.prototype.removeEventListener;
  const lists=new NativeWeakMap(), changes=new NativeWeakMap(), tracked=[], compiled=create(null);
  let columns=initialColumns, rows=initialRows, textUnits=0;
  function get(map,key){return apply(weakGet,map,[key]);}
  function set(map,key,value){apply(weakSet,map,[key,value]);}
  function domString(value){if(typeof value==='symbol')throw new TypeError('Cannot convert Symbol to DOMString');return string(value);}
  function state(value){const data=get(lists,value);if(!data)throw new TypeError('Illegal MediaQueryList invocation');return data;}
  function append(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function clean(value){return apply(trim,apply(lower,apply(replace,value,[/\/\*[\s\S]*?\*\//g,' ']),[]),[]);}
  // The same answers as FEATURES in css_rules.rs: what is true first, then what else is a value.
  const FIXED={__proto__:null,'any-hover':['none','hover'],'any-pointer':['fine','none','coarse'],'color-gamut':['srgb','p3','rec2020'],
    'display-mode':['browser','fullscreen','standalone','minimal-ui','picture-in-picture'],'dynamic-range':['standard','high'],
    'forced-colors':['none','active'],hover:['none','hover'],'inverted-colors':['none','inverted'],'overflow-block':['scroll','none','paged'],
    'overflow-inline':['none','scroll'],pointer:['fine','none','coarse'],'prefers-color-scheme':['light','dark'],
    'prefers-contrast':['no-preference','more','less','custom'],'prefers-reduced-data':['no-preference','reduce'],
    'prefers-reduced-motion':['reduce','no-preference'],'prefers-reduced-transparency':['no-preference','reduce'],
    scripting:['enabled','none','initial-only'],update:['slow','none','fast']};
  // Each feature with a number: how it is measured, and in what.
  const wide=w=>w,high=(w,h)=>h,ratio=(w,h)=>w/Math.max(h,1),none=()=>0,one=()=>1;
  const MEASURED={__proto__:null,width:[wide,'px'],'device-width':[wide,'px'],height:[high,'px'],'device-height':[high,'px'],
    'aspect-ratio':[ratio,'/'],'device-aspect-ratio':[ratio,'/'],color:[()=>8,''],'color-index':[none,''],monochrome:[none,''],
    resolution:[one,'x'],'-webkit-device-pixel-ratio':[one,'']};
  const SCALES={__proto__:null,px:{__proto__:null,px:1,ch:10,em:16,rem:16},x:{__proto__:null,x:1,dppx:1,dpi:1/96,dpcm:2.54/96}};
  function amount(value,unit){
    const parts=/^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(?:\s*\/\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)|([a-z]+))?$/.exec(value);
    if(!parts || parts[2]!==undefined && unit!=='/')return null;
    let size=+parts[1];
    if(parts[2]!==undefined)size/=+parts[2];
    else if(parts[3]!==undefined){const scale=SCALES[unit]?.[parts[3]];if(!scale)return null;size*=scale;}
    else if(unit==='x' || unit==='px' && size!==0)return null;
    return Number.isFinite(size) && size>=0?size:null;
  }
  function compare(a,op,b){
    return (op[op.length-1]==='=' && Math.abs(a-b)<0.01) || (op[0]==='<' && a<b) || (op[0]==='>' && a>b);
  }
  // Parse a feature once. One that is not understood gives null.
  function compileFeature(source){
    const feature=apply(trim,source,[]);
    if(/^[a-z-]+$/.test(feature)){
      const fixed=FIXED[feature],measured=MEASURED[feature];
      if(fixed)return ()=>fixed[0]!=='none' && fixed[0]!=='no-preference';
      if(feature==='orientation')return ()=>true;
      return measured?(w,h)=>measured[0](w,h)>0:null;
    }
    const pair=/^([a-z-]+)\s*:\s*([^:]+)$/.exec(feature);
    if(pair){
      const [,key,value]=pair,fixed=FIXED[key];
      if(fixed)return fixed.includes(value)?()=>value===fixed[0]:null;
      if(key==='orientation')return ['landscape','portrait'].includes(value)?
        (w,h)=>(ratio(w,h)>1)===(value==='landscape'):null;
      const match=/^(-webkit-)?(min-|max-)?([a-z-]+)$/.exec(key),measured=match && MEASURED[(match[1]||'')+match[3]];
      const size=measured?amount(value,measured[1]):null;
      if(size===null)return null;
      return (w,h)=>{
        const n=measured[0](w,h);
        return match[2]==='min-'?n>=size:match[2]==='max-'?n<=size:Math.abs(n-size)<0.01;
      };
    }
    const range=/^(?:([^<>=]+?)\s*(<=?|>=?|=)\s*)?([a-z-]+)(?:\s*(<=?|>=?|=)\s*([^<>=]+))?$/.exec(feature);
    const measured=range && MEASURED[range[3]];
    if(!measured)return null;
    const [,a,left,,right,b]=range,low=left && amount(a,measured[1]),top=right && amount(b,measured[1]);
    if(low===null || top===null || (left && right && (left==='=' || left[0]!==right[0])))return null;
    return (w,h)=>{
      const n=measured[0](w,h);
      return (!left || compare(low,left,n)) && (!right || compare(n,right,top));
    };
  }
  // A test answers true, false or null, "unknown": `not` does not make what is not understood true.
  const unknown=()=>null,not=test=>(w,h)=>{const result=test(w,h);return result===null?null:!result;};
  const join=(tests,or)=>(w,h)=>{
    let result=!or;
    for(let index=0;index<tests.length;index++){
      const next=tests[index](w,h);
      if(next===or)return or;
      if(next===null)result=null;
    }
    return result;
  };
  // One condition in parentheses at the start of `source`, and what follows it.
  function enclosed(source,depth){
    const start=/^[a-z-]*\(/.exec(source);
    if(!start || depth>16)return null;
    let at=start[0].length,open=1;
    for(;at<source.length && open;at++)if(source[at]==='(')open++;else if(source[at]===')')open--;
    if(open)return null;
    const rest=apply(trim,source.slice(at),[]);
    if(start[0]!=='(')return [unknown,rest];
    const inner=apply(trim,source.slice(1,at-1),[]);
    const test=/^(?:\(|not\s+\()/.test(inner)?condition(inner,true,depth+1):null;
    return [test || compileFeature(inner) || unknown,rest];
  }
  // `not (…)`, `(…) and (…)` or `(…) or (…)`; the two are never mixed without parentheses.
  function condition(source,alternatives,depth){
    const negated=/^not\s+/.exec(source);
    let part=enclosed(negated?source.slice(negated[0].length):source,depth);
    if(!part)return null;
    if(negated)return part[1]?null:not(part[0]);
    const tests=[];append(tests,part[0]);let or=null;
    while(part[1]){
      const word=/^(and|or)\s+/.exec(part[1]);
      if(!word || word[1]==='or' && !alternatives || or!==null && or!==(word[1]==='or'))return null;
      or=word[1]==='or';
      part=enclosed(part[1].slice(word[0].length),depth);
      if(!part)return null;
      append(tests,part[0]);
    }
    return join(tests,!!or);
  }
  function compileQuery(query){
    const type=/^(?:(not|only)\s+)?([a-z-]+)(?=\s|$)/.exec(query);
    if(!type || type[2]==='not')return condition(query,true,0);
    if(['only','and','or','layer'].includes(type[2]))return null;
    const kind=type[2]==='screen' || type[2]==='all',tests=[];append(tests,()=>kind);
    query=apply(trim,query.slice(type[0].length),[]);
    if(query){
      const and=/^and\s+/.exec(query),test=and && condition(query.slice(and[0].length),false,0);
      if(!test)return null;
      append(tests,test);
    }
    return type[1]==='not'?not(join(tests,false)):join(tests,false);
  }
  function compile(source){
    const text=clean(source);if(text==='')return ()=>true;
    const parts=text.split(','),queries=[];
    for(let index=0;index<parts.length;index++)append(queries,compileQuery(apply(trim,parts[index],[]))||unknown);
    return width=>{for(let index=0;index<queries.length;index++)if(queries[index](width,rows*16)===true)return true;return false;};
  }
  class MediaQueryList extends events.EventTarget {
    constructor(){throw new TypeError('Illegal constructor');}
    get media(){return state(this).media;}
    get matches(){return state(this).matches;}
    addListener(callback){state(this);if(!arguments.length)throw new TypeError('addListener requires a callback');apply(add,this,['change',callback]);}
    removeListener(callback){state(this);if(!arguments.length)throw new TypeError('removeListener requires a callback');apply(remove,this,['change',callback]);}
  }
  function eventState(value){const data=get(changes,value);if(!data)throw new TypeError('Illegal MediaQueryListEvent invocation');return data;}
  function makeEvent(Type,type,options){
    if(options==null)options=create(null);
    if(typeof options!=='object' && typeof options!=='function')throw new TypeError('Expected event dictionary');
    const event=events.eventObject(Type,type,options),matches=!!options.matches,value=options.media;
    set(changes,event,{matches,media:value===undefined?'':domString(value)});return event;
  }
  class MediaQueryListEvent extends events.Event {
    constructor(type,options={}){if(!arguments.length)throw new TypeError('MediaQueryListEvent requires a type');return makeEvent(new.target,type,options);}
    get media(){return eventState(this).media;}
    get matches(){return eventState(this).matches;}
  }
  define(MediaQueryList.prototype,Symbol.toStringTag,{value:'MediaQueryList',configurable:true});
  define(MediaQueryListEvent.prototype,Symbol.toStringTag,{value:'MediaQueryListEvent',configurable:true});
  events.defineHandlers(MediaQueryList.prototype,['change']);
  function matchMedia(query){
    if(!arguments.length)throw new TypeError('matchMedia requires a query');
    query=domString(query);
    if(query.length>4096 || tracked.length>=4096 || !compiled[query] && textUnits+query.length>131072)throw new DOMException('Media query count or text limit','QuotaExceededError');
    // A component asks the same few questions each time it is made.
    let evaluate=compiled[query];
    if(!evaluate){evaluate=compile(query);compiled[query]=evaluate;textUnits+=query.length;}
    const object=create(MediaQueryList.prototype);events.register(object);
    const record={object,media:query,evaluate,matches:evaluate(columns*10)};set(lists,object,record);append(tracked,record);return object;
  }
  function update(value,height){
    if(height==null)height=rows;
    if(value===columns && height===rows)return false;
    columns=value;rows=height;
    const batch=[];
    for(let index=0;index<tracked.length;index++){
      const record=tracked[index],matches=record.evaluate(columns*10);
      if(matches!==record.matches){record.matches=matches;append(batch,record);}
    }
    for(let index=0;index<batch.length;index++){
      const record=batch[index],init=create(null);init.matches=record.matches;init.media=record.media;
      events.dispatchTrusted(record.object,makeEvent(MediaQueryListEvent,'change',init));
    }
    events.dispatchTrusted(globalThis,new events.UIEvent('resize',{view:globalThis}));
    return true;
  }
  return {matchMedia,MediaQueryList,MediaQueryListEvent,update,condition:compile,width:()=>columns*10,height:()=>rows*16};
})
