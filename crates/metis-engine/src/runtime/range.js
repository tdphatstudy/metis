((DOMException, dom) => {
  'use strict';
  const states = new WeakMap(), tracked = [];
  const apply = Reflect.apply, define = Object.defineProperty, create = Object.create;
  const weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const Ref = typeof WeakRef === 'function' ? WeakRef : null;
  const deref = Ref?.prototype.deref;
  const indexOf = Array.prototype.indexOf, slice = String.prototype.slice;
  const parent = dom.parent, children = dom.children;
  const MAX_RANGES = 512, MAX_DEPTH = 512, MAX_TEXT = 1048576;
  function fail(name) { throw new DOMException(name, name); }
  function requireArgs(actual, minimum) { if (actual < minimum) throw new TypeError('Missing Range argument'); }
  function data(range) {
    const state = apply(weakGet,states,[range]);
    if (!state) throw new TypeError('Illegal Range invocation');
    return state;
  }
  function visitTracked(update) {
    let kept = 0;
    for (let i = 0; i < tracked.length; i++) {
      const entry = tracked[i];
      const state = Ref ? apply(weakGet,states,[apply(deref,entry,[])]) : entry;
      if (!state) continue;
      if (update) {
        state.start = update(state.start);
        state.end = update(state.end);
      }
      tracked[kept++] = entry;
    }
    tracked.length = kept;
    if (kept === 0) dom.track(false);
  }
  function register(range,start,end) {
    if (tracked.length >= MAX_RANGES) visitTracked();
    if (tracked.length >= MAX_RANGES) fail('QuotaExceededError');
    const state = {start,end};
    apply(weakSet,states,[range,state]);
    if (!tracked.length) dom.track(true);
    define(tracked,tracked.length,{value:Ref ? new Ref(range) : state,writable:true,configurable:true});
    return range;
  }
  function ancestors(node) {
    const path = [];
    while (node !== null) {
      if (path.length >= MAX_DEPTH) fail('QuotaExceededError');
      define(path,path.length,{value:node});
      node = parent(node);
    }
    return path;
  }
  function index(parentNode,node) { return apply(indexOf,children(parentNode),[node]); }
  function point(node,offset) { return {node,offset}; }
  function order(a,b) {
    if (a.node === b.node) return a.offset === b.offset ? 0 : a.offset < b.offset ? -1 : 1;
    const left = ancestors(a.node), right = ancestors(b.node);
    let i = left.length-1, j = right.length-1;
    if (left[i] !== right[j]) return null;
    while (i >= 0 && j >= 0 && left[i] === right[j]) { i--; j--; }
    const common = left[i+1];
    if (i < 0) return a.offset <= index(common,right[j]) ? -1 : 1;
    if (j < 0) return index(common,left[i]) < b.offset ? -1 : 1;
    return index(common,left[i]) < index(common,right[j]) ? -1 : 1;
  }
  function commonAncestor(state) {
    const left = ancestors(state.start.node), right = ancestors(state.end.node);
    let i = left.length-1, j = right.length-1, common = null;
    while (i >= 0 && j >= 0 && left[i] === right[j]) { common = left[i]; i--; j--; }
    return common;
  }
  function length(node) {
    dom.check(node);
    if (dom.type(node) === 10) fail('InvalidNodeTypeError');
    return dom.text(node)?.length ?? children(node).length;
  }
  function validated(node,offset) {
    dom.check(node);
    offset = +offset >>> 0;
    if (offset > length(node)) fail('IndexSizeError');
    return point(node,offset);
  }
  function adjacent(node,after) {
    dom.check(node);
    const container = parent(node);
    if (!container) fail('InvalidNodeTypeError');
    return point(container,index(container,node)+(after ? 1 : 0));
  }
  function setBoundary(state,side,next) {
    const opposite = side === 'start' ? 'end' : 'start';
    const comparison = order(next,state[opposite]);
    if (comparison === null || (side === 'start' ? comparison > 0 : comparison < 0)) state[opposite] = next;
    state[side] = next;
  }
  class Range {
    constructor() { const initial = point(dom.document(),0); register(this,initial,initial); }
    get startContainer() { return data(this).start.node; }
    get endContainer() { return data(this).end.node; }
    get startOffset() { return data(this).start.offset; }
    get endOffset() { return data(this).end.offset; }
    get collapsed() { const state = data(this); return order(state.start,state.end) === 0; }
    get commonAncestorContainer() { return commonAncestor(data(this)); }
    setStart(node,offset) { const state = data(this); requireArgs(arguments.length,2); setBoundary(state,'start',validated(node,offset)); }
    setEnd(node,offset) { const state = data(this); requireArgs(arguments.length,2); setBoundary(state,'end',validated(node,offset)); }
    setStartBefore(node) { setBoundary(data(this),'start',adjacent(node,false)); }
    setStartAfter(node) { setBoundary(data(this),'start',adjacent(node,true)); }
    setEndBefore(node) { setBoundary(data(this),'end',adjacent(node,false)); }
    setEndAfter(node) { setBoundary(data(this),'end',adjacent(node,true)); }
    collapse(toStart = false) { const state = data(this); if (toStart) state.end = state.start; else state.start = state.end; }
    selectNode(node) {
      const state = data(this), start = adjacent(node,false);
      state.start = start; state.end = point(start.node,start.offset+1);
    }
    selectNodeContents(node) {
      const state = data(this), end = length(node);
      state.start = point(node,0); state.end = point(node,end);
    }
    compareBoundaryPoints(how,other) {
      const state = data(this); requireArgs(arguments.length,2);
      how = +how & 65535;
      const source = data(other);
      if (how > 3) fail('NotSupportedError');
      const result = order(how === 1 || how === 2 ? state.end : state.start,how === 2 || how === 3 ? source.end : source.start);
      if (result === null) fail('WrongDocumentError');
      return result;
    }
    comparePoint(node,offset) {
      const state = data(this); requireArgs(arguments.length,2); dom.check(node);
      offset = +offset >>> 0;
      if (order(point(node,0),state.start) === null) fail('WrongDocumentError');
      const target = validated(node,offset);
      return order(target,state.start) < 0 ? -1 : order(target,state.end) > 0 ? 1 : 0;
    }
    isPointInRange(node,offset) {
      const state = data(this); requireArgs(arguments.length,2); dom.check(node);
      offset = +offset >>> 0;
      if (order(point(node,0),state.start) === null) return false;
      const target = validated(node,offset);
      return order(target,state.start) >= 0 && order(target,state.end) <= 0;
    }
    intersectsNode(node) {
      const state = data(this); dom.check(node);
      if (order(point(node,0),state.start) === null) return false;
      const container = parent(node);
      if (!container) return true;
      const offset = index(container,node);
      return order(point(container,offset),state.end) < 0 && order(point(container,offset+1),state.start) > 0;
    }
    createContextualFragment(markup) {
      const state = data(this); requireArgs(arguments.length,1);
      const source = dom.string(markup);
      return dom.fragment(state.start.node,source);
    }
    cloneRange() { const state = data(this); return register(create(Range.prototype),state.start,state.end); }
    detach() { data(this); }
    toString() {
      const state = data(this), {start,end} = state;
      if (order(start,end) === 0) return '';
      let result = '', active = false, finished = false, visited = 0;
      function visit(node,depth) {
        if (++visited > 50000 || depth >= MAX_DEPTH) fail('QuotaExceededError');
        const type = dom.type(node);
        if (type === 3 || type === 4 || type === 7 || type === 8) {
          if (node === start.node) active = true;
          if (active && (type === 3 || type === 4)) {
            const text = dom.text(node), from = node === start.node ? start.offset : 0;
            const to = node === end.node ? end.offset : text.length;
            if (result.length + to - from > MAX_TEXT) fail('QuotaExceededError');
            result += apply(slice,text,[from,to]);
          }
          if (node === end.node) finished = true;
          return;
        }
        const nodes = children(node);
        for (let i = 0; i <= nodes.length && !finished; i++) {
          if (node === start.node && i === start.offset) active = true;
          if (node === end.node && i === end.offset) finished = true;
          if (!finished && i < nodes.length) visit(nodes[i],depth+1);
        }
      }
      visit(commonAncestor(state),0);
      return result;
    }
  }
  for (const [name,value] of [['START_TO_START',0],['START_TO_END',1],['END_TO_END',2],['END_TO_START',3]]) {
    define(Range,name,{value,enumerable:true});
    define(Range.prototype,name,{value,enumerable:true});
  }
  define(Range.prototype,Symbol.toStringTag,{value:'Range',configurable:true});
  function within(node,ancestor) {
    for (let i = 0; node && i < MAX_DEPTH; i++,node=parent(node)) if (node === ancestor) return true;
    return false;
  }
  return {
    Range,
    create(document) { const initial = point(document,0); return register(create(Range.prototype),initial,initial); },
    inserted(container,index,count) {
      if (tracked.length) visitTracked(p=>p.node===container && p.offset>index ? point(container,p.offset+count):p);
    },
    removed(container,node,index) {
      if (tracked.length) visitTracked(p=>within(p.node,node) ? point(container,index) :
        p.node===container && p.offset>index ? point(container,p.offset-1):p);
    },
    cleared(container) {
      if (tracked.length) visitTracked(p=>within(p.node,container) ? point(container,0):p);
    },
    textChanged(node,offset,removed,inserted) {
      if (tracked.length) visitTracked(p=>p.node!==node || p.offset<=offset ? p :
        point(node,p.offset<=offset+removed ? offset:p.offset-removed+inserted));
    },
    textSplit(node,next,offset,container,index) {
      if (!tracked.length || !container) return;
      visitTracked(p=>p.node===node && p.offset>offset ? point(next,p.offset-offset) :
        p.node===container && p.offset===index ? point(container,index+1):p);
    },
  };
})
