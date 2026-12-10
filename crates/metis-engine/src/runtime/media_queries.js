((DOMException, events, initialColumns) => {
  'use strict';
  const apply=Reflect.apply, create=Object.create, define=Object.defineProperty;
  const NativeWeakMap=WeakMap, weakGet=WeakMap.prototype.get, weakSet=WeakMap.prototype.set;
  const string=String, lower=String.prototype.toLowerCase, replace=String.prototype.replace, trim=String.prototype.trim;
  const add=events.EventTarget.prototype.addEventListener, remove=events.EventTarget.prototype.removeEventListener;
  const lists=new NativeWeakMap(), changes=new NativeWeakMap(), tracked=[];
  let columns=initialColumns, textUnits=0;
  function get(map,key){return apply(weakGet,map,[key]);}
  function set(map,key,value){apply(weakSet,map,[key,value]);}
  function domString(value){if(typeof value==='symbol')throw new TypeError('Cannot convert Symbol to DOMString');return string(value);}
  function state(value){const data=get(lists,value);if(!data)throw new TypeError('Illegal MediaQueryList invocation');return data;}
  function append(list,value){define(list,list.length,{value,writable:true,enumerable:true,configurable:true});}
  function clean(value){return apply(trim,apply(lower,apply(replace,value,[/\/\*[\s\S]*?\*\//g,' ']),[]),[]);}
  function condition(name,value,width){
    value=apply(trim,value,[]);
    if(name==='forced-colors')return value==='none'?true:value==='active'?false:null;
    if(name!=='width' && name!=='min-width' && name!=='max-width')return null;
    const number=/^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|ch|em|rem)?$/.exec(value);
    if(!number)return null;
    let pixels=+number[1];if(!Number.isFinite(pixels) || pixels<0 || !number[2] && pixels!==0)return null;
    if(number[2]==='em' || number[2]==='rem')pixels*=16;else if(number[2]==='ch')pixels*=10;
    return name==='min-width'?width>=pixels:name==='max-width'?width<=pixels:Math.abs(width-pixels)<0.01;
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
        const feature=/^\(\s*([a-z-]+)\s*:\s*([^()]*)\)\s*/.exec(query);
        if(!feature){valid=false;break;}append(features,{name:feature[1],value:feature[2]});query=query.slice(feature[0].length);
        if(query){const and=/^and\s+/.exec(query);if(!and){valid=false;break;}query=query.slice(and[0].length);if(!query){valid=false;break;}}
      }
      if(!valid){append(queries,()=>false);continue;}
      append(queries,width=>{
        let matched=kind;
        for(let position=0;position<features.length;position++){
          const feature=features[position],result=condition(feature.name,feature.value,width);if(result===null)return false;matched=matched && result;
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
  function update(value){
    if(value===columns)return false;columns=value;
    const batch=[];
    for(let index=0;index<tracked.length;index++){
      const record=tracked[index],matches=record.evaluate(columns*10);
      if(matches!==record.matches){record.matches=matches;append(batch,record);}
    }
    for(let index=0;index<batch.length;index++){
      const record=batch[index],init=create(null);init.matches=record.matches;init.media=record.media;
      events.dispatchTrusted(record.object,makeEvent(MediaQueryListEvent,'change',init));
    }
    return true;
  }
  return {matchMedia,MediaQueryList,MediaQueryListEvent,update,condition:compile,width:()=>columns*10};
})
