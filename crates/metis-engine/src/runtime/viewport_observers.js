// Until the reader's place on the page is known, every target counts as seen, once. After
// that a target is seen while it is on the screen or within two screens of it. Long lists
// are spread across turns to leave room for resource requests.
// Resize observations use the last layout, or without one the sizes the styles state.
((DOMException, Rect, dom) => {
  'use strict';
  const apply=Reflect.apply,freeze=Object.freeze,define=Object.defineProperty;
  const sizes=new dom.WeakMap(),intersections=new dom.WeakMap();
  const watching=new dom.Map(),waiting=new dom.Map();
  const following=new dom.Map();
  let targets=0,queued=false,dirty=false,version=-1,moved=false,early=false;
  const MAX_TARGETS=256,MAX_CHECKS=2048,MAX_LOOKUPS=256;
  // Turns a target without a place waits for the layout that gives it one.
  const PATIENCE=3;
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
      // What was last reported, and whether it has been out of view since,
      // and where it was then.
      data.observed.set(target,{seen:null,away:false,row:null});
      data.pending.set(target,{turns:0});
      following.set(this,data);
      waiting.set(this,data);
      // The first targets of a turn need not wait for its frame. Those observed by the callback
      // do: a list that grows whenever its end is seen would never leave this turn.
      if(!queued && !early){
        queued=early=true;
        dom.queue(()=>{queued=false;intersect();});
      }
    }
    unobserve(target){
      const data=state(intersections,this);
      check(target);
      data.observed.delete(target);data.pending.delete(target);
      if(!data.pending.size)waiting.delete(this);
      if(!data.observed.size)following.delete(this);
    }
    disconnect(){
      const data=state(intersections,this);
      data.observed.clear();data.pending.clear();
      waiting.delete(this);following.delete(this);
    }
    takeRecords(){state(intersections,this);return [];}
  }
  function intersection(target,seen){
    // What is reported as seen covers at least a cell: a page that waits for a visible
    // area before it fetches a picture would never do so for an unmeasured box.
    const {x,y,width,height,omitted}=dom.view(target);
    const rect=omitted?new Rect(0,0,0,0):new Rect(x,y,Math.max(width,10),Math.max(height,16));
    return record(IntersectionObserverEntry,{
      target,isIntersecting:seen,intersectionRatio:seen?1:0,time:dom.time(),
      boundingClientRect:rect,intersectionRect:seen?rect:new Rect(0,0,0,0),rootBounds:null,
    });
  }
  // The page was laid out again or the reader moved: tell what came near and what went away.
  function follow(){
    if(!moved)return;
    moved=false;
    const batch=[];
    let checks=MAX_CHECKS;
    for(const [observer,data] of following){
      const entries=[];
      for(const [target,known] of data.observed){
        if(known.seen===null)continue;
        if(--checks<0)break;
        const near=dom.near(target);
        if(near===null)continue;
        // The end of a list that grew is near again without ever having been two screens away.
        if(!near || dom.pushed(target,known.row))known.away=true;
        // Before the reader's place is known nothing is taken back.
        if(!dom.reading())continue;
        if(near?!known.seen || known.away:known.seen){
          known.seen=near;
          if(near){known.away=false;known.row=dom.row(target);}
          entries.push(intersection(target,near));
        }
      }
      if(entries.length)batch.push({observer,data,entries});
      if(checks<0)break;
    }
    for(const {observer,data,entries} of batch){
      const active=entries.filter(entry=>data.observed.has(entry.target));
      if(active.length)call(observer,data.callback,active,'Intersection observer callback');
    }
  }
  function intersect(){
    let room=dom.available();
    if(!room || !waiting.size)return;
    // Finding a place costs time, so each observer has a share of what a turn may look up.
    const ready=[],share=Math.max(room,Math.floor(MAX_LOOKUPS/waiting.size));
    for(const [observer,data] of waiting){
      let place=0,checks=share;
      for(const [target,wait] of data.pending){
        if(--checks<0)break;
        const near=dom.reading()?dom.near(target):true;
        // The next layout says where it is. A list that watches its own new end would load
        // all of itself if that end counted as seen.
        if(near===null && ++wait.turns<=PATIENCE)continue;
        ready.push({observer,data,target,seen:near!==false,row:dom.row(target)??Infinity,place:place++});
      }
    }
    // The top of the page goes first, and no observer waits for all that another one watches.
    ready.sort((a,b)=>a.row-b.row || a.place-b.place);
    const batch=new dom.Map();
    for(const {observer,data,target,seen,row} of ready){
      if(seen && --room<0)continue;
      data.pending.delete(target);
      const known=data.observed.get(target);
      known.seen=seen;known.away=!seen;known.row=row===Infinity?null:row;
      if(!batch.has(observer))batch.set(observer,{data,entries:[]});
      batch.get(observer).entries.push(intersection(target,seen));
      if(!data.pending.size)waiting.delete(observer);
    }
    batch.forEach(({data,entries},observer)=>
      call(observer,data.callback,entries,'Intersection observer callback'));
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
    moved:()=>{if(following.size)moved=true;},
    follows:()=>following.size>0,
    pending:()=>waiting.size>0 || resizePending() || moved && dom.reading() && dom.steady(),
    frame(){early=false;resize();if(dom.steady())follow();intersect();},
  };
})
