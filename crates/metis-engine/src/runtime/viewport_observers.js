// Terminal documents have no off-screen pixel map. Deliver each intersection
// once, spreading long lists across turns to leave room for resource requests.
// Resize observations use the last layout, or without one the sizes the styles state.
((DOMException, Rect, dom) => {
  'use strict';
  const apply=Reflect.apply,freeze=Object.freeze,define=Object.defineProperty;
  const sizes=new dom.WeakMap(),intersections=new dom.WeakMap();
  const watching=new dom.Map(),waiting=new dom.Map();
  let targets=0,queued=false,dirty=false,version=-1;
  const MAX_TARGETS=256;
  const records=new dom.WeakMap();
  // The fields are read through the prototype, where pages look for them to tell a complete
  // observer from one they must replace.
  function fields(type,names){
    for(const name of names)define(type.prototype,name,{get(){return state(records,this)[name];},enumerable:true,configurable:true});
  }
  function record(type,values){
    const entry=Object.create(type.prototype);
    records.set(entry,values);
    return entry;
  }
  function state(map,object){
    const data=map.get(object);
    if(!data)throw new TypeError('Illegal observer receiver');
    return data;
  }
  function check(target){
    if(!dom.element(target))throw new TypeError('An Element is required');
  }
  function call(observer,callback,entries,label){
    try{apply(callback,observer,[entries,observer]);}
    catch(error){dom.report(error,label);}
  }
  class ResizeObserverSize {
    constructor(){throw new TypeError('Illegal constructor');}
  }
  class ResizeObserverEntry {
    constructor(){throw new TypeError('Illegal constructor');}
  }
  class ResizeObserver {
    constructor(callback){
      if(typeof callback!=='function')throw new TypeError('ResizeObserver requires a callback');
      sizes.set(this,{callback,observed:new dom.Map()});
    }
    observe(target,options={}){
      const data=state(sizes,this);
      check(target);
      const box=dom.string(options?.box??'content-box');
      if(box!=='content-box' && box!=='border-box' && box!=='device-pixel-content-box')
        throw new TypeError('Unknown box option');
      const previous=data.observed.get(target);
      if(previous?.box===box)return;
      if(!previous && targets>=MAX_TARGETS)throw new DOMException('Resize observer target limit','QuotaExceededError');
      if(!previous)targets++;
      data.observed.set(target,{box,width:null,height:null});
      watching.set(this,data);
      dirty=true;
    }
    unobserve(target){
      const data=state(sizes,this);
      check(target);
      if(data.observed.delete(target))targets--;
      if(!data.observed.size)watching.delete(this);
    }
    disconnect(){
      const data=state(sizes,this);
      targets-=data.observed.size;
      data.observed.clear();
      watching.delete(this);
    }
  }
  function resizeEntry(target,{width,height}){
    const size=record(ResizeObserverSize,{inlineSize:width,blockSize:height});
    const box=freeze([size]);
    return record(ResizeObserverEntry,{
      target,contentRect:new Rect(0,0,width,height),contentBoxSize:box,
      borderBoxSize:box,devicePixelContentBoxSize:box,
    });
  }
  function resizePending(){
    return targets>0 && dom.steady() && (dirty || version!==dom.version());
  }
  function resize(){
    if(!resizePending())return;
    dirty=false;
    version=dom.version();
    const batch=[];
    // Snapshot the sizes before any callback mutates the tree. A layout change
    // made by a callback can only generate another notification on a later turn.
    for(const [observer,data] of watching){
      const entries=[];
      for(const [target,last] of data.observed){
        const actual=dom.content(target);
        if(actual.width===last.width && actual.height===last.height)continue;
        last.width=actual.width;
        last.height=actual.height;
        entries.push(resizeEntry(target,actual));
      }
      if(entries.length)batch.push({observer,data,entries});
    }
    for(const {observer,data,entries} of batch){
      const active=entries.filter(entry=>data.observed.has(entry.target));
      if(active.length)call(observer,data.callback,active,'Resize observer callback');
    }
  }
  class IntersectionObserverEntry {
    constructor(){throw new TypeError('Illegal constructor');}
  }
  class IntersectionObserver {
    constructor(callback){
      if(typeof callback!=='function')throw new TypeError('IntersectionObserver requires a callback');
      intersections.set(this,{callback,observed:new dom.Map(),pending:new dom.Map()});
    }
    get root(){state(intersections,this);return null;}
    get rootMargin(){state(intersections,this);return '0px';}
    get thresholds(){state(intersections,this);return [0];}
    observe(target){
      const data=state(intersections,this);
      check(target);
      if(data.observed.has(target) || data.observed.size>=MAX_TARGETS)return;
      data.observed.set(target,true);
      data.pending.set(target,true);
      waiting.set(this,data);
      if(!queued){
        queued=true;
        dom.queue(()=>{queued=false;intersect();});
      }
    }
    unobserve(target){
      const data=state(intersections,this);
      check(target);
      data.observed.delete(target);data.pending.delete(target);
      if(!data.pending.size)waiting.delete(this);
    }
    disconnect(){
      const data=state(intersections,this);
      data.observed.clear();data.pending.clear();
      waiting.delete(this);
    }
    takeRecords(){state(intersections,this);return [];}
  }
  function intersect(){
    let remaining=dom.available();
    if(!remaining || !waiting.size)return;
    const batch=[];
    for(const [observer,data] of waiting){
      const entries=[];
      for(const [target] of data.pending){
        data.pending.delete(target);
        // What is reported as seen covers at least a cell: a page that waits for a visible
        // area before it fetches a picture would never do so for an unmeasured box.
        const {width,height,omitted}=dom.measure(target);
        const rect=omitted?new Rect(0,0,0,0):new Rect(0,0,Math.max(width,10),Math.max(height,16));
        entries.push(record(IntersectionObserverEntry,{
          target,isIntersecting:true,intersectionRatio:1,time:dom.time(),
          boundingClientRect:rect,intersectionRect:rect,rootBounds:null,
        }));
        if(--remaining===0)break;
      }
      if(!data.pending.size)waiting.delete(observer);
      if(entries.length)batch.push({observer,data,entries});
      if(!remaining)break;
    }
    for(const {observer,data,entries} of batch)
      call(observer,data.callback,entries,'Intersection observer callback');
  }
  fields(ResizeObserverSize,['inlineSize','blockSize']);
  fields(ResizeObserverEntry,['target','contentRect','borderBoxSize','contentBoxSize','devicePixelContentBoxSize']);
  fields(IntersectionObserverEntry,['time','rootBounds','boundingClientRect','intersectionRect','isIntersecting','intersectionRatio','target']);
  const classes={ResizeObserver,ResizeObserverEntry,ResizeObserverSize,IntersectionObserver,IntersectionObserverEntry};
  for(const type of Object.values(classes))
    define(type.prototype,Symbol.toStringTag,{value:type.name,configurable:true});
  return {
    classes,
    changed:()=>{dirty=true;},
    pending:()=>waiting.size>0 || resizePending(),
    frame(){resize();intersect();},
  };
})
