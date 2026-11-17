((DOMException, adapters) => {
  'use strict';
  adapters = adapters || {};
  const apply = Reflect.apply, NativeWeakMap = WeakMap, NativeMap = Map, NativeSet = Set;
  const weakGetMethod = WeakMap.prototype.get, weakSetMethod = WeakMap.prototype.set, weakHasMethod = WeakMap.prototype.has;
  const weakGet = (map, key) => apply(weakGetMethod, map, [key]);
  const weakSet = (map, key, value) => apply(weakSetMethod, map, [key, value]);
  const weakHas = (map, key) => apply(weakHasMethod, map, [key]);
  const defineProperty = Object.defineProperty, nativeString = String, createObject = Object.create;
  const codePointAt = String.prototype.codePointAt, fromCodePoint = String.fromCodePoint;
  const targets = new NativeWeakMap(), events = new NativeWeakMap(), details = new NativeWeakMap();
  const uiEvents = new NativeWeakMap(), mouseEvents = new NativeWeakMap();
  const messageEvents = new NativeWeakMap(), arrayFrom = Array.from, NativeArray = Array, freeze = Object.freeze;
  const errors = [];
  const ownDescriptor = Object.getOwnPropertyDescriptor;
  const exceptionMessage = ownDescriptor(DOMException.prototype, 'message')?.get;
  let listeners = 0, omittedErrors = 0;
  const MAX_LISTENERS = 10000, MAX_TARGET_LISTENERS = 512, MAX_PATH = 512;
  const domString = value => {
    if (typeof value === 'symbol') throw new TypeError('Cannot convert a Symbol to DOMString');
    return nativeString(value);
  };
  function dictionary(value) {
    if (value === undefined || value === null) return {};
    if ((typeof value !== 'object' && typeof value !== 'function')) throw new TypeError('Expected dictionary');
    return value;
  }
  function eventData(value) {
    const state = weakGet(events, value);
    if (!state) throw new TypeError('Illegal Event invocation');
    return state;
  }
  function targetData(value) {
    const state = weakGet(targets, value);
    if (!state) throw new TypeError('Illegal EventTarget invocation');
    return state;
  }
  function eventType(value) {
    const type = domString(value);
    if (type.length > 512) throw new RangeError('Event type length limit');
    return type;
  }
  function cancel(state) { if (state.cancelable && !state.passive) state.canceled = true; }
  function report(error, context = 'Event listener') {
    if (errors.length >= 32) { omittedErrors++; return; }
    let source;
    try {
      if (error !== null && (typeof error === 'object' || typeof error === 'function')) {
        const message = ownDescriptor(error, 'message');
        if (typeof message?.value === 'string') source = message.value;
        else if (error instanceof DOMException && exceptionMessage) source = apply(exceptionMessage, error, []);
        else source = 'Listener threw an object';
      } else source = nativeString(error);
    }
    catch (_) { source = 'Unprintable listener exception'; }
    let text = '';
    // Bound work before sanitizing; do not scan/copy a page-controlled megabyte
    // message merely to produce a short diagnostic.
    for (let i = 0, count = 0; i < source.length && count < 180; count++) {
      const code = apply(codePointAt, source, [i]); i += code > 0xFFFF ? 2 : 1;
      text += code < 32 || (code >= 127 && code < 160) ? ' ' :
        code >= 0xD800 && code <= 0xDFFF ? '\uFFFD' : fromCodePoint(code);
    }
    const label = context === 'Timer callback' ? 'Timer callback' :
      context === 'Mutation observer callback' ? 'Mutation observer callback' : 'Event listener';
    errors.push(label + ': ' + text);
  }
  function initialize(event, type, options) {
    const state = {
      type, bubbles: !!options.bubbles, cancelable: !!options.cancelable, composed: !!options.composed,
      target: null, currentTarget: null, phase: 0, path: [], canceled: false,
      stop: false, immediate: false, passive: false, dispatching: false, initialized: true, trusted: false,
      timeStamp: typeof adapters.now === 'function' ? Number(adapters.now()) : 0,
    };
    weakSet(events, event, state);
    defineProperty(event, 'isTrusted', {get() { return eventData(this).trusted; }, enumerable: true});
  }
  class Event {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('Event requires a type');
      initialize(this, eventType(type), dictionary(options));
    }
    get type() { return eventData(this).type; }
    get bubbles() { return eventData(this).bubbles; }
    get cancelable() { return eventData(this).cancelable; }
    get composed() { return eventData(this).composed; }
    get target() { return eventData(this).target; }
    get srcElement() { return eventData(this).target; }
    get currentTarget() { return eventData(this).currentTarget; }
    get eventPhase() { return eventData(this).phase; }
    get defaultPrevented() { return eventData(this).canceled; }
    get timeStamp() { return eventData(this).timeStamp; }
    get cancelBubble() { return eventData(this).stop; }
    set cancelBubble(value) { if (value) eventData(this).stop = true; else eventData(this); }
    get returnValue() { return !eventData(this).canceled; }
    set returnValue(value) { const state = eventData(this); if (!value) cancel(state); }
    stopPropagation() { eventData(this).stop = true; }
    stopImmediatePropagation() { const state = eventData(this); state.stop = state.immediate = true; }
    preventDefault() { cancel(eventData(this)); }
    composedPath() { return eventData(this).path.slice(); }
    initEvent(type, bubbles = false, cancelable = false) {
      if (arguments.length < 1) throw new TypeError('initEvent requires a type');
      const state = eventData(this), nextType = eventType(type);
      if (state.dispatching) return;
      state.type = nextType; state.bubbles = !!bubbles; state.cancelable = !!cancelable;
      state.stop = state.immediate = state.canceled = false; state.target = null;
      state.initialized = true; state.trusted = false;
    }
  }
  const initializeEvent=Event.prototype.initEvent;
  class CustomEvent extends Event {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('CustomEvent requires a type');
      const init = dictionary(options);
      super(type, init); const detail = init.detail; weakSet(details, this, detail === undefined ? null : detail);
    }
    get detail() {
      if (!weakHas(details, this)) throw new TypeError('Illegal CustomEvent invocation');
      return weakGet(details, this);
    }
    initCustomEvent(type, bubbles = false, cancelable = false, detail = null) {
      if (arguments.length < 1) throw new TypeError('initCustomEvent requires a type');
      if (!weakHas(details, this)) throw new TypeError('Illegal CustomEvent invocation');
      const nextType = eventType(type), state = eventData(this);
      if (state.dispatching) return;
      apply(initializeEvent, this, [nextType, bubbles, cancelable]); weakSet(details, this, detail);
    }
  }
  function messageData(event) {
    const state = weakGet(messageEvents, event);
    if (!state) throw new TypeError('Illegal MessageEvent invocation');
    return state;
  }
  function usvString(value) {
    const source=domString(value);let result='';
    for(let index=0;index<source.length;){const code=apply(codePointAt,source,[index]);index+=code>0xFFFF?2:1;result+=code>=0xD800 && code<=0xDFFF?'\uFFFD':fromCodePoint(code);}
    return result;
  }
  function messageSource(value) {
    if (value == null) return null;
    if (typeof adapters.isMessageSource !== 'function' || !adapters.isMessageSource(value)) throw new TypeError('Expected message source');
    return value;
  }
  function messagePorts(value) {
    if (value === undefined) return freeze([]);
    if (value === null || (typeof value !== 'object' && typeof value !== 'function')) throw new TypeError('Expected MessagePort sequence');
    let count = 0;
    // Array.from closes iterators on mapper failure. WebIDL sequences require
    // an iterable, rather than accepting arbitrary array-like objects.
    const iterator = value[Symbol.iterator];
    if (typeof iterator !== 'function') throw new TypeError('Expected iterable MessagePort sequence');
    const iterable = {[Symbol.iterator]() { return apply(iterator, value, []); }};
    const ports = apply(arrayFrom, NativeArray, [iterable, port => {
      if (++count > 128) throw new DOMException('MessageEvent port count limit', 'QuotaExceededError');
      if (typeof adapters.isMessagePort !== 'function' || !adapters.isMessagePort(port)) throw new TypeError('Expected MessagePort');
      return port;
    }]);
    return freeze(ports);
  }
  function makeMessage(Type, type, init) {
    const event = createObject(Type.prototype);
    initialize(event, eventType(type), init);
    const value = init.data, data = value === undefined ? null : value;
    const idValue = init.lastEventId, lastEventId = idValue === undefined ? '' : domString(idValue);
    const originValue = init.origin, origin = originValue === undefined ? '' : usvString(originValue);
    const ports = messagePorts(init.ports), source = messageSource(init.source);
    weakSet(messageEvents, event, {data, origin, lastEventId, ports, source});
    return event;
  }
  class MessageEvent extends Event {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('MessageEvent requires a type');
      return makeMessage(new.target, type, dictionary(options));
    }
    initMessageEvent(type, bubbles = false, cancelable = false, data = null, origin = '', lastEventId = '', source = null, ports = []) {
      const state = messageData(this);
      if (!arguments.length) throw new TypeError('initMessageEvent requires a type');
      const nextType = eventType(type), nextOrigin = usvString(origin), nextId = domString(lastEventId);
      const nextSource = messageSource(source), nextPorts = messagePorts(ports);
      if (eventData(this).dispatching) return;
      apply(initializeEvent, this, [nextType, bubbles, cancelable]);
      state.data = data; state.origin = nextOrigin; state.lastEventId = nextId; state.source = nextSource; state.ports = nextPorts;
    }
  }
  for (const field of ['data', 'origin', 'lastEventId', 'source', 'ports']) {
    defineProperty(MessageEvent.prototype, field, {get() { return messageData(this)[field]; }, enumerable: true, configurable: true});
  }
  defineProperty(MessageEvent.prototype, Symbol.toStringTag, {value: 'MessageEvent', configurable: true});

  // UI state is private just like base Event state: assigning an event field
  // cannot forge the data delivered to listeners or the broker's trust flag.
  function uiData(event) {
    const state = weakGet(uiEvents, event);
    if (!state) throw new TypeError('Illegal UIEvent invocation');
    return state;
  }
  function mouseData(event) {
    const state = weakGet(mouseEvents, event);
    if (!state) throw new TypeError('Illegal MouseEvent invocation');
    return state;
  }
  const long = value => value === undefined ? 0 : +value >> 0;
  const short = value => value === undefined ? 0 : (+value << 16) >> 16;
  const unsignedShort = value => value === undefined ? 0 : +value & 65535;
  const finiteNumber = Number.isFinite;
  function coordinate(value) {
    const number = value === undefined ? 0 : +value;
    if (!finiteNumber(number)) throw new TypeError('Expected finite mouse coordinate');
    return number;
  }
  function viewValue(value) {
    if (value == null) return null;
    if (typeof adapters.isWindow !== 'function' || !adapters.isWindow(value)) throw new TypeError('Expected Window');
    return value;
  }
  function relatedValue(value) {
    if (value == null) return null;
    if (!weakHas(targets, value)) throw new TypeError('Expected EventTarget');
    return value;
  }
  class UIEvent extends Event {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('UIEvent requires a type');
      const init = dictionary(options);
      super(type, init);
      const detail = long(init.detail), view = viewValue(init.view);
      weakSet(uiEvents, this, {detail, view});
    }
    get view() { return uiData(this).view; }
    get detail() { return uiData(this).detail; }
    initUIEvent(type, bubbles = false, cancelable = false, view = null, detail = 0) {
      if (arguments.length < 1) throw new TypeError('initUIEvent requires a type');
      const ui = uiData(this), nextType = eventType(type), nextView = viewValue(view), nextDetail = long(detail);
      if (eventData(this).dispatching) return;
      apply(initializeEvent, this, [nextType, bubbles, cancelable]);
      ui.view = nextView; ui.detail = nextDetail;
    }
  }
  const initializeUIEvent = UIEvent.prototype.initUIEvent;
  const modifierFields = [
    ['Alt', 'altKey'], ['Control', 'ctrlKey'], ['Meta', 'metaKey'],
    ['AltGraph', 'modifierAltGraph'], ['CapsLock', 'modifierCapsLock'],
    ['Fn', 'modifierFn'], ['FnLock', 'modifierFnLock'], ['Hyper', 'modifierHyper'],
    ['NumLock', 'modifierNumLock'], ['ScrollLock', 'modifierScrollLock'],
    ['Super', 'modifierSuper'], ['Symbol', 'modifierSymbol'], ['SymbolLock', 'modifierSymbolLock'],
    ['Shift', 'shiftKey'],
  ];
  class MouseEvent extends UIEvent {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('MouseEvent requires a type');
      const init = dictionary(options);
      super(type, init);
      const modifiers = createObject(null);
      for (let index = 0; index < modifierFields.length; index++) {
        const pair = modifierFields[index]; modifiers[pair[0]] = !!init[pair[1]];
      }
      const button = short(init.button), buttons = unsignedShort(init.buttons);
      const clientX = coordinate(init.clientX), clientY = coordinate(init.clientY), relatedTarget = relatedValue(init.relatedTarget);
      const screenX = coordinate(init.screenX), screenY = coordinate(init.screenY);
      weakSet(mouseEvents, this, {modifiers, button, buttons, clientX, clientY, relatedTarget, screenX, screenY});
    }
    getModifierState(key) {
      const state = mouseData(this);
      if (arguments.length < 1) throw new TypeError('getModifierState requires a key');
      return ownDescriptor(state.modifiers, domString(key))?.value === true;
    }
    initMouseEvent(type, bubbles = false, cancelable = false, view = null, detail = 0,
      screenX = 0, screenY = 0, clientX = 0, clientY = 0,
      ctrlKey = false, altKey = false, shiftKey = false, metaKey = false, button = 0, relatedTarget = null) {
      if (arguments.length < 1) throw new TypeError('initMouseEvent requires a type');
      const state = mouseData(this), nextType = eventType(type), nextView = viewValue(view), nextDetail = long(detail);
      const nextScreenX = long(screenX), nextScreenY = long(screenY), nextClientX = long(clientX), nextClientY = long(clientY);
      const nextButton = short(button), nextRelated = relatedValue(relatedTarget);
      if (eventData(this).dispatching) return;
      apply(initializeUIEvent, this, [nextType, bubbles, cancelable, nextView, nextDetail]);
      state.screenX = nextScreenX; state.screenY = nextScreenY; state.clientX = nextClientX; state.clientY = nextClientY;
      state.button = nextButton; state.relatedTarget = nextRelated;
      for (let index = 0; index < modifierFields.length; index++) state.modifiers[modifierFields[index][0]] = false;
      state.modifiers.Control = !!ctrlKey; state.modifiers.Alt = !!altKey;
      state.modifiers.Shift = !!shiftKey; state.modifiers.Meta = !!metaKey;
    }
  }
  for (const field of ['screenX', 'screenY', 'clientX', 'clientY', 'button', 'buttons', 'relatedTarget']) {
    defineProperty(MouseEvent.prototype, field, {get() { return mouseData(this)[field]; }, enumerable: true, configurable: true});
  }
  for (const [field, key] of [['altKey', 'Alt'], ['ctrlKey', 'Control'], ['metaKey', 'Meta'], ['shiftKey', 'Shift']]) {
    defineProperty(MouseEvent.prototype, field, {get() { return mouseData(this).modifiers[key]; }, enumerable: true, configurable: true});
  }
  for (const [field, source] of [['x', 'clientX'], ['y', 'clientY']]) {
    defineProperty(MouseEvent.prototype, field, {get() { return mouseData(this)[source]; }, enumerable: true, configurable: true});
  }
  function createEvent(eventInterface) {
    if (arguments.length < 1) throw new TypeError('createEvent requires an interface');
    const source = domString(eventInterface);
    // Legacy aliases use ASCII case matching, not Unicode case folding. Bound
    // the scan to the longest interface supported by this runtime subset.
    let name = '';
    if (source.length <= 12) for (let index = 0; index < source.length; index++) {
      const code = apply(codePointAt, source, [index]);
      name += fromCodePoint(code >= 65 && code <= 90 ? code + 32 : code);
    }
    let event;
    const defaults = {bubbles: false, cancelable: false, composed: false, detail: null};
    if (name === 'event' || name === 'events' || name === 'htmlevents' || name === 'svgevents') event = new Event('', defaults);
    else if (name === 'customevent') event = new CustomEvent('', defaults);
    else if (name === 'uievent' || name === 'uievents') event = new UIEvent('', defaults);
    else if (name === 'messageevent') event = makeMessage(MessageEvent, '', createObject(null));
    else if (name === 'mouseevent' || name === 'mouseevents') event = new MouseEvent('', defaults);
    else throw new DOMException('Unsupported legacy event interface', 'NotSupportedError');
    eventData(event).initialized = false;
    return event;
  }
  for (const [name, value] of Object.entries({NONE: 0, CAPTURING_PHASE: 1, AT_TARGET: 2, BUBBLING_PHASE: 3})) {
    Object.defineProperty(Event, name, {value, enumerable: true});
    Object.defineProperty(Event.prototype, name, {value, enumerable: true});
  }
  Object.defineProperty(Event.prototype, Symbol.toStringTag, {value: 'Event', configurable: true});
  Object.defineProperty(CustomEvent.prototype, Symbol.toStringTag, {value: 'CustomEvent', configurable: true});
  defineProperty(UIEvent.prototype, Symbol.toStringTag, {value: 'UIEvent', configurable: true});
  defineProperty(MouseEvent.prototype, Symbol.toStringTag, {value: 'MouseEvent', configurable: true});

  function captureOption(options) {
    return options !== null && (typeof options === 'object' || typeof options === 'function') ? !!options.capture : !!options;
  }
  function callbackValue(callback) {
    if (callback == null) return null;
    if (typeof callback !== 'object' && typeof callback !== 'function') throw new TypeError('Expected event listener object');
    return callback;
  }
  function removeRecord(state, record) {
    if (record.removed) return;
    record.removed = true; listeners--;
    const index = state.listeners.indexOf(record);
    if (index >= 0) state.listeners.splice(index, 1);
  }
  function register(target) {
    weakSet(targets, target, {listeners: [], handlers: null});
  }
  class EventTarget {
    constructor() { register(this); }
    addEventListener(type, callback, options = false) {
      if (arguments.length < 2) throw new TypeError('addEventListener requires type and callback');
      const state = targetData(this), name = eventType(type), listener = callbackValue(callback);
      const capture = captureOption(options);
      const object = options !== null && (typeof options === 'object' || typeof options === 'function');
      const once = object && !!options.once;
      const passiveValue = object ? options.passive : undefined;
      // AbortSignal is not exposed by this subset. Silently ignoring a signal
      // would leave a listener alive after the caller expected cancellation.
      if (object && options.signal != null) throw new DOMException('AbortSignal listener options are unsupported', 'NotSupportedError');
      if (listener === null) return;
      const passive = passiveValue === undefined ? (typeof adapters.defaultPassive === 'function' && !!adapters.defaultPassive(name, this)) : !!passiveValue;
      if (state.listeners.some(record => !record.handler && record.type === name && record.callback === listener && record.capture === capture)) return;
      if (listeners >= MAX_LISTENERS || state.listeners.length >= MAX_TARGET_LISTENERS) throw new RangeError('Event listener count limit');
      state.listeners.push({type: name, callback: listener, capture, once, passive, removed: false, handler: false}); listeners++;
    }
    removeEventListener(type, callback, options = false) {
      if (arguments.length < 2) throw new TypeError('removeEventListener requires type and callback');
      const state = targetData(this), name = eventType(type), listener = callbackValue(callback), capture = captureOption(options);
      const record = state.listeners.find(entry => !entry.handler && entry.type === name && entry.callback === listener && entry.capture === capture);
      if (record) removeRecord(state, record);
    }
    dispatchEvent(event) { return dispatch(this, event); }
  }
  Object.defineProperty(EventTarget.prototype, Symbol.toStringTag, {value: 'EventTarget', configurable: true});

  function invoke(target, event, capture, phase, atTargetContinuation = false) {
    const data = eventData(event);
    if (data.stop && !atTargetContinuation) return;
    data.currentTarget = target; data.phase = phase;
    const targetState = targetData(target), snapshot = targetState.listeners.slice();
    for (const record of snapshot) {
      if (record.removed || record.type !== data.type || record.capture !== capture) continue;
      if (record.once) removeRecord(targetState, record);
      data.passive = record.passive;
      try {
        let result;
        if (typeof record.callback === 'function') result = record.callback.call(target, event);
        else {
          const method = record.callback.handleEvent;
          if (typeof method !== 'function') throw new TypeError('Listener handleEvent is not callable');
          result = method.call(record.callback, event);
        }
        if (record.handler && result === false) cancel(data);
      } catch (error) { report(error); }
      finally { data.passive = false; }
      if (data.immediate) break;
    }
    // Backwards-compatible on* adapter for properties that have not yet been
    // installed through defineHandlers. Registered handler properties use their
    // actual position in the listener list instead of always running last.
    if (!capture && !data.immediate && typeof adapters.handler === 'function' && !targetState.handlers?.has(data.type)) {
      try {
        const handler = adapters.handler(target, data.type);
        if (typeof handler === 'function' && handler.call(target, event) === false) cancel(data);
      } catch (error) { report(error); }
    }
  }
  function dispatch(target, event, trusted = false) {
    targetData(target);
    const data = eventData(event);
    if (data.dispatching || !data.initialized) throw new DOMException('Event is uninitialized or already being dispatched', 'InvalidStateError');
    data.dispatching = true; data.target = target; data.trusted = !!trusted;
    try {
      const path = [target], seen = new Set(path);
      if (typeof adapters.parent === 'function') {
        for (let item = target;;) {
          const parent = adapters.parent(item, event);
          if (parent == null) break;
          targetData(parent);
          if (seen.has(parent)) throw new DOMException('Event parent cycle', 'InvalidStateError');
          if (path.length >= MAX_PATH) throw new RangeError('Event path length limit');
          seen.add(parent); path.push(parent); item = parent;
        }
      }
      data.path = path;
      let reachedTarget = false;
      for (let index = path.length - 1; index >= 0; index--) {
        if (data.stop) break;
        if (index === 0) reachedTarget = true;
        invoke(path[index], event, true, index === 0 ? 2 : 1);
      }
      if (reachedTarget && !data.immediate) invoke(target, event, false, 2, true);
      if (data.bubbles) for (let index = 1; index < path.length && !data.stop; index++) invoke(path[index], event, false, 3);
      return !data.canceled;
    } finally {
      data.currentTarget = null; data.phase = 0; data.path = [];
      data.dispatching = data.stop = data.immediate = data.passive = false;
    }
  }
  function bind(target) {
    if (!weakHas(targets, target)) register(target);
    return {
      addEventListener: EventTarget.prototype.addEventListener.bind(target),
      removeEventListener: EventTarget.prototype.removeEventListener.bind(target),
      dispatchEvent: EventTarget.prototype.dispatchEvent.bind(target),
    };
  }
  function defineHandlers(prototype, names) {
    for (const type of names) {
      const name = eventType(type);
      Object.defineProperty(prototype, 'on' + name, {
        enumerable: true, configurable: true,
        get() { return targetData(this).handlers?.get(name)?.callback || null; },
        set(value) {
          const state = targetData(this);
          let record = state.handlers?.get(name);
          const callback = typeof value === 'function' ? value : null;
          if (record) {
            if (callback) record.callback = callback;
            else { removeRecord(state, record); state.handlers.delete(name); }
          } else if (callback) {
            if (listeners >= MAX_LISTENERS || state.listeners.length >= MAX_TARGET_LISTENERS) throw new RangeError('Event listener count limit');
            record = {type: name, callback, capture: false, once: false, passive: false, removed: false, handler: true};
            if(!state.handlers)state.handlers=new NativeMap();
            state.handlers.set(name, record); state.listeners.push(record); listeners++;
          }
        },
      });
    }
  }
  function takeErrors() {
    const result = errors.splice(0);
    if (omittedErrors) { result.push('Additional callback errors omitted: ' + omittedErrors); omittedErrors = 0; }
    return result;
  }
  const dispatchTrusted = (target, event) => dispatch(target, event, true);
  return {eventObject: (Type,type,init) => {const event=createObject(Type.prototype);initialize(event,eventType(type),dictionary(init));return event;}, isPlatform: value => weakHas(targets,value) || weakHas(events,value), Event, CustomEvent, UIEvent, MouseEvent, MessageEvent, messageEvent: data => {const event=makeMessage(MessageEvent, 'message', createObject(null));messageData(event).data=data;return event;}, EventTarget, createEvent, bind, register, dispatch, dispatchTrusted, defineHandlers, takeErrors, reportError: report};
})
