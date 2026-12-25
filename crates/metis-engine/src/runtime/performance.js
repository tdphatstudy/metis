// The performance timeline: marks, measures, the navigation entry and their observers.
// Everything runs on the document clock. Entries are bounded and hold no host data.
((DOMException, adapters) => {
  'use strict';
  const {now, defer, report, clone, navigation, timing, origin} = adapters;
  const apply = Reflect.apply, define = Object.defineProperty, freeze = Object.freeze, finite = Number.isFinite;
  const NativeWeakMap = WeakMap, weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const MAX_ENTRIES = 1000, MAX_OBSERVERS = 64;
  const string = value => {
    if (typeof value === 'symbol') throw new TypeError('Cannot convert a Symbol to DOMString');
    return String(value);
  };
  const token = {}, supported = freeze(['mark', 'measure', 'navigation']);
  const illegal = () => { throw new TypeError('Illegal constructor'); };
  function fill(entry, fields) {
    for (const name of Object.keys(fields)) define(entry, name, {value: fields[name], enumerable: true});
  }
  class PerformanceEntry {
    constructor(key, fields) { if (key !== token) illegal(); fill(this, fields); }
    toJSON() { return {...this}; }
  }
  const detailOf = options => options?.detail == null ? null : clone(options.detail).value;
  function time(value) {
    value = Number(value);
    if (!finite(value) || value < 0) throw new TypeError('Invalid timestamp');
    return value;
  }
  class PerformanceMark extends PerformanceEntry {
    constructor(name, options) {
      if (!arguments.length) throw new TypeError('PerformanceMark requires a name');
      super(token, {name: string(name), entryType: 'mark',
        startTime: options?.startTime === undefined ? now() : time(options.startTime), duration: 0, detail: detailOf(options)});
    }
  }
  class PerformanceMeasure extends PerformanceEntry {}
  class PerformanceNavigationTiming extends PerformanceEntry {}
  // How far the document has come, in milliseconds since the visit began; 0 until it happens.
  const stages = {__proto__: null, domLoading: navigation?.responseEnd ?? 0, domInteractive: 0, domContentLoadedEventStart: 0,
    domContentLoadedEventEnd: 0, domComplete: 0, loadEventStart: 0, loadEventEnd: 0};
  const stage = name => { stages[name] = now(); };
  let entries = navigation
    ? [new PerformanceNavigationTiming(token, {...navigation, redirectCount: 0, initiatorType: 'navigation', type: 'navigate'})] : [];
  for (const entry of entries) {
    for (const name of Object.keys(stages)) if (name !== 'domLoading') define(entry, name, {get: () => stages[name], enumerable: true});
    define(entry, 'duration', {get: () => stages.loadEventEnd, enumerable: true});
  }
  // The first version of these numbers, in absolute time. Every browser still has it.
  class PerformanceTiming {
    constructor(key) { if (key !== token) illegal(); }
    toJSON() { const result = {}; for (const name in this) if (typeof this[name] === 'number') result[name] = this[name]; return result; }
  }
  const absolute = {navigationStart: () => 0, unloadEventStart: null, unloadEventEnd: null, redirectStart: null, redirectEnd: null,
    fetchStart: () => 0, domainLookupStart: () => 0, domainLookupEnd: () => 0, connectStart: () => 0, connectEnd: () => 0,
    secureConnectionStart: null, requestStart: () => 0, responseStart: () => navigation?.responseStart ?? 0,
    responseEnd: () => navigation?.responseEnd ?? 0, domLoading: () => stages.domLoading};
  for (const name of Object.keys(stages)) absolute[name] ??= () => stages[name] || null;
  for (const name of Object.keys(absolute)) define(PerformanceTiming.prototype, name, {enumerable: true, configurable: true,
    get() { const passed = absolute[name]?.(); return passed == null ? 0 : Math.round(origin + passed); }});
  class PerformanceNavigation {
    constructor(key) { if (key !== token) illegal(); }
    get type() { return 0; }
    get redirectCount() { return 0; }
    toJSON() { return {type: this.type, redirectCount: this.redirectCount}; }
  }
  for (const [name, value] of [['TYPE_NAVIGATE', 0], ['TYPE_RELOAD', 1], ['TYPE_BACK_FORWARD', 2], ['TYPE_RESERVED', 255]])
    for (const target of [PerformanceNavigation, PerformanceNavigation.prototype]) define(target, name, {value, enumerable: true});
  const observers = [];
  let scheduled = false;
  const byStart = list => list.sort((a, b) => a.startTime - b.startTime);
  function deliver() {
    scheduled = false;
    for (const state of observers.slice()) {
      if (!state.records.length) continue;
      const records = state.records;
      state.records = [];
      try { apply(state.callback, state.observer, [new PerformanceObserverEntryList(token, records), state.observer, {droppedEntriesCount: 0}]); }
      catch (error) { report(error, 'Performance observer callback'); }
    }
  }
  function notify(state, records) {
    for (const entry of records) if (state.records.length < MAX_ENTRIES) state.records.push(entry);
    // The callback is a task of its own, so one that adds marks cannot hold up the page.
    if (!scheduled && state.records.length) { scheduled = true; defer(deliver); }
  }
  function add(entry) {
    if (entries.length >= MAX_ENTRIES) entries.splice(entries.findIndex(old => old.entryType !== 'navigation'), 1);
    entries.push(entry);
    for (const state of observers) if (state.types.has(entry.entryType)) notify(state, [entry]);
    return entry;
  }
  const queries = {
    getEntries: list => byStart(list.slice()),
    getEntriesByType: (list, type) => byStart(list.filter(entry => entry.entryType === string(type))),
    getEntriesByName: (list, name, type) => byStart(list.filter(entry =>
      entry.name === string(name) && (type === undefined || entry.entryType === string(type)))),
  };
  const lists = new NativeWeakMap();
  class PerformanceObserverEntryList {
    constructor(key, records) { if (key !== token) illegal(); apply(weakSet, lists, [this, records]); }
  }
  for (const name of Object.keys(queries)) define(PerformanceObserverEntryList.prototype, name, {
    value(...args) {
      const list = apply(weakGet, lists, [this]);
      if (!list) throw new TypeError('Illegal PerformanceObserverEntryList invocation');
      return queries[name](list, ...args);
    }, writable: true, enumerable: true, configurable: true,
  });
  const states = new NativeWeakMap();
  function stateOf(observer) {
    const state = apply(weakGet, states, [observer]);
    if (!state) throw new TypeError('Illegal PerformanceObserver invocation');
    return state;
  }
  class PerformanceObserver {
    constructor(callback) {
      if (typeof callback !== 'function') throw new TypeError('PerformanceObserver requires a callback');
      apply(weakSet, states, [this, {observer: this, callback, types: new Set(), records: [], mode: null}]);
    }
    static get supportedEntryTypes() { return supported; }
    observe(options) {
      const state = stateOf(this), many = options?.entryTypes, single = options?.type;
      if ((many === undefined) === (single === undefined)) throw new TypeError('observe requires either entryTypes or type');
      const mode = many === undefined ? 'single' : 'many';
      if (state.mode && state.mode !== mode) throw new DOMException('The observer already uses the other form', 'InvalidModificationError');
      // Types this browser does not record are ignored, as the standard asks.
      const types = (many === undefined ? [single] : Array.from(many)).map(string).filter(type => supported.includes(type));
      if (!types.length) return;
      if (!observers.includes(state)) {
        if (observers.length >= MAX_OBSERVERS) throw new DOMException('Performance observer limit', 'QuotaExceededError');
        observers.push(state);
      }
      state.mode = mode;
      if (many !== undefined) state.types = new Set(types);
      else {
        state.types.add(types[0]);
        if (options.buffered) notify(state, entries.filter(entry => entry.entryType === types[0]));
      }
    }
    disconnect() {
      const state = stateOf(this), at = observers.indexOf(state);
      if (at >= 0) observers.splice(at, 1);
      state.records = []; state.types = new Set(); state.mode = null;
    }
    takeRecords() { const state = stateOf(this), records = state.records; state.records = []; return records; }
  }
  // A measure boundary: a time, a mark's name or a legacy navigation timing field.
  function boundary(value) {
    if (typeof value === 'number') return time(value);
    const name = string(value);
    for (let at = entries.length - 1; at >= 0; at--)
      if (entries[at].entryType === 'mark' && entries[at].name === name) return entries[at].startTime;
    if (timing && Object.hasOwn(timing, name)) return timing[name] - origin;
    throw new DOMException('No mark is named ' + name.slice(0, 80), 'SyntaxError');
  }
  function clear(type, name) {
    entries = entries.filter(entry => entry.entryType !== type || name !== undefined && entry.name !== string(name));
  }
  const methods = {
    mark(name, options) { return add(arguments.length ? new PerformanceMark(name, options) : new PerformanceMark()); },
    measure(name, first, last) {
      if (!arguments.length) throw new TypeError('measure requires a name');
      name = string(name);
      const options = first !== null && typeof first === 'object' ? first : {start: first ?? undefined, end: last ?? undefined};
      const {start, end, duration} = options;
      if (duration !== undefined && start !== undefined && end !== undefined) throw new TypeError('Too many measure boundaries');
      const length = duration === undefined ? undefined : time(duration);
      const to = end !== undefined ? boundary(end) : length !== undefined && start !== undefined ? boundary(start) + length : now();
      const from = start !== undefined ? boundary(start) : length !== undefined ? to - length : 0;
      return add(new PerformanceMeasure(token, {name, entryType: 'measure', startTime: from, duration: to - from, detail: detailOf(options)}));
    },
    clearMarks(name) { clear('mark', name); },
    clearMeasures(name) { clear('measure', name); },
    // No entry is kept for the files a page loads, so there is nothing to clear or to size.
    clearResourceTimings() {},
    setResourceTimingBufferSize() { if (!arguments.length) throw new TypeError('setResourceTimingBufferSize requires a size'); },
    navigation: new PerformanceNavigation(token),
  };
  for (const name of Object.keys(queries)) methods[name] = (...args) => queries[name](entries, ...args);
  // Without a measured visit, as after a redirect, a page is told nothing about its times.
  if (navigation) methods.timing = new PerformanceTiming(token);
  const classes = {PerformanceEntry, PerformanceMark, PerformanceMeasure, PerformanceNavigationTiming,
    PerformanceObserver, PerformanceObserverEntryList, PerformanceTiming, PerformanceNavigation};
  for (const name of Object.keys(classes)) define(classes[name].prototype, Symbol.toStringTag, {value: name, configurable: true});
  return {methods, classes, stage};
})
