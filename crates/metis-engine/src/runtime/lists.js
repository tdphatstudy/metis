// NodeList and HTMLCollection. A live list looks at the tree when it is read; the list a query
// returns is a fixed copy. Pages never receive the arrays the tree itself is made of.
(adapters => {
  'use strict';
  const {string, attribute, version, WeakMap} = adapters;
  const define = Object.defineProperty, create = Object.create, apply = Reflect.apply;
  const reflectGet = Reflect.get, reflectHas = Reflect.has, reflectKeys = Reflect.ownKeys;
  const describe = Reflect.getOwnPropertyDescriptor, reflectDefine = Reflect.defineProperty;
  const reflectDelete = Reflect.deleteProperty, reflectSet = Reflect.set;
  const NativeProxy = Proxy, own = Object.hasOwn, array = Array.prototype;
  const readers = new WeakMap(), owners = new WeakMap();
  function read(self) {
    const reader = readers.get(self);
    if (!reader) throw new TypeError('Illegal collection receiver');
    return reader();
  }
  const at = (list, index) => { index = +index >>> 0; return index < list.length ? list[index] : null; };
  const need = (count, what) => { if (!count) throw new TypeError(what + ' is required'); };
  class NodeList {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return read(this).length; }
    item(index) { need(arguments.length, 'An index'); return at(read(this), index); }
  }
  for (const name of ['forEach', 'entries', 'keys', 'values'])
    define(NodeList.prototype, name, {value: array[name], writable: true, enumerable: true, configurable: true});
  function named(list, name) {
    if (name !== '') for (let i = 0; i < list.length; i++)
      if (attribute(list[i], 'id') === name || attribute(list[i], 'name') === name) return list[i];
    return null;
  }
  class HTMLCollection {
    constructor() { throw new TypeError('Illegal constructor'); }
    get length() { return read(this).length; }
    item(index) { need(arguments.length, 'An index'); return at(read(this), index); }
    namedItem(name) { need(arguments.length, 'A name'); return named(read(this), string(name)); }
  }
  for (const type of [NodeList, HTMLCollection]) {
    for (const name of ['length', 'item', 'namedItem']) {
      const found = describe(type.prototype, name);
      if (found) define(type.prototype, name, {...found, enumerable: true});
    }
    define(type.prototype, Symbol.iterator, {value: array.values, writable: true, configurable: true});
    define(type.prototype, Symbol.toStringTag, {value: type.name, configurable: true});
  }
  // An index is written "0", "1"…: never "01" or "1.0".
  const indexOf = key => {
    if (typeof key !== 'string' || !(key[0] >= '0' && key[0] <= '9')) return -1;
    const index = key >>> 0;
    return index + '' === key && index < 4294967295 ? index : -1;
  };
  const byName = (target, key) => typeof key === 'string' && names.has(target) && !reflectHas(target, key) ? named(read(target), key) : null;
  const names = new WeakMap(), setters = new WeakMap();
  const handler = {
    get(target, key, receiver) {
      const index = indexOf(key);
      if (index >= 0) return read(target)[index];
      return byName(target, key) ?? reflectGet(target, key, receiver);
    },
    has(target, key) {
      const index = indexOf(key);
      return index >= 0 ? index < read(target).length : reflectHas(target, key) || byName(target, key) !== null;
    },
    set(target, key, value, receiver) {
      const index = indexOf(key);
      if (index < 0) return reflectSet(target, key, value, receiver);
      const assign = setters.get(target);
      if (assign) assign(index, value);
      return !!assign;
    },
    defineProperty(target, key, property) { return indexOf(key) < 0 && reflectDefine(target, key, property); },
    deleteProperty(target, key) {
      const index = indexOf(key);
      return index >= 0 ? index >= read(target).length : reflectDelete(target, key);
    },
    getOwnPropertyDescriptor(target, key) {
      const index = indexOf(key);
      if (index >= 0) {
        const list = read(target);
        return index < list.length ? {value: list[index], writable: false, enumerable: true, configurable: true} : undefined;
      }
      const value = byName(target, key);
      return value === null ? describe(target, key) : {value, writable: false, enumerable: false, configurable: true};
    },
    ownKeys(target) {
      const list = read(target), keys = [], seen = create(null);
      const add = key => { if (!own(seen, key)) { seen[key] = true; define(keys, keys.length, {value: key, writable: true, enumerable: true, configurable: true}); } };
      for (let i = 0; i < list.length; i++) add(i + '');
      if (names.has(target)) for (let i = 0; i < list.length; i++) for (const name of ['id', 'name']) {
        const value = attribute(list[i], name);
        if (value && !reflectHas(target, value)) add(value);
      }
      const rest = reflectKeys(target);
      for (let i = 0; i < rest.length; i++) add(rest[i]);
      return keys;
    },
    preventExtensions() { return false; },
  };
  // `volatile` lists depend on state that changes without a change of the tree.
  function live(type, entries, owner, {volatile = false, assign} = {}) {
    let seen = -1, list = null;
    const target = create(type.prototype), reader = () => {
      if (volatile || seen !== version()) { list = entries(); seen = version(); }
      return list;
    };
    const result = new NativeProxy(target, handler);
    readers.set(target, reader); readers.set(result, reader);
    if (type !== NodeList) names.set(target, true);
    if (assign) setters.set(target, assign);
    if (owner) owners.set(result, owner);
    return result;
  }
  // One list for each node and kind, so that `node.children === node.children`.
  const kept = new WeakMap();
  function keep(node, kind, type, entries, extra) {
    let lists = kept.get(node);
    if (!lists) kept.set(node, lists = create(null));
    return lists[kind] ??= live(type, entries, node, extra);
  }
  function fixed(list) {
    const result = create(NodeList.prototype);
    for (let i = 0; i < list.length; i++)
      define(result, i, {value: list[i], writable: false, enumerable: true, configurable: true});
    readers.set(result, () => list);
    return result;
  }
  return {NodeList, HTMLCollection, live, keep, fixed, owner: self => {
    const node = owners.get(self);
    if (!node) throw new TypeError('Illegal collection receiver');
    return node;
  }};
})
