((DOMException, Event, initialParts, readBase, setComponent) => {
  'use strict';

  // Same-origin History writes can be read by the script immediately. Keep
  // the last broker-confirmed address separate for validation and traversal.
  const keys = ['href', 'origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash'];
  const freeze = Object.freeze;
  const string = String;
  const byteLimit = 8192;
  const callLimit = 32;
  let queued = null;
  let calls = 0;

  function usvString(value, navigation = false) {
    if (typeof value === 'symbol') throw new TypeError('Cannot convert a Symbol to USVString');
    const source = string(value);
    let result = '';
    let bytes = 0;
    for (const character of source) {
      const point = character.codePointAt(0);
      result += point >= 0xD800 && point <= 0xDFFF ? '\uFFFD' : character;
      if (navigation) {
        bytes += point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
        if (bytes > byteLimit) throw new DOMException('Navigation byte limit exceeded', 'QuotaExceededError');
      }
    }
    return result;
  }
  function bounded(value) {
    // Count the UTF-8 representation transported by JSON/Rust, not just JS's
    // UTF-16 length. Lone surrogates have already become replacement characters.
    let bytes = 0;
    for (const character of value) {
      const point = character.codePointAt(0);
      bytes += point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
      if (bytes > byteLimit) throw new DOMException('Navigation byte limit exceeded', 'QuotaExceededError');
    }
    return value;
  }
  function fragment(href) {
    const index = href.indexOf('#');
    return index < 0 ? null : href.slice(index + 1);
  }
  function withoutFragment(href) {
    const index = href.indexOf('#');
    return index < 0 ? href : href.slice(0, index);
  }
  function parts(value) {
    if (!value || typeof value !== 'object') throw new TypeError('Invalid committed Location');
    const result = Object.create(null);
    for (const key of keys) {
      if (typeof value[key] !== 'string') throw new TypeError('Invalid committed Location field');
      result[key] = bounded(value[key]);
      if (/[\u0000-\u001F\u007F-\u009F]/.test(result[key])) throw new TypeError('Invalid committed Location characters');
    }
    if (!['http:', 'https:'].includes(result.protocol)) throw new TypeError('Invalid committed Location scheme');
    const hash = fragment(result.href);
    if (result.hash !== (hash ? '#' + hash : '')) throw new TypeError('Inconsistent committed Location hash');
    return freeze(result);
  }
  if (readBase === undefined) readBase = () => null;
  if (typeof readBase !== 'function' || typeof Event !== 'function') throw new TypeError('Invalid Location bridge');
  let current = parts(initialParts);
  let staged = null;
  const instances = new WeakSet();
  function receiver(value) {
    if (!instances.has(value)) throw new TypeError('Illegal Location invocation');
  }
  function enqueue(kind, value, form) {
    // Convert before reading <base>: conversion itself can mutate the document.
    const target = kind === 'reload' ? '' : usvString(value, true);
    let base = null;
    if (kind !== 'reload') {
      base = readBase();
      if (base !== null && typeof base !== 'string') throw new TypeError('Invalid navigation base candidate');
      if (base !== null) base = usvString(base, true);
    }
    queue(kind,target,base,form);
  }
  function queue(kind,target,base,form) {
    if (calls >= callLimit) throw new DOMException('Navigation call limit exceeded', 'QuotaExceededError');
    calls++;
    const document_url=kind==='reload' ? null : (staged ?? current).href;
    queued = freeze(form ? {kind, target, base, document_url, form} : {kind, target, base, document_url});
  }

  class Location {
    constructor() { throw new TypeError('Illegal constructor'); }
  }
  Object.defineProperty(Location.prototype, Symbol.toStringTag, {value: 'Location', configurable: true});
  const location = Object.create(Location.prototype);
  instances.add(location);
  for (const key of keys) {
    const descriptor = {
      get() { receiver(this); return (staged ?? current)[key]; },
      enumerable: true,
      configurable: false,
    };
    if (key === 'href') descriptor.set = function(value) { receiver(this); enqueue('assign', value); };
    else if (key !== 'origin') descriptor.set = function(value) {
      receiver(this);
      const input=usvString(value,true);
      if (typeof setComponent !== 'function' || !['pathname','search','hash'].includes(key))
        throw new DOMException('Unsupported Location component', 'NotSupportedError');
      const href=(staged ?? current).href;
      const target=setComponent(href,key,input);
      if (key === 'hash' && (fragment(target) ?? '') === (fragment(href) ?? '')) return;
      queue('assign', bounded(target), null);
    };
    Object.defineProperty(location, key, descriptor);
  }
  const operations = {
    assign(value) {
      receiver(this);
      if (arguments.length === 0) throw new TypeError('Location.assign requires a URL');
      enqueue('assign', value);
    },
    replace(value) {
      receiver(this);
      if (arguments.length === 0) throw new TypeError('Location.replace requires a URL');
      enqueue('replace', value);
    },
    reload() { receiver(this); enqueue('reload'); },
    toString() { receiver(this); return (staged ?? current).href; },
  };
  for (const [name, value] of Object.entries(operations)) Object.defineProperty(location, name, {
    value, enumerable: true, configurable: false, writable: false,
  });

  class HashChangeEvent extends Event {
    constructor(type, options = {}) {
      // HashChangeEventInit URL strings are data; do not resolve or fetch them.
      if (arguments.length === 0) throw new TypeError('HashChangeEvent requires an event type');
      if (options === null) options = {};
      if (typeof options !== 'object' && typeof options !== 'function') throw new TypeError('Invalid HashChangeEvent options');
      super(usvString(type), options);
      Object.defineProperties(this, {
        oldURL: {value: usvString(options.oldURL === undefined ? '' : options.oldURL), enumerable: true},
        newURL: {value: usvString(options.newURL === undefined ? '' : options.newURL), enumerable: true},
      });
    }
  }
  Object.defineProperty(HashChangeEvent.prototype, Symbol.toStringTag, {value: 'HashChangeEvent', configurable: true});

  return freeze({
    location,
    Location,
    HashChangeEvent,
    pending() { return queued !== null; },
    // An empty action names the document itself, whatever its <base>.
    submit(action, form) {
      if (action === '') queue('assign', withoutFragment((staged ?? current).href), null, form);
      else enqueue('assign', action, form);
    },
    takeNavigation() { const request = queued; queued = null; calls = 0; return request; },
    stageHistory(value) {
      const next=parts(value);
      if(next.origin!==current.origin)throw new DOMException('Invalid History origin','SecurityError');
      staged=next;
    },
    commit(value, history = false, keepStaged = false) {
      const next = parts(value);
      // Only a broker-approved History change can replace a path or query.
      // An ordinary Location commit is still strictly fragment-only.
      if (next.origin !== current.origin || (!history &&
          (withoutFragment(next.href) !== withoutFragment(current.href)
           || keys.some(key => key !== 'href' && key !== 'hash' && next[key] !== current[key])))) {
        throw new DOMException('Location commit changes the document', 'SecurityError');
      }
      const previous = current;
      current = next;
      if(!keepStaged)staged=null;
      return fragment(previous.href) === fragment(next.href) ? null : new HashChangeEvent('hashchange', {
        oldURL: previous.href, newURL: next.href,
      });
    },
  });
})
