((DOMException, Event, window, adapters) => {
  'use strict';
  const create = Object.create, define = Object.defineProperty, apply = Reflect.apply;
  const {clone, dispatch, location, resolve, reload, string} = adapters;
  const MAX_ENTRIES = 32, MAX_TRAVERSALS = 32, MAX_BYTES = 1048576;
  const entries = [{value:null,bytes:0,url:location.href}], tasks = [], requests = [];
  let position = 0, current = null, bytes = 0;
  const states = new WeakMap(), weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  function stateOf(event) {
    const record = apply(weakGet,states,[event]);
    if (!record) throw new TypeError('Illegal PopStateEvent invocation');
    return record.state;
  }
  class PopStateEvent extends Event {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('PopStateEvent requires a type');
      if (options === null) options = {};
      super(type,options);
      const state = options.state;
      apply(weakSet,states,[this,{state:state === undefined ? null : state}]);
    }
    get state() { return stateOf(this); }
  }
  function receiver(value) {
    if (value !== history) throw new TypeError('Illegal History invocation');
  }
  function append(list,value) {
    define(list,list.length,{value,writable:true,enumerable:true,configurable:true});
  }
  function shift(list) {
    const value=list[0];
    for(let i=1;i<list.length;i++)list[i-1]=list[i];
    list.length--;
    return value;
  }
  function update(state,url,replace) {
    // Consecutive updates resolve against the preceding entry even if the
    // broker has not committed it to the visible address yet.
    const input = url == null ? '' : string(url);
    if (input.length > 8192) throw new DOMException('History URL too long', 'QuotaExceededError');
    const previous = entries[position].url;
    const parts = input === '' ? null : resolve(input,previous);
    if (input !== '' && parts === null)
      throw new DOMException('History URL must be a same-origin address', 'SecurityError');
    const target = parts ? parts.href : previous;
    if (target.length > 8192) throw new DOMException('History URL too long', 'QuotaExceededError');
    const stored = {...clone(state),url:target};
    let nextBytes = bytes + stored.bytes;
    if (replace) nextBytes -= entries[position].bytes;
    else for (let i = position + 1; i < entries.length; i++) nextBytes -= entries[i].bytes;
    const notify = !replace || target !== entries[position].url;
    if (nextBytes > MAX_BYTES || (!replace && position + 1 >= MAX_ENTRIES)
        || (notify && requests.length >= MAX_ENTRIES))
      throw new DOMException('History storage limit exceeded', 'QuotaExceededError');
    const snapshot = clone(stored.value).value;
    if(parts)adapters.stageHistory(parts);
    if (!replace) {
      entries.length = position + 1;
      position++;
    }
    define(entries,position,{value:stored,writable:true,enumerable:true,configurable:true});
    current = snapshot;
    bytes = nextBytes;
    if(notify)append(requests,{kind:replace?'replace_state':'push_state',target,base:null});
  }
  function traverse(delta) {
    if (tasks.length >= MAX_TRAVERSALS)
      throw new DOMException('History traversal limit exceeded', 'QuotaExceededError');
    append(tasks,delta);
  }
  class History {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { receiver(this); return entries.length; }
    get state() { receiver(this); return current; }
    pushState(state,unused,url) {
      receiver(this);
      if (arguments.length < 2) throw new TypeError('pushState requires two arguments');
      string(unused);
      update(state,url,false);
    }
    replaceState(state,unused,url) {
      receiver(this);
      if (arguments.length < 2) throw new TypeError('replaceState requires two arguments');
      string(unused);
      update(state,url,true);
    }
    back() { receiver(this); traverse(-1); }
    forward() { receiver(this); traverse(1); }
    go(delta) { receiver(this); traverse(+delta >> 0); }
  }
  const history = create(History.prototype);
  define(History.prototype,Symbol.toStringTag,{value:'History',configurable:true});
  define(PopStateEvent.prototype,Symbol.toStringTag,{value:'PopStateEvent',configurable:true});
  function tick() {
    if (!tasks.length || requests.length) return;
    const delta = shift(tasks);
    if (delta === 0) { reload(); return; }
    const next = position + delta;
    if (next < 0 || next >= entries.length) return;
    append(requests,{kind:{traverse_state:{delta}},target:entries[next].url,base:null});
  }
  function commit(parts,kind) {
    if (kind==='push_state' || kind==='replace_state') {
      // Earlier acknowledgments must not rewind a later write in this turn.
      adapters.commit(parts,true,requests.length>0);
      return;
    }
    if (typeof kind==='object' && kind.traverse_state) {
      const delta=kind.traverse_state.delta, next=position+delta;
      if (!delta || next<0 || next>=entries.length || entries[next].url!==parts.href)
        throw new DOMException('Unknown history destination','SecurityError');
      const snapshot=clone(entries[next].value).value;
      const hash=adapters.commit(parts,true);
      position=next;
      current=snapshot;
      dispatch(window,new PopStateEvent('popstate',{state:snapshot}));
      if(hash)dispatch(window,hash);
      return;
    }
    const hash=adapters.commit(parts);
    if(!hash)return;
    if(kind==='replace'){
      entries[position].url=parts.href;
    }else{
      // Browser and script fragment changes share the same traversal order.
      for(let i=position+1;i<entries.length;i++)bytes-=entries[i].bytes;
      entries.length=position+1;
      if(entries.length===MAX_ENTRIES)bytes-=shift(entries).bytes;
      append(entries,{value:null,bytes:0,url:parts.href});
      position=entries.length-1;
      current=null;
    }
    dispatch(window,hash);
  }
  return {History,PopStateEvent,history,tick,commit,
    takeNavigation:()=>requests.length?shift(requests):null,
    pending:() => tasks.length > 0 || requests.length > 0};
})
