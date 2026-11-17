((DOMException, adapters) => {
  'use strict';
  const apply = Reflect.apply, define = Object.defineProperty, create = Object.create;
  const NativeWeakMap = WeakMap, NativeTypeError = TypeError;
  const weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const get = (map, key) => apply(weakGet, map, [key]);
  const set = (map, key, value) => apply(weakSet, map, [key, value]);
  const states = new NativeWeakMap();
  let indexes = new NativeWeakMap(), cachedVersion = -1;
  const NodeFilter = () => { throw new NativeTypeError('Illegal constructor'); };
  const constants = {
    FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3,
    SHOW_ALL: 0xFFFFFFFF, SHOW_ELEMENT: 1, SHOW_ATTRIBUTE: 2, SHOW_TEXT: 4,
    SHOW_CDATA_SECTION: 8, SHOW_ENTITY_REFERENCE: 16, SHOW_ENTITY: 32,
    SHOW_PROCESSING_INSTRUCTION: 64, SHOW_COMMENT: 128, SHOW_DOCUMENT: 256,
    SHOW_DOCUMENT_TYPE: 512, SHOW_DOCUMENT_FRAGMENT: 1024, SHOW_NOTATION: 2048
  };
  for (const name of Object.keys(constants)) define(NodeFilter, name, {value: constants[name], enumerable: true});
  function data(value) {
    const state = get(states, value);
    if (!state) throw new NativeTypeError('Illegal TreeWalker invocation');
    return state;
  }
  function nodeCheck(node) {
    if (!adapters.isNode(node)) throw new NativeTypeError('Expected Node');
    return node;
  }
  function step(work) {
    if (--work.remaining < 0) throw new DOMException('Tree traversal operation limit', 'QuotaExceededError');
  }
  function parent(node, work) { step(work); return adapters.parent(node); }
  function child(node, last, work) {
    step(work); const children = adapters.children(node);
    return children[last ? children.length - 1 : 0] || null;
  }
  function sibling(node, previous, work) {
    step(work); const container = adapters.parent(node);
    if (container === null) return null;
    const children = adapters.children(container), version = adapters.version();
    if (cachedVersion !== version) { indexes = new NativeWeakMap(); cachedVersion = version; }
    let index = get(indexes, container), position = index ? get(index.positions, node) : undefined;
    if (!index || index.children !== children || index.length !== children.length || position === undefined || children[position] !== node) {
      const positions = new NativeWeakMap();
      for (let offset = 0; offset < children.length; offset++) { step(work); set(positions, nodeCheck(children[offset]), offset); }
      index = {children, length: children.length, positions}; set(indexes, container, index);
      position = get(positions, node);
    }
    return position === undefined ? null : children[position + (previous ? -1 : 1)] || null;
  }
  function accept(state, node, work) {
    step(work); nodeCheck(node);
    if (state.active) throw new DOMException('Recursive TreeWalker filter invocation', 'InvalidStateError');
    const type = adapters.type(node);
    if (type < 1 || type > 32 || !(state.mask & (1 << (type - 1)))) return 3;
    if (state.filter === null) return 1;
    state.active = true;
    try {
      const callback = typeof state.filter === 'function' ? state.filter : state.filter.acceptNode;
      if (typeof callback !== 'function') throw new NativeTypeError('Expected acceptNode callback');
      // Callable callback interfaces use undefined as this; object operations
      // use the callback object. Conversion is part of the active invocation.
      return +apply(callback, typeof state.filter === 'function' ? undefined : state.filter, [node]) & 65535;
    } finally { state.active = false; }
  }
  function children(state, last, work) {
    let node = child(state.current, last, work);
    while (node !== null) {
      const result = accept(state, node, work);
      if (result === 1) { state.current = node; return node; }
      if (result === 3) {
        const descendant = child(node, last, work);
        if (descendant !== null) { node = descendant; continue; }
      }
      while (node !== null) {
        const adjacent = sibling(node, last, work);
        if (adjacent !== null) { node = adjacent; break; }
        const ancestor = parent(node, work);
        if (ancestor === null || ancestor === state.root || ancestor === state.current) return null;
        node = ancestor;
      }
    }
    return null;
  }
  function siblings(state, previous, work) {
    let node = state.current;
    if (node === state.root) return null;
    while (true) {
      let adjacent = sibling(node, previous, work);
      while (adjacent !== null) {
        node = adjacent;
        const result = accept(state, node, work);
        if (result === 1) { state.current = node; return node; }
        adjacent = child(node, previous, work);
        if (result === 2 || adjacent === null) adjacent = sibling(node, previous, work);
      }
      node = parent(node, work);
      if (node === null || node === state.root) return null;
      if (accept(state, node, work) === 1) return null;
    }
  }
  class TreeWalker {
    constructor() { throw new NativeTypeError('Illegal constructor'); }
    get root() { return data(this).root; }
    get whatToShow() { return data(this).mask; }
    get filter() { return data(this).filter; }
    get currentNode() { return data(this).current; }
    set currentNode(node) { const state = data(this); state.current = nodeCheck(node); }
    parentNode() {
      const state = data(this), work = {remaining: 1_000_000}; let node = state.current;
      while (node !== null && node !== state.root) {
        node = parent(node, work);
        if (node !== null && accept(state, node, work) === 1) { state.current = node; return node; }
      }
      return null;
    }
    firstChild() { return children(data(this), false, {remaining: 1_000_000}); }
    lastChild() { return children(data(this), true, {remaining: 1_000_000}); }
    previousSibling() { return siblings(data(this), true, {remaining: 1_000_000}); }
    nextSibling() { return siblings(data(this), false, {remaining: 1_000_000}); }
    previousNode() {
      const state = data(this), work = {remaining: 1_000_000}; let node = state.current;
      while (node !== state.root) {
        let adjacent = sibling(node, true, work);
        while (adjacent !== null) {
          node = adjacent; let result = accept(state, node, work), last;
          while (result !== 2 && (last = child(node, true, work)) !== null) {
            node = last; result = accept(state, node, work);
          }
          if (result === 1) { state.current = node; return node; }
          adjacent = sibling(node, true, work);
        }
        const ancestor = parent(node, work);
        if (node === state.root || ancestor === null) return null;
        node = ancestor;
        if (accept(state, node, work) === 1) { state.current = node; return node; }
      }
      return null;
    }
    nextNode() {
      const state = data(this), work = {remaining: 1_000_000}; let node = state.current, result = 1;
      while (true) {
        let first;
        while (result !== 2 && (first = child(node, false, work)) !== null) {
          node = first; result = accept(state, node, work);
          if (result === 1) { state.current = node; return node; }
        }
        let adjacent = null, temporary = node;
        while (temporary !== null) {
          if (temporary === state.root) return null;
          adjacent = sibling(temporary, false, work);
          if (adjacent !== null) break;
          temporary = parent(temporary, work);
        }
        if (adjacent === null) return null;
        node = adjacent; result = accept(state, node, work);
        if (result === 1) { state.current = node; return node; }
      }
    }
  }
  define(TreeWalker.prototype, Symbol.toStringTag, {value: 'TreeWalker', configurable: true});
  function createWalker(root, mask = 0xFFFFFFFF, filter = null) {
    nodeCheck(root); mask = +mask >>> 0;
    if (filter !== null && typeof filter !== 'object' && typeof filter !== 'function') throw new NativeTypeError('Expected NodeFilter object');
    const object = create(TreeWalker.prototype);
    set(states, object, {root, current: root, mask, filter, active: false});
    return object;
  }
  return {TreeWalker, NodeFilter, create: createWalker};
})
