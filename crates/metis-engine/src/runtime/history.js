((DOMException, Event, window, adapters) => {
  'use strict';
  const create = Object.create, define = Object.defineProperty, apply = Reflect.apply;
  const {clone, dispatch, location, origin, reload, string} = adapters;
  const MAX_ENTRIES = 32, MAX_TRAVERSALS = 32, MAX_BYTES = 1048576;
  const entries = [{value:null,bytes:0}], tasks = [];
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
  function update(state,url,replace) {
    // The committed document URL only moves when the broker commits a navigation, so a same-origin URL is
    // accepted and recorded with the entry but location stays where it is. Anything else is refused as in
    // browsers: an address that does not parse, or one for another origin, is a SecurityError.
    if (url !== undefined && url !== null) {
      const target = origin(string(url));
      if (target === null || target !== location.origin)
        throw new DOMException('History URL must be a same-origin address', 'SecurityError');
    }
    const stored = clone(state);
    let nextBytes = bytes + stored.bytes;
    if (replace) nextBytes -= entries[position].bytes;
    else for (let i = position + 1; i < entries.length; i++) nextBytes -= entries[i].bytes;
    if (nextBytes > MAX_BYTES || (!replace && position + 1 >= MAX_ENTRIES))
      throw new DOMException('History storage limit exceeded', 'QuotaExceededError');
    const snapshot = clone(stored.value).value;
    if (!replace) {
      entries.length = position + 1;
      position++;
    }
    define(entries,position,{value:stored,writable:true,enumerable:true,configurable:true});
    current = snapshot;
    bytes = nextBytes;
  }
  function traverse(delta) {
    if (tasks.length >= MAX_TRAVERSALS)
      throw new DOMException('History traversal limit exceeded', 'QuotaExceededError');
    define(tasks,tasks.length,{value:delta,writable:true,enumerable:true,configurable:true});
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
    if (!tasks.length) return;
    const delta = tasks[0];
    for (let i = 1; i < tasks.length; i++) tasks[i-1] = tasks[i];
    tasks.length--;
    if (delta === 0) { reload(); return; }
    const next = position + delta;
    if (next < 0 || next >= entries.length) return;
    const snapshot = clone(entries[next].value).value;
    position = next;
    current = snapshot;
    dispatch(window,new PopStateEvent('popstate',{state:snapshot}));
  }
  return {History,PopStateEvent,history,tick,pending:() => tasks.length > 0};
})
