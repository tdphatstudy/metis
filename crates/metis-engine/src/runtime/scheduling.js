((adapters) => {
  'use strict';
  // All clocks are supplied by the sandbox bootstrap. No host bindings, wall
  // clock reads or networking occur in this module.
  const readNow = adapters.now, receiver = adapters.window, reportError = adapters.reportError;
  const apply = Reflect.apply, number = Number, finite = Number.isFinite;
  const mapGet = Map.prototype.get, mapSet = Map.prototype.set;
  const mapDelete = Map.prototype.delete, mapForEach = Map.prototype.forEach;
  const sizeGetter = Object.getOwnPropertyDescriptor(Map.prototype, 'size').get;
  const freeze = Object.freeze;
  const resolved = Promise.resolve(), then = Promise.prototype.then;
  Object.defineProperty(resolved, 'constructor', {value: undefined});
  const callbacks = new Map(), MAX_CALLBACKS = 100, FRAME_INTERVAL = 16;
  const size = () => apply(sizeGetter, callbacks, []);
  let clock = 0, nextId = 0, nextFrame = null, dispatching = false;
  let microtasks = 0, frame = null;
  const origin = number(adapters.timeOrigin);
  if (!finite(origin) || origin < 0) throw new TypeError('Invalid performance time origin');
  function now() {
    const value = number(readNow());
    if (!finite(value)) throw new TypeError('Invalid animation clock');
    if (value > clock) clock = value;
    return clock;
  }
  function requestAnimationFrame(callback) {
    if (typeof callback !== 'function') throw new TypeError('Animation callback must be a function');
    if (size() >= MAX_CALLBACKS) throw new RangeError('Animation callback limit');
    // Unsigned handles wrap without colliding with a pending callback.
    do { nextId = (nextId + 1) >>> 0; } while (!nextId || apply(mapGet, callbacks, [nextId]));
    apply(mapSet, callbacks, [nextId, callback]);
    if (nextFrame === null) nextFrame = now() + FRAME_INTERVAL;
    return nextId;
  }
  function cancelAnimationFrame(handle) {
    apply(mapDelete, callbacks, [number(handle) >>> 0]);
    if (!size()) nextFrame = null;
  }
  function queueMicrotask(callback) {
    if (typeof callback !== 'function') throw new TypeError('Microtask callback must be a function');
    if (microtasks >= MAX_CALLBACKS) throw new RangeError('Microtask callback limit');
    microtasks++;
    apply(then, resolved, [() => {
      microtasks--;
      try { apply(callback, undefined, []); }
      catch (error) { reportError(error, 'Microtask callback'); }
    }]);
  }
  function startFrame() {
    if (dispatching) return false;
    if (frame !== null) return true;
    const timestamp = now();
    if (nextFrame === null || timestamp < nextFrame) return false;
    // Keep handles so callbacks can still cancel siblings in this frame.
    const handles = []; let length = 0;
    apply(mapForEach, callbacks, [(_callback, handle) => { handles[length++] = handle; }]);
    nextFrame = null;
    frame = {handles, length, index: 0, timestamp};
    return true;
  }
  function runFrameCallback() {
    if (dispatching || frame === null) return false;
    while (frame.index < frame.length) {
      const handle = frame.handles[frame.index++];
      const callback = apply(mapGet, callbacks, [handle]);
      if (!callback) continue;
      apply(mapDelete, callbacks, [handle]);
      dispatching = true;
      try { apply(callback, receiver, [frame.timestamp]); }
      catch (error) {
        try { reportError(error, 'Timer callback'); } catch (_) { /* Keep dispatching. */ }
      } finally {
        dispatching = false;
      }
      if (frame.index < frame.length) return true;
    }
    if (size() && nextFrame === null) nextFrame = frame.timestamp + FRAME_INTERVAL;
    if (!size()) nextFrame = null;
    frame = null;
    return false;
  }
  function tick() {
    if (startFrame()) while (runFrameCallback()) {}
    return size();
  }
  const timing = adapters.navigationTiming;
  const navigation = timing ? freeze({
    name: adapters.documentURL, entryType: 'navigation', startTime: 0,
    responseStart: timing.response_start_ms, responseEnd: timing.response_end_ms,
  }) : null;
  const getEntries = () => navigation ? [navigation] : [];
  const getEntriesByType = type => type === 'navigation' ? getEntries() : [];
  const getEntriesByName = (name, type) =>
    navigation && name === navigation.name && (type === undefined || type === 'navigation') ? [navigation] : [];
  const performance = {now, timeOrigin: origin, getEntries, getEntriesByType, getEntriesByName,
    toJSON: () => ({timeOrigin: origin})};
  if (timing) {
    const legacy = {navigationStart: origin, responseStart: origin + timing.response_start_ms,
      responseEnd: origin + timing.response_end_ms};
    performance.timing = freeze({...legacy, toJSON: () => ({...legacy})});
  }
  // The document adds marks, measures and observers on the same clock.
  const timeline = adapters.timeline?.({now, origin, navigation, timing: performance.timing});
  if (timeline) Object.assign(performance, timeline.methods);
  return {requestAnimationFrame, cancelAnimationFrame, queueMicrotask, performance, timing: timeline?.classes, stage: timeline?.stage, tick, startFrame, runFrameCallback,
    pending: () => size() > 0 || microtasks > 0};
})
