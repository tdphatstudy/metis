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
  const uiEvents = new NativeWeakMap(), mouseEvents = new NativeWeakMap(), keyboardEvents = new NativeWeakMap();
  const messageEvents = new NativeWeakMap(), arrayFrom = Array.from, NativeArray = Array, freeze = Object.freeze;
  const errors = [];
  const ownDescriptor = Object.getOwnPropertyDescriptor;
  const exceptionMessage = ownDescriptor(DOMException.prototype, 'message')?.get;
  let listeners = 0, omittedErrors = 0, clickVersion = 0, followsScroll = false;
  // Changes of these listeners show in the snapshot of the document.
  const shown = (type, target) => type === 'click' || (type === 'load' || type === 'error') && !!adapters.isImage?.(target);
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
    if (state === undefined) throw new TypeError('Illegal EventTarget invocation');
    if (state === null) {
      const created = {listeners: [], handlers: null, clicks: 0};
      weakSet(targets, value, created);
      return created;
    }
    return state;
  }
  function eventType(value) {
    const type = domString(value);
    if (type.length > 512) throw new RangeError('Event type length limit');
    return type;
  }
  function cancel(state) { if (state.cancelable && !state.passive) state.canceled = true; }
  let reporting = false, reports = 0;
  function messageOf(error) {
    try {
      if (error !== null && (typeof error === 'object' || typeof error === 'function')) {
        const message = ownDescriptor(error, 'message');
        if (typeof message?.value === 'string') return message.value;
        if (error instanceof DOMException && exceptionMessage) return apply(exceptionMessage, error, []);
        return 'Listener threw an object';
      }
      return nativeString(error);
    } catch (_) { return 'Unprintable listener exception'; }
  }
  // QuickJS keeps `stack` as an accessor on Error.prototype; keep the original so a page cannot swap it.
  const stackGetter = ownDescriptor(Error.prototype, 'stack')?.get;
  const stringSlice = String.prototype.slice, stringIndexOf = String.prototype.indexOf;
  function emitError(error, message) {
    if (reporting || reports >= 32 || !adapters.window || !weakHas(targets,adapters.window)) return false;
    reports++;
    reporting = true;
    try {
      const event=createObject(ErrorEvent.prototype);
      initialize(event,'error',{cancelable:true});
      weakSet(errorEvents,event,{message:apply(stringSlice,message,[0,4096]),filename:'',lineno:0,colno:0,error});
      return !dispatch(adapters.window,event,true);
    } finally { reporting=false; }
  }
  // Bound work before sanitizing page-controlled text.
  function clean(source, limit) {
    let text = '';
    for (let i = 0, count = 0; i < source.length && count < limit; count++) {
      const code = apply(codePointAt, source, [i]); i += code > 0xFFFF ? 2 : 1;
      text += code < 32 || (code >= 127 && code < 160) ? ' ' :
        code >= 0xD800 && code <= 0xDFFF ? '\uFFFD' : fromCodePoint(code);
    }
    return text;
  }
  // QuickJS words a failed call as a bare "not a function"; the first stack
  // frame is the only way to tell which script and where.
  function frameOf(error) {
    try {
      // A thrown Error('...') already says what it means. The engine's own TypeError and
      // ReferenceError wordings ("not a function") do not say where.
      if (error === null || typeof error !== 'object' ||
          !(error instanceof TypeError || error instanceof ReferenceError)) return '';
      const stack = stackGetter === undefined ? undefined : apply(stackGetter, error, []);
      if (typeof stack !== 'string') return '';
      // QuickJS lists the frames from the first line. Skip native ones such as `apply`: the
      // first script frame names the culprit.
      let start = -1;
      for (let frames = 0; start < stack.length && frames < 12; frames++) {
        let end = apply(stringIndexOf, stack, ['\n', start + 1]);
        if (end < 0) end = stack.length;
        let from = start + 1;
        while (from < end && stack[from] === ' ') from++;
        if (apply(stringSlice, stack, [from, from + 3]) === 'at ') from += 3;
        const frame = apply(stringSlice, stack, [from, end]);
        if (frame.length > 0 && apply(stringSlice, frame, [-8]) !== '(native)') return ' @ ' + frame;
        start = end;
      }
      return '';
    } catch (_) { return ''; }
  }
  function report(error, context = 'Event listener') {
    if (errors.length >= 32) { omittedErrors++; return; }
    const source = messageOf(error);
    if (emitError(error,source)) return;
    const text = clean(source, 180) + clean(frameOf(error), 100);
    const label = context === 'Timer callback' || context === 'Microtask callback' ? context :
      context === 'Mutation observer callback' ? 'Mutation observer callback' :
      context === 'Custom element constructor' || context === 'Custom element reaction' ? context :
      context === 'Module script' || context === 'Script' ? context :
      typeof context === 'number' ? 'Script ' + context :
      context === 'reportError' ? 'Reported error' : 'Event listener';
    errors.push(label + ': ' + text);
  }
  // Something the reader should know that is not a script failure.
  function note(text) {
    if (errors.length >= 32) omittedErrors++;
    else errors.push(clean(text, 240));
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
    composedPath() {
      const {path, currentTarget} = eventData(this), seen = [];
      for (let index = 0; index < path.length; index++) {
        if (!adapters.conceals?.(path[index], currentTarget)) defineProperty(seen, seen.length, {value: path[index], writable: true, enumerable: true, configurable: true});
      }
      return seen;
    }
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
  const errorEvents = new NativeWeakMap();
  class ErrorEvent extends Event {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('ErrorEvent requires a type');
      const init=dictionary(options);
      super(type,init);
      const message=init.message, filename=init.filename, error=init.error;
      weakSet(errorEvents,this,{
        message:message===undefined?'':domString(message),
        filename:filename===undefined?'':domString(filename),
        lineno:+init.lineno>>>0,colno:+init.colno>>>0,error:error===undefined?null:error,
      });
    }
  }
  for (const name of ['message','filename','lineno','colno','error']) defineProperty(ErrorEvent.prototype,name,{
    enumerable:true,configurable:true,
    get(){
      const state=weakGet(errorEvents,this);
      if(!state)throw new TypeError('Illegal ErrorEvent invocation');
      return state[name];
    },
  });
  defineProperty(ErrorEvent.prototype,Symbol.toStringTag,{value:'ErrorEvent',configurable:true});
  const rejectionEvents = new NativeWeakMap(), reportedRejections = new NativeWeakMap();
  class PromiseRejectionEvent extends Event {
    constructor(type, options) {
      if (arguments.length < 2) throw new TypeError('PromiseRejectionEvent requires type and options');
      const init = dictionary(options);
      const promise = init.promise;
      if ((typeof promise !== 'object' || promise === null) && typeof promise !== 'function')
        throw new TypeError('Expected a promise object');
      super(type, init);
      weakSet(rejectionEvents, this, {promise, reason: init.reason});
    }
  }
  for (const name of ['promise', 'reason']) defineProperty(PromiseRejectionEvent.prototype, name, {
    enumerable: true, configurable: true,
    get() {
      const state = weakGet(rejectionEvents, this);
      if (!state) throw new TypeError('Illegal PromiseRejectionEvent invocation');
      return state[name];
    },
  });
  defineProperty(PromiseRejectionEvent.prototype, Symbol.toStringTag, {value: 'PromiseRejectionEvent', configurable: true});
  // True when nobody claimed the failure, so it belongs in the console.
  function promiseRejection(promise, reason, handled) {
    if (handled && !weakGet(reportedRejections, promise)) return;
    weakSet(reportedRejections, promise, !handled);
    const event = new PromiseRejectionEvent(handled ? 'rejectionhandled' : 'unhandledrejection', {
      promise, reason, cancelable: !handled,
    });
    return dispatch(adapters.window, event, true) && !handled;
  }
  const cssEvents = new NativeWeakMap(), finiteElapsed = Number.isFinite;
  function initCssEvent(event, kind, init) {
    const rawName = init[kind], rawTime = init.elapsedTime, rawPseudo = init.pseudoElement;
    const name = rawName === undefined ? '' : domString(rawName);
    const elapsedTime = rawTime === undefined ? 0 : +rawTime;
    if (!finiteElapsed(elapsedTime)) throw new TypeError('Expected finite elapsed time');
    const pseudoElement = rawPseudo === undefined ? '' : domString(rawPseudo);
    weakSet(cssEvents,event,{kind,name,elapsedTime,pseudoElement});
  }
  function cssEventData(event, kind) {
    const state = weakGet(cssEvents,event);
    if (!state || state.kind !== kind) throw new TypeError('Illegal CSS event invocation');
    return state;
  }
  class AnimationEvent extends Event {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('AnimationEvent requires a type');
      const init = dictionary(options);
      super(type,init);
      initCssEvent(this,'animationName',init);
    }
    get animationName() { return cssEventData(this,'animationName').name; }
    get elapsedTime() { return cssEventData(this,'animationName').elapsedTime; }
    get pseudoElement() { return cssEventData(this,'animationName').pseudoElement; }
  }
  class TransitionEvent extends Event {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('TransitionEvent requires a type');
      const init = dictionary(options);
      super(type,init);
      initCssEvent(this,'propertyName',init);
    }
    get propertyName() { return cssEventData(this,'propertyName').name; }
    get elapsedTime() { return cssEventData(this,'propertyName').elapsedTime; }
    get pseudoElement() { return cssEventData(this,'propertyName').pseudoElement; }
  }
  defineProperty(AnimationEvent.prototype,Symbol.toStringTag,{value:'AnimationEvent',configurable:true});
  defineProperty(TransitionEvent.prototype,Symbol.toStringTag,{value:'TransitionEvent',configurable:true});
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
    get which() { uiData(this);return 0; }
    initUIEvent(type, bubbles = false, cancelable = false, view = null, detail = 0) {
      if (arguments.length < 1) throw new TypeError('initUIEvent requires a type');
      const ui = uiData(this), nextType = eventType(type), nextView = viewValue(view), nextDetail = long(detail);
      if (eventData(this).dispatching) return;
      apply(initializeEvent, this, [nextType, bubbles, cancelable]);
      ui.view = nextView; ui.detail = nextDetail;
    }
  }
  const focusEvents = new NativeWeakMap();
  class FocusEvent extends UIEvent {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('FocusEvent requires a type');
      const init = dictionary(options);
      super(type, init);
      weakSet(focusEvents,this,{relatedTarget:relatedValue(init.relatedTarget)});
    }
    get relatedTarget() {
      const state = weakGet(focusEvents,this);
      if (!state) throw new TypeError('Illegal FocusEvent invocation');
      return state.relatedTarget;
    }
  }
  defineProperty(FocusEvent.prototype,Symbol.toStringTag,{value:'FocusEvent',configurable:true});
  const initializeUIEvent = UIEvent.prototype.initUIEvent;
  const modifierFields = [
    ['Alt', 'altKey'], ['Control', 'ctrlKey'], ['Meta', 'metaKey'],
    ['AltGraph', 'modifierAltGraph'], ['CapsLock', 'modifierCapsLock'],
    ['Fn', 'modifierFn'], ['FnLock', 'modifierFnLock'], ['Hyper', 'modifierHyper'],
    ['NumLock', 'modifierNumLock'], ['ScrollLock', 'modifierScrollLock'],
    ['Super', 'modifierSuper'], ['Symbol', 'modifierSymbol'], ['SymbolLock', 'modifierSymbolLock'],
    ['Shift', 'shiftKey'],
  ];
  function readModifiers(init) {
    const modifiers = createObject(null);
    for (let index = 0; index < modifierFields.length; index++) {
      const pair = modifierFields[index];
      modifiers[pair[0]] = !!init[pair[1]];
    }
    return modifiers;
  }
  function keyboardData(event) {
    const state = weakGet(keyboardEvents, event);
    if (!state) throw new TypeError('Illegal KeyboardEvent invocation');
    return state;
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('KeyboardEvent requires a type');
      const init = dictionary(options);
      super(type, init);
      const modifiers = readModifiers(init);
      const key = init.key, code = init.code;
      weakSet(keyboardEvents, this, {
        modifiers, key: key === undefined ? '' : domString(key), code: code === undefined ? '' : domString(code),
        location: +init.location >>> 0, repeat: !!init.repeat, isComposing: !!init.isComposing,
        charCode: +init.charCode >>> 0, keyCode: +init.keyCode >>> 0,
      });
    }
    get which() { const state = keyboardData(this); return eventData(this).type === 'keypress' ? state.charCode : state.keyCode; }
    getModifierState(key) {
      const state = keyboardData(this);
      if (arguments.length < 1) throw new TypeError('getModifierState requires a key');
      return ownDescriptor(state.modifiers, domString(key))?.value === true;
    }
  }
  for (const field of ['key', 'code', 'location', 'repeat', 'isComposing', 'charCode', 'keyCode']) {
    defineProperty(KeyboardEvent.prototype, field, {get() { return keyboardData(this)[field]; }, enumerable: true, configurable: true});
  }
  for (const [field, key] of [['altKey', 'Alt'], ['ctrlKey', 'Control'], ['metaKey', 'Meta'], ['shiftKey', 'Shift']]) {
    defineProperty(KeyboardEvent.prototype, field, {get() { return keyboardData(this).modifiers[key]; }, enumerable: true, configurable: true});
  }
  for (const [name, value] of [['STANDARD', 0], ['LEFT', 1], ['RIGHT', 2], ['NUMPAD', 3]]) {
    for (const object of [KeyboardEvent, KeyboardEvent.prototype])
      defineProperty(object, 'DOM_KEY_LOCATION_' + name, {value, enumerable: true});
  }
  defineProperty(KeyboardEvent.prototype, Symbol.toStringTag, {value: 'KeyboardEvent', configurable: true});
  class MouseEvent extends UIEvent {
    constructor(type, options = {}) {
      if (arguments.length < 1) throw new TypeError('MouseEvent requires a type');
      const init = dictionary(options);
      super(type, init);
      const modifiers = readModifiers(init);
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
  // The older name for the button, counted from one.
  defineProperty(MouseEvent.prototype, 'which', {get() {
    const state = mouseData(this), type = eventData(this).type;
    return state.buttons === 0 && (type === 'mousemove' || type === 'pointermove') ? 0 : state.button + 1;
  }, enumerable: true, configurable: true});
  const wheelEvents = new NativeWeakMap();
  class WheelEvent extends MouseEvent {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('WheelEvent requires a type');
      const init = dictionary(options);
      super(type,init);
      const deltaX = coordinate(init.deltaX), deltaY = coordinate(init.deltaY), deltaZ = coordinate(init.deltaZ);
      const deltaMode = +init.deltaMode >>> 0;
      weakSet(wheelEvents,this,{deltaX,deltaY,deltaZ,deltaMode});
    }
  }
  for (const name of ['deltaX','deltaY','deltaZ','deltaMode']) defineProperty(WheelEvent.prototype,name,{
    enumerable:true,configurable:true,
    get(){
      const state = weakGet(wheelEvents,this);
      if (!state) throw new TypeError('Illegal WheelEvent invocation');
      return state[name];
    },
  });
  for (const [name,value] of [['DOM_DELTA_PIXEL',0],['DOM_DELTA_LINE',1],['DOM_DELTA_PAGE',2]]) {
    defineProperty(WheelEvent,name,{value,enumerable:true});
    defineProperty(WheelEvent.prototype,name,{value,enumerable:true});
  }
  defineProperty(WheelEvent.prototype,Symbol.toStringTag,{value:'WheelEvent',configurable:true});
  const pointerEvents = new NativeWeakMap(), pointerFields = {
    pointerId: long, width: value => value === undefined ? 1 : coordinate(value), height: value => value === undefined ? 1 : coordinate(value),
    pressure: coordinate, tangentialPressure: coordinate, tiltX: long, tiltY: long, twist: long,
    altitudeAngle: value => value === undefined ? Math.PI / 2 : coordinate(value), azimuthAngle: coordinate,
    pointerType: value => value === undefined ? '' : domString(value), isPrimary: value => !!value,
  };
  class PointerEvent extends MouseEvent {
    constructor(type, options = {}) {
      if (!arguments.length) throw new TypeError('PointerEvent requires a type');
      const init = dictionary(options);
      super(type,init);
      const state = createObject(null);
      for (const name in pointerFields) state[name] = pointerFields[name](init[name]);
      weakSet(pointerEvents,this,state);
    }
    getCoalescedEvents() { pointerData(this); return []; }
    getPredictedEvents() { pointerData(this); return []; }
  }
  function pointerData(event) {
    const state = weakGet(pointerEvents,event);
    if (!state) throw new TypeError('Illegal PointerEvent invocation');
    return state;
  }
  for (const name in pointerFields) defineProperty(PointerEvent.prototype,name,{
    enumerable:true,configurable:true,get(){return pointerData(this)[name];},
  });
  defineProperty(PointerEvent.prototype,Symbol.toStringTag,{value:'PointerEvent',configurable:true});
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
    if (record.type === 'click') state.clicks--;
    if (record.shown) clickVersion++;
    const index = state.listeners.indexOf(record);
    if (index >= 0) state.listeners.splice(index, 1);
  }
  function register(target) {
    // Keep the brand for every DOM node. Most nodes never receive a listener.
    weakSet(targets, target, null);
    return target;
  }
  // Called with no object, as when a page passes the method around, these act on the window.
  const orWindow = value => value === undefined || value === null ? adapters.window : value;
  class EventTarget {
    constructor() { register(this); }
    addEventListener(type, callback, options = false) {
      if (arguments.length < 2) throw new TypeError('addEventListener requires type and callback');
      const state = targetData(orWindow(this)), name = eventType(type), listener = callbackValue(callback);
      const capture = captureOption(options);
      const object = options !== null && (typeof options === 'object' || typeof options === 'function');
      const once = object && !!options.once;
      const passiveValue = object ? options.passive : undefined;
      // A signal removes the listener when it aborts, and an already aborted one adds nothing.
      const signal = object ? options.signal : undefined;
      if (signal != null && (typeof signal !== 'object' || typeof signal.aborted !== 'boolean' || typeof signal.addEventListener !== 'function')) throw new TypeError('The signal option must be an AbortSignal');
      if (listener === null || (signal != null && signal.aborted)) return;
      const passive = passiveValue === undefined ? (typeof adapters.defaultPassive === 'function' && !!adapters.defaultPassive(name, this)) : !!passiveValue;
      if (state.listeners.some(record => !record.handler && record.type === name && record.callback === listener && record.capture === capture)) return;
      if (listeners >= MAX_LISTENERS || state.listeners.length >= MAX_TARGET_LISTENERS) throw new RangeError('Event listener count limit');
      const record = {type: name, callback: listener, capture, once, passive, removed: false, handler: false, shown: shown(name, orWindow(this))};
      state.listeners.push(record); listeners++;
      if (name === 'scroll') followsScroll = true;
      if (name === 'click') state.clicks++;
      if (record.shown) clickVersion++;
      if (signal != null) apply(EventTarget.prototype.addEventListener, signal, ['abort', () => removeRecord(state, record), {once: true}]);
    }
    removeEventListener(type, callback, options = false) {
      if (arguments.length < 2) throw new TypeError('removeEventListener requires type and callback');
      const state = targetData(orWindow(this)), name = eventType(type), listener = callbackValue(callback), capture = captureOption(options);
      const record = state.listeners.find(entry => !entry.handler && entry.type === name && entry.callback === listener && entry.capture === capture);
      if (record) removeRecord(state, record);
    }
    dispatchEvent(event) { return dispatch(orWindow(this), event); }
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
        const errorState = record.handler && target === adapters.window && data.type === 'error' ? weakGet(errorEvents,event) : null;
        if (errorState) {
          result = apply(record.callback,target,[errorState.message,errorState.filename,errorState.lineno,errorState.colno,errorState.error]);
          if (result === true) cancel(data);
        } else if (typeof record.callback === 'function') result = apply(record.callback,target,[event]);
        else {
          const method = record.callback.handleEvent;
          if (typeof method !== 'function') throw new TypeError('Listener handleEvent is not callable');
          result = apply(method,record.callback,[event]);
        }
        if (record.handler && !errorState && result === false) cancel(data);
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
  // What `window.event` answers.
  let current;
  function dispatch(target, event, trusted = false) {
    targetData(target);
    const data = eventData(event);
    if (data.dispatching || !data.initialized) throw new DOMException('Event is uninitialized or already being dispatched', 'InvalidStateError');
    data.dispatching = true; data.target = target; data.trusted = !!trusted;
    const outer = current; current = event;
    try {
      const path = [target], targets = [target], seen = new Set(path);
      // Freeze retargeting along with the path before a listener can move a
      // host or its children. Slotted light children keep their own target.
      let visible = target;
      if (typeof adapters.parent === 'function') {
        for (let item = target;;) {
          const parent = adapters.parent(item, event, target, data.composed);
          if (parent == null) break;
          targetData(parent);
          if (seen.has(parent)) throw new DOMException('Event parent cycle', 'InvalidStateError');
          if (path.length >= MAX_PATH) throw new RangeError('Event path length limit');
          if (adapters.crossesRoot?.(item, visible)) visible = parent;
          targets.push(visible);
          seen.add(parent); path.push(parent); item = parent;
        }
      }
      data.path = path;
      let reachedTarget = false;
      for (let index = path.length - 1; index >= 0; index--) {
        if (data.stop) break;
        if (index === 0) reachedTarget = true;
        data.target = targets[index];
        invoke(path[index], event, true, path[index] === data.target ? 2 : 1);
      }
      if (reachedTarget && !data.immediate) invoke(target, event, false, 2, true);
      for (let index = 1; index < path.length && !data.stop; index++) {
        const atHost = path[index] === targets[index];
        if (!data.bubbles && !atHost) continue;
        data.target = targets[index];
        invoke(path[index], event, false, atHost ? 2 : 3);
      }
      data.target = visible;
      return !data.canceled;
    } finally {
      current = outer;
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
            record = {type: name, callback, capture: false, once: false, passive: false, removed: false, handler: true, shown: shown(name, this)};
            if(!state.handlers)state.handlers=new NativeMap();
            state.handlers.set(name, record); state.listeners.push(record); listeners++;
            if (name === 'scroll') followsScroll = true;
            if (name === 'click') state.clicks++;
            if (record.shown) clickVersion++;
          }
        },
      });
    }
  }
  function takeErrors() {
    const result = errors.splice(0);
    reports = 0;
    if (omittedErrors) { result.push('Additional callback errors omitted: ' + omittedErrors); omittedErrors = 0; }
    return result;
  }
  const dispatchTrusted = (target, event) => dispatch(target, event, true);
  return {
    messageOf,
    hasClick: target => weakGet(targets,target)?.clicks > 0,
    awaitsLoad: target => !!weakGet(targets,target)?.listeners.some(record => record.type === 'load' || record.type === 'error'),
    current: () => current, clickVersion: () => clickVersion, followsScroll: () => followsScroll,
    eventObject: (Type,type,init) => {const event=createObject(Type.prototype);initialize(event,eventType(type),dictionary(init));return event;}, isPlatform: value => weakHas(targets,value) || weakHas(events,value), Event, CustomEvent, UIEvent, MouseEvent, KeyboardEvent, FocusEvent, AnimationEvent, TransitionEvent, WheelEvent, PointerEvent, ErrorEvent, emitError, PromiseRejectionEvent, promiseRejection, MessageEvent, messageEvent: (data, origin = '', source = null, ports) => {const event=makeMessage(MessageEvent, 'message', createObject(null));const state=messageData(event);if(ports)state.ports=freeze(ports);state.data=data;state.origin=origin;state.source=source;return event;}, EventTarget, createEvent, bind, register, dispatch, dispatchTrusted, defineHandlers, takeErrors, reportError: report, note};
})
