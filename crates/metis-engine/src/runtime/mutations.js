((DOMException, multiplier, adapters) => {
  'use strict';
  const apply = Reflect.apply, define = Object.defineProperty, create = Object.create, freeze = Object.freeze;
  const NativeWeakMap = WeakMap, NativePromise = Promise, NativeTypeError = TypeError, NativeRangeError = RangeError;
  const weakGet = WeakMap.prototype.get, weakSet = WeakMap.prototype.set;
  const splice = Array.prototype.splice, indexOf = Array.prototype.indexOf, sort = Array.prototype.sort;
  const arrayFrom = Array.from, NativeArray = Array, nativeString = String, iteratorSymbol = Symbol.iterator;
  const promiseThen = Promise.prototype.then, deleteProperty = Reflect.deleteProperty;
  function privateList(){const result=[];define(result,'constructor',{value:undefined,configurable:true});return result;}
  function append(array,value){define(array,array.length,{value,writable:true,enumerable:true,configurable:true});}

  const observers = new NativeWeakMap(), records = new NativeWeakMap(), targets = new NativeWeakMap();
  const get = (map, key) => apply(weakGet, map, [key]);
  const set = (map, key, value) => apply(weakSet, map, [key, value]);
  const MAX_ACTIVE = 64, MAX_REGISTRATIONS = 256, MAX_TRANSIENTS = 256 * Math.min(multiplier, 4);
  const MAX_RECORDS = 1024 * multiplier, MAX_TEXT = 1_048_576, MAX_REFERENCES = 32_768;
  let active = 0, registrations = 0, subtrees = 0, transients = 0, queued = 0, retained = 0, references = 0, sequence = 0;
  let pending = privateList(), delivering = null, scheduled = false, ancestryWarning = false;
  // Own the scheduling promise's constructor so a page's Promise species or
  // prototype replacements cannot intercept/replace our microtask delivery.
  const resolved = NativePromise.resolve();
  const constructor = create(null);
  define(constructor, Symbol.species, {value: NativePromise});
  define(resolved, 'constructor', {value: freeze(constructor)});
  function domString(value) {
    if (typeof value === 'symbol') throw new NativeTypeError('Cannot convert a Symbol to DOMString');
    return nativeString(value);
  }
  function state(value) {
    const data = get(observers, value);
    if (!data) throw new NativeTypeError('Illegal MutationObserver invocation');
    return data;
  }
  function record(value) {
    const data = get(records, value);
    if (!data) throw new NativeTypeError('Illegal MutationRecord invocation');
    return data;
  }
  function report(message) {
    adapters.reportError(new NativeRangeError(message), 'Mutation observer callback');
  }
  function quota(message) { throw new DOMException(message, 'QuotaExceededError'); }
  function options(value) {
    if (value === undefined || value === null || (typeof value !== 'object' && typeof value !== 'function')) {
      throw new NativeTypeError('MutationObserver options require a dictionary');
    }
    // WebIDL dictionaries read members in lexicographic order.
    const filterValue = value.attributeFilter;
    let filter = null, filterUnits = 0, filterCount = 0;
    if (filterValue !== undefined) {
      if (filterValue === null || (typeof filterValue !== 'object' && typeof filterValue !== 'function')) throw new NativeTypeError('Expected attributeFilter sequence');
      const iterator=filterValue[iteratorSymbol];
      if(typeof iterator!=='function')throw new NativeTypeError('Expected iterable attributeFilter');
      const iterable={[iteratorSymbol](){return apply(iterator,filterValue,[]);}};
      filter = apply(arrayFrom, NativeArray, [iterable, item => {
        if (++filterCount > 128) quota('Mutation attribute filter count limit');
        const name = domString(item); filterUnits += name.length;
        if (filterUnits > 8192) quota('Mutation attribute filter text limit');
        return name;
      }]);
      if (filter.length > 128) quota('Mutation attribute filter count limit');
    }
    const oldAttributeValue = value.attributeOldValue, attributesValue = value.attributes, characterValue = value.characterData;
    const oldCharacterValue = value.characterDataOldValue, childList = !!value.childList, subtree = !!value.subtree;
    const attributes = attributesValue === undefined ? oldAttributeValue !== undefined || filter !== null : !!attributesValue;
    const characterData = characterValue === undefined ? oldCharacterValue !== undefined : !!characterValue;
    const attributeOldValue = !!oldAttributeValue, characterDataOldValue = !!oldCharacterValue;
    if (!childList && !attributes && !characterData || !attributes && (attributeOldValue || filter !== null) || !characterData && characterDataOldValue) {
      throw new NativeTypeError('Inconsistent MutationObserver options');
    }
    return {attributes, characterData, childList, subtree, attributeOldValue, characterDataOldValue, filter};
  }
  function registry(target) {
    let list = get(targets, target);
    if (!list) { list = privateList(); set(targets, target, list); }
    return list;
  }
  function removeEntry(entry) {
    const list = get(targets, entry.target);
    const position = list ? apply(indexOf, list, [entry]) : -1;
    if (position >= 0) apply(splice, list, [position, 1]);
  }
  function clearTransients(observer, source = null) {
    for (let index = observer.transients.length - 1; index >= 0; index--) {
      const entry = observer.transients[index];
      if (source !== null && entry.source !== source) continue;
      removeEntry(entry); apply(splice, observer.transients, [index, 1]); transients--;
    }
  }
  function drain(observer, discard = false) {
    const result = observer.records;
    queued -= result.length; retained -= observer.units; references -= observer.references;
    observer.records = privateList(); observer.units = 0; observer.references = 0;
    if (discard) return;
    for (let index = 0; index < result.length; index++) {
      const object = create(MutationRecord.prototype);
      set(records, object, result[index]);
      result[index] = object;
    }
    deleteProperty(result,'constructor');return result;
  }
  function removePending(observer) {
    if (!observer.pending) return;
    const position = apply(indexOf, pending, [observer]);
    if (position >= 0) apply(splice, pending, [position, 1]);
    observer.pending = false;
  }
  function disconnect(observer) {
    if (observer.registrations.length) active--;
    for (let index = 0; index < observer.registrations.length; index++) {const entry=observer.registrations[index];if(entry.options.subtree)subtrees--;removeEntry(entry);}
    registrations -= observer.registrations.length; observer.registrations = privateList();
    clearTransients(observer); drain(observer, true); removePending(observer);
  }
  function disable(observer, reason) {
    if (observer.disabled) return;
    disconnect(observer); observer.disabled = true;
    report('Mutation observer disabled: ' + reason);
  }
  // Slot notifications share the observer microtask, after observer callbacks.
  let collectSlots = null;
  function signalSlots(collect) {
    collectSlots = collect;
    schedule();
  }
  function enqueue(observer) {
    if (!observer.pending) { observer.pending = true; append(pending,observer); }
    schedule();
  }
  function schedule() {
    if (!scheduled) { scheduled = true; apply(promiseThen, resolved, [notify]); }
  }
  function notify() {
    scheduled = false;
    const collect = collectSlots; collectSlots = null;
    const dispatchSlots = collect?.();
    const list = pending; pending = privateList(); delivering = list;
    apply(sort, list, [(a, b) => a.index - b.index]);
    for (let index = 0; index < list.length; index++) list[index].pending = false;
    try {
      for (let index = 0; index < list.length; index++) {
        const observer = list[index];
        clearTransients(observer);
        try {
          const batch = drain(observer);
          if (batch.length && !observer.disabled) apply(observer.callback, observer.object, [batch, observer.object]);
        }
        catch (error) { adapters.reportError(error, 'Mutation observer callback'); }
      }
    } finally { delivering = null; }
    dispatchSlots?.();
  }
  function makeRecordRoom(observer) {
    if (queued < MAX_RECORDS) return true;
    let largest = observer;
    // Charge overflow against the heaviest queue. A new observer should not
    // lose all observation because an unrelated observer filled the pool.
    for (let phase = 0; phase < 2; phase++) {
      const list = phase === 0 ? pending : delivering;
      if (!list) continue;
      for (let index = 0; index < list.length; index++) {
        const candidate = list[index];
        if (!candidate.disabled && candidate.records.length > largest.records.length) largest = candidate;
      }
    }
    disable(largest, 'queued record limit (' + MAX_RECORDS + ')');
    if (!observer.disabled && queued >= MAX_RECORDS) disable(observer, 'queued record limit (' + MAX_RECORDS + ')');
    return !observer.disabled;
  }
  function ancestors(target) {
    const result = privateList();
    for (let node = target; node !== null; node = adapters.parent(node)) {
      if (!adapters.isNode(node) || result.length >= 512 || apply(indexOf, result, [node]) >= 0) {
        if (!ancestryWarning) { ancestryWarning = true; report('Mutation ancestry limit or invalid tree'); }
        break;
      }
      append(result,node);
    }
    return result;
  }
  function copyNodeReferences(source) {
    if (!source?.length) return null;
    const copy = [];
    for (let index = 0; index < source.length; index++) append(copy, source[index]);
    return copy;
  }
  function staticNodes(source) {
    const result = [];
    if (source) for (let index = 0; index < source.length; index++) append(result,source[index]);
    define(result, 'item', {value(index) {
      if (!arguments.length) throw new NativeTypeError('item requires an index');
      return result[+index >>> 0] || null;
    }});
    return freeze(result);
  }
  class MutationRecord { constructor() { throw new NativeTypeError('Illegal constructor'); } }
  for (const name of ['type', 'target', 'previousSibling', 'nextSibling', 'attributeName', 'attributeNamespace', 'oldValue']) {
    define(MutationRecord.prototype, name, {get() { return record(this)[name]; }, enumerable: true, configurable: true});
  }
  const materializedNodes = new NativeWeakMap();
  for (const name of ['addedNodes', 'removedNodes']) {
    define(MutationRecord.prototype, name, {
      get() {
        const state = record(this);
        let lists = get(materializedNodes, this);
        if (!lists) { lists = create(null); set(materializedNodes, this, lists); }
        if (lists[name] === undefined) {
          lists[name] = staticNodes(state[name]);
          state[name] = null;
        }
        return lists[name];
      },
      enumerable: true, configurable: true,
    });
  }
  define(MutationRecord.prototype, Symbol.toStringTag, {value: 'MutationRecord', configurable: true});
  function queue(change) {
    if (!registrations && !transients) return;
    // Most mutations happen in newly constructed, unobserved fragments. Walk
    // registry links first and allocate private result lists only on a match.
    let interested=null,wantsOld=null;
    for(let node=change.target,depth=0;node!==null;node=adapters.parent(node),depth++){
      if(!adapters.isNode(node) || depth>=512){
        if(!ancestryWarning){ancestryWarning=true;report('Mutation ancestry limit or invalid tree');}break;
      }
      const list=get(targets,node);if(!list)continue;
      for(let position=0;position<list.length;position++){
        const entry=list[position],observer=entry.observer,init=entry.options;
        if(observer.disabled || depth>0 && !init.subtree)continue;
        if(change.type==='attributes'){
          if(!init.attributes || init.filter!==null && (change.attributeNamespace!==null && change.attributeNamespace!==undefined || apply(indexOf,init.filter,[change.attributeName])<0))continue;
        }else if(change.type==='characterData'){if(!init.characterData)continue;}
        else if(!init.childList)continue;
        const old=change.type==='attributes'?init.attributeOldValue:change.type==='characterData' && init.characterDataOldValue;
        if(interested===null){interested=privateList();wantsOld=privateList();}
        const found=apply(indexOf,interested,[observer]);
        if(found<0){append(interested,observer);append(wantsOld,old);}else if(old)wantsOld[found]=true;
      }
    }
    if(interested===null)return;
    let nodeSnapshot;
    for (let index = 0; index < interested.length; index++) {
      const observer = interested[index];
      const count = (change.addedNodes?.length || 0) + (change.removedNodes?.length || 0);
      const oldValue = wantsOld[index] ? change.oldValue ?? null : null;
      const units = (oldValue?.length || 0) + (change.attributeName?.length || 0) + (change.attributeNamespace?.length || 0);
      if (observer.disabled || !makeRecordRoom(observer)) continue;
      if (retained + units > MAX_TEXT) { disable(observer, 'queued text limit (1048576 UTF-16 units)'); continue; }
      if (references + count > MAX_REFERENCES) { disable(observer, 'queued node reference limit (32768)'); continue; }
      nodeSnapshot ??= {
        added: copyNodeReferences(change.addedNodes),
        removed: copyNodeReferences(change.removedNodes),
      };
      append(observer.records, {
        type: change.type, target: change.target,
        addedNodes: nodeSnapshot.added, removedNodes: nodeSnapshot.removed,
        previousSibling: change.previousSibling ?? null, nextSibling: change.nextSibling ?? null,
        attributeName: change.attributeName ?? null, attributeNamespace: change.attributeNamespace ?? null, oldValue
      });
      observer.units += units; observer.references += count;
      queued++; retained += units; references += count; enqueue(observer);
    }
  }

  function removed(node, parent) {
    if (!subtrees) return;
    const chain = ancestors(parent), sources = privateList();
    for (let index = 0; index < chain.length; index++) {
      const list = get(targets, chain[index]);
      if (!list) continue;
      for (let position = 0; position < list.length; position++) {
        const entry = list[position], source = entry.source || entry;
        if (!entry.options.subtree || source.observer.disabled || apply(indexOf, sources, [source]) >= 0) continue;
        append(sources,source);
      }
    }
    for (let index = 0; index < sources.length; index++) {
      const source = sources[index], observer = source.observer;
      if (observer.disabled) continue;
      const list = registry(node);
      let duplicate = false;
      for (let position = 0; position < list.length; position++) if (list[position].source === source) { duplicate = true; break; }
      if (duplicate) continue;
      if (transients >= MAX_TRANSIENTS) { disable(observer, 'transient registration limit'); continue; }
      const entry = {target: node, observer, options: source.options, source};
      append(list,entry); append(observer.transients,entry); transients++; enqueue(observer);
    }
  }
  class MutationObserver {
    constructor(callback) {
      if (!arguments.length || typeof callback !== 'function') throw new NativeTypeError('MutationObserver requires a callback');
      set(observers, this, {object: this, callback, index: ++sequence, registrations: privateList(), transients: privateList(), records: privateList(), units: 0, references: 0, pending: false, disabled: false});
    }
    observe(target, init) {
      const observer = state(this);
      if (arguments.length < 2 || !adapters.isNode(target)) throw new NativeTypeError('observe requires a Node and options');
      const converted = options(init);
      if (observer.disabled) quota('Mutation observer was disabled after overflow');
      let existing = null;
      for (let index = 0; index < observer.registrations.length; index++) if (observer.registrations[index].target === target) { existing = observer.registrations[index]; break; }
      if (existing) { clearTransients(observer, existing);if(existing.options.subtree)subtrees--;if(converted.subtree)subtrees++;existing.options = converted; return; }
      if (!observer.registrations.length && active >= MAX_ACTIVE) quota('Active MutationObserver limit');
      if (registrations >= MAX_REGISTRATIONS) quota('Mutation registration limit');
      const entry = {target, options: converted, observer, source: null};
      const list = registry(target); append(list,entry);
      if (!observer.registrations.length) active++;
      append(observer.registrations,entry); registrations++;if(converted.subtree)subtrees++;
    }
    disconnect() { disconnect(state(this)); }
    takeRecords() { return drain(state(this)); }
  }
  define(MutationObserver.prototype, Symbol.toStringTag, {value: 'MutationObserver', configurable: true});
  return {MutationObserver, MutationRecord, queue, removed, signalSlots, active: () => registrations > 0 || transients > 0, pending: () => scheduled || pending.length > 0};
})
