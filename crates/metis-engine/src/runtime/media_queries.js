((DOMException, events, initialColumns, initialRows) => {
  'use strict';
  const apply=Reflect.apply, create=Object.create, define=Object.defineProperty;
  const NativeWeakMap=WeakMap, weakGet=WeakMap.prototype.get, weakSet=WeakMap.prototype.set;
  const string=String, lower=String.prototype.toLowerCase, replace=String.prototype.replace, trim=String.prototype.trim;
  const add=events.EventTarget.prototype.addEventListener, remove=events.EventTarget.prototype.removeEventListener;
  const lists=new NativeWeakMap(), changes=new NativeWeakMap(), tracked=[];
  let columns=initialColumns, rows=initialRows, textUnits=0;
  function get(map,key){return apply(weakGet,map,[key]);}
  function set(map,key,value){apply(weakSet,map,[key,value]);}
  function domString(value){if(typeof value==='symbol')throw new TypeError('Cannot convert Symbol to DOMString');return string(value);}
  function state(value){const data=get(lists,value);if(!data)throw new TypeError('Illegal MediaQueryList invocation');return data;}
  function append(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function clean(value){return apply(trim,apply(lower,apply(replace,value,[/\/\*[\s\S]*?\*\//g,' ']),[]),[]);}
  // Parse a feature once. Unknown features stay invalid even in negated queries.
  function pixels(value){
    const number=/^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|ch|em|rem)?$/.exec(value);
    if(!number)return null;
    let size=+number[1];
    if(size<0 || !number[2] && size!==0)return null;
    if(number[2]==='em' || number[2]==='rem')size*=16;else if(number[2]==='ch')size*=10;
    return Number.isFinite(size)?size:null;
  }
  function compare(a,op,b){
    return (op[op.length-1]==='=' && Math.abs(a-b)<0.01) || (op[0]==='<' && a<b) || (op[0]==='>' && a>b);
  }
  function compileFeature(source){
    const feature=apply(trim,source,[]);
    if(feature==='width' || feature==='height')return ()=>true;
    const pair=/^([a-z-]+)\s*:\s*(\S+)$/.exec(feature);
    if(pair){
      const [,key,value]=pair;
      if(key==='forced-colors')return ['none','active'].includes(value)?()=>value==='none':null;
      if(key==='prefers-reduced-motion')return ['reduce','no-preference'].includes(value)?()=>value==='reduce':null;
      if(key==='orientation')return ['landscape','portrait'].includes(value)?
        (w,h)=>(w>h)===(value==='landscape'):null;
      const match=/^(min-|max-)?(width|height)$/.exec(key),size=pixels(value);
      if(!match || size===null)return null;
      return (w,h)=>{
        const n=match[2]==='width'?w:h;
        return match[1]==='min-'?n>=size:match[1]==='max-'?n<=size:Math.abs(n-size)<0.01;
      };
    }
    const range=/^(?:([^<>=\s]+)\s*(<=?|>=?|=)\s*)?(width|height)(?:\s*(<=?|>=?|=)\s*([^<>=\s]+))?$/.exec(feature);
    if(!range)return null;
    const [,a,left,name,right,b]=range,low=left && pixels(a),high=right && pixels(b);
    if(low===null || high===null || (left && right && (left==='=' || left[0]!==right[0])))return null;
    return (w,h)=>{
      const n=name==='width'?w:h;
      return (!left || compare(low,left,n)) && (!right || compare(n,right,high));
    };
  }
  function compile(source){
    const text=clean(source);if(text==='')return ()=>true;
    const parts=text.split(',');
    const queries=[];
    for(let index=0;index<parts.length;index++){
      let query=apply(trim,parts[index],[]),negate=false,kind=true;
      if(!query){append(queries,()=>false);continue;}
      const type=/^(?:(not|only)\s+)?([a-z-]+)\b/.exec(query);
      if(type){
        negate=type[1]==='not';if(!['all','screen','print'].includes(type[2])){append(queries,()=>false);continue;}
        kind=type[2]!=='print';query=apply(trim,query.slice(type[0].length),[]);
        if(query){const and=/^and\s+/.exec(query);if(!and){append(queries,()=>false);continue;}query=query.slice(and[0].length);}
      }
      const features=[];let valid=true;
      while(query){
        const feature=/^\(([^()]*)\)\s*/.exec(query);
        const test=feature && compileFeature(feature[1]);
        if(!test){valid=false;break;}append(features,test);query=query.slice(feature[0].length);
        if(query){const and=/^and\s+/.exec(query);if(!and){valid=false;break;}query=query.slice(and[0].length);if(!query){valid=false;break;}}
      }
      if(!valid){append(queries,()=>false);continue;}
      append(queries,width=>{
        let matched=kind;
        for(let position=0;position<features.length;position++){
          matched=matched && features[position](width,rows*16);
        }
        return negate?!matched:matched;
      });
    }
    return width=>{for(let index=0;index<queries.length;index++)if(queries[index](width))return true;return false;};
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
    if(query.length>4096 || tracked.length>=256 || textUnits+query.length>131072)throw new DOMException('Media query count or text limit','QuotaExceededError');
    const evaluate=compile(query),object=create(MediaQueryList.prototype);events.register(object);
    const record={object,media:query,evaluate,matches:evaluate(columns*10)};set(lists,object,record);append(tracked,record);textUnits+=query.length;return object;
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
