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
  const callbacks = new Map(), MAX_CALLBACKS = 100, FRAME_INTERVAL = 16;
  const size = () => apply(sizeGetter, callbacks, []);
  let clock = 0, nextId = 0, nextFrame = null, dispatching = false;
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
  function tick() {
    const timestamp = now();
    if (dispatching || nextFrame === null || timestamp < nextFrame) return size();
    // Snapshot handles, retaining records so one callback can cancel another.
    // New callbacks are always deferred, even after a large clock jump.
    const batch = []; let length = 0;
    apply(mapForEach, callbacks, [(_callback, handle) => { batch[length++] = handle; }]);
    nextFrame = null; dispatching = true;
    try {
      for (let index = 0; index < length; index++) {
        const handle = batch[index], callback = apply(mapGet, callbacks, [handle]);
        if (!callback) continue;
        apply(mapDelete, callbacks, [handle]);
        try { apply(callback, receiver, [timestamp]); }
        catch (error) {
          // Use the existing bounded, sanitized timer diagnostic channel.
          try { reportError(error, 'Timer callback'); } catch (_) { /* Keep dispatching. */ }
        }
      }
    } finally {
      dispatching = false;
      if (size() && nextFrame === null) nextFrame = timestamp + FRAME_INTERVAL;
      if (!size()) nextFrame = null;
    }
    return size();
  }
  const performance = freeze({now, timeOrigin: origin, toJSON: () => ({timeOrigin: origin})});
  return {requestAnimationFrame, cancelAnimationFrame, performance, tick, pending: () => size() > 0};
})
