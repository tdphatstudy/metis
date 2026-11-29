((DOMException, ElementType, dom, namedColors) => {
  'use strict';
  const contexts = new WeakMap(), canvases = new WeakMap();
  const apply = Reflect.apply, getMethod = WeakMap.prototype.get, setMethod = WeakMap.prototype.set;
  const get = (map, key) => apply(getMethod, map, [key]);
  const set = (map, key, value) => apply(setMethod, map, [key, value]);
  const Bytes = Uint8ClampedArray;
  const {floor, ceil, min, max, round} = Math;
  const finite = Number.isFinite, define = Object.defineProperty;
  const MAX_PIXELS = 262144, MAX_LIVE_PIXELS = 1048576;
  let allocated = 0;
  function check(canvas) {
    const name = dom.name(canvas);
    if (name.namespaceURI !== dom.namespace || name.localName !== 'canvas')
      throw new TypeError('Illegal HTMLCanvasElement invocation');
  }
  function dimension(canvas, key) {
    const raw = dom.get(canvas, key);
    const parsed = raw?.match(/^[\t\n\f\r ]*\+?([0-9]+)/);
    const number = parsed ? +parsed[1] : Infinity;
    return number <= 2147483647 ? number : key === 'width' ? 300 : 150;
  }
  function pixelCount(width, height) {
    const count = width * height;
    if (count > MAX_PIXELS) throw new DOMException('Canvas pixel limit exceeded', 'QuotaExceededError');
    return count;
  }
  function reset(canvas) {
    const state = get(canvases, canvas);
    if (!state) return;
    if (state.pixels) allocated -= state.pixels.length / 4;
    state.pixels = null;
    state.color = [0, 0, 0, 255];
  }
  function stateOf(context) {
    const state = get(contexts, context);
    if (!state) throw new TypeError('Illegal CanvasRenderingContext2D invocation');
    return state;
  }
  function color(value) {
    if (typeof value !== 'string' || value.length > 128) return null;
    const text = value.trim().toLowerCase();
    if (text === 'transparent') return [0, 0, 0, 0];
    if (text === 'currentcolor') return [0, 0, 0, 255];
    const named = namedColors[text];
    if (named) return [named[0], named[1], named[2], 255];
    if (/^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(text)) {
      const short = text.length <= 5, channels = [0, 0, 0, 255];
      for (let i = 1, index = 0; i < text.length; i += short ? 1 : 2, index++) {
        channels[index] = short ? +('0x' + text[i] + text[i]) : +('0x' + text[i] + text[i + 1]);
      }
      return channels;
    }
    const match = /^(rgb|rgba|hsl|hsla)\(([^()]*)\)$/.exec(text);
    if (!match) return null;
    const hsl = match[1][0] === 'h', body = match[2].trim();
    let values;
    if (body.includes(',')) {
      if (body.includes('/')) return null;
      values = body.split(/\s*,\s*/);
    } else {
      const parts = body.split(/\s*\/\s*/);
      if (parts.length > 2) return null;
      values = parts[0].trim().split(/\s+/);
      if (values.length !== 3) return null;
      if (parts.length > 1) values.push(parts[1].trim());
    }
    if (values.length < 3 || values.length > 4) return null;
    let rgb;
    if (hsl) {
      const angle = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|rad|grad|turn)?$/.exec(values[0]);
      if (!angle || !values[1].endsWith('%') || !values[2].endsWith('%')) return null;
      const degrees = +angle[1] * (angle[2] === 'rad' ? 180 / Math.PI : angle[2] === 'grad' ? 0.9 : angle[2] === 'turn' ? 360 : 1);
      if (!finite(degrees)) return null;
      const hue = (degrees % 360 + 360) % 360 / 30;
      rgb = (saturation, lightness) => {
        const s = saturation / 255, l = lightness / 255;
        const a = s * min(l,1-l);
        const channel = n => {
          const k = (n + hue) % 12;
          return round((l - a * max(-1,min(k-3,9-k,1))) * 255);
        };
        return [channel(0),channel(8),channel(4)];
      };
    }
    const channels = [0, 0, 0, 255];
    for (let i = hsl ? 1 : 0; i < values.length; i++) {
      const value = values[i], percent = value.endsWith('%');
      if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?%?$/.test(value)) return null;
      const number = +(percent ? value.slice(0, -1) : value);
      if (!finite(number)) return null;
      const channel = min(255, max(0, percent ? number / 100 * 255 : i === 3 ? number * 255 : number));
      channels[i] = hsl && i < 3 ? channel : round(channel);
    }
    if (rgb) { const result = rgb(channels[1],channels[2]); return [result[0],result[1],result[2],channels[3]]; }
    return channels;
  }
  function serializeColor(color) {
    if (color[3] === 255) {
      const hex = '0123456789abcdef';
      let text = '#';
      for (let i = 0; i < 3; i++) text += hex[color[i] >> 4] + hex[color[i] & 15];
      return text;
    }
    return 'rgba(' + color[0] + ', ' + color[1] + ', ' + color[2] + ', ' + round(color[3] / 255 * 1000) / 1000 + ')';
  }
  function paint(context, clear, x, y, w, h) {
    const state = stateOf(context);
    x = +x; y = +y; w = +w; h = +h;
    if (!finite(x) || !finite(y) || !finite(w) || !finite(h) || w === 0 || h === 0) return;
    const width = dimension(state.canvas, 'width'), height = dimension(state.canvas, 'height');
    if (state.pixels && (state.width !== width || state.height !== height)) reset(state.canvas);
    const left = max(0, min(x, x + w)), right = min(width, max(x, x + w));
    const top = max(0, min(y, y + h)), bottom = min(height, max(y, y + h));
    if (left >= right || top >= bottom || (clear && !state.pixels)) return;
    if (!state.pixels) {
      const count = pixelCount(width, height);
      if (allocated + count > MAX_LIVE_PIXELS) throw new DOMException('Document canvas limit exceeded', 'QuotaExceededError');
      state.pixels = new Bytes(count * 4);
      state.width = width; state.height = height;
      allocated += count;
    }
    const pixels = state.pixels, source = state.color;
    for (let row = floor(top); row < ceil(bottom); row++) {
      for (let col = floor(left); col < ceil(right); col++) {
        const index = (row * width + col) * 4;
        const coverage = (min(col + 1, right) - max(col, left)) * (min(row + 1, bottom) - max(row, top));
        const alpha = pixels[index + 3] / 255;
        if (clear) {
          pixels[index + 3] = alpha * (1 - coverage) * 255;
          if (!pixels[index + 3]) for (let ch = 0; ch < 3; ch++) pixels[index + ch] = 0;
        } else {
          const foreground = coverage * source[3] / 255, background = alpha * (1 - foreground);
          const total = foreground + background;
          if (total === 0) continue;
          for (let ch = 0; ch < 3; ch++) pixels[index + ch] = (source[ch] * foreground + pixels[index + ch] * background) / total;
          pixels[index + 3] = total * 255;
        }
      }
    }
  }
  class CanvasRenderingContext2D {
    constructor() { throw new TypeError('Illegal constructor'); }
    get canvas() { return stateOf(this).canvas; }
    get fillStyle() { return serializeColor(stateOf(this).color); }
    set fillStyle(value) { const state = stateOf(this), next = color(value); if (next) state.color = next; }
    fillRect(x,y,w,h) { if (arguments.length < 4) throw new TypeError('fillRect requires four arguments'); paint(this,false,x,y,w,h); }
    clearRect(x,y,w,h) { if (arguments.length < 4) throw new TypeError('clearRect requires four arguments'); paint(this,true,x,y,w,h); }
    getImageData(x,y,w,h) {
      const state = stateOf(this);
      if (arguments.length < 4) throw new TypeError('getImageData requires four arguments');
      x = +x >> 0; y = +y >> 0; w = +w >> 0; h = +h >> 0;
      if (!w || !h) throw new DOMException('Empty canvas region', 'IndexSizeError');
      if (w < 0) { x += w; w = -w; }
      if (h < 0) { y += h; h = -h; }
      const data = new Bytes(pixelCount(w,h) * 4);
      if (state.pixels) {
        const {width,height} = state;
        for (let row = max(y,0); row < min(y+h,height); row++) {
          for (let col = max(x,0); col < min(x+w,width); col++) {
            const from = (row * width + col) * 4, to = ((row-y)*w + col-x)*4;
            for (let ch = 0; ch < 4; ch++) data[to+ch] = state.pixels[from+ch];
          }
        }
      }
      return {data,width:w,height:h,colorSpace:'srgb'};
    }
  }
  for (const key of ['width','height']) define(ElementType.prototype,key,{
    enumerable:true,configurable:true,
    get(){check(this);return dimension(this,key);},
    set(value){check(this);dom.set(this,key,(+value>>>0)+'');},
  });
  define(ElementType.prototype,'getContext',{
    enumerable:true,configurable:true,writable:true,
    value:function getContext(type){
      check(this);
      if (!arguments.length) throw new TypeError('getContext requires a type');
      if (dom.string(type) !== '2d') return null;
      let state = get(canvases,this);
      if (!state) {
        const context = dom.create(CanvasRenderingContext2D.prototype);
        state = {canvas:this,context,pixels:null};
        set(canvases,this,state);set(contexts,context,state);reset(this);
      }
      return state.context;
    },
  });
  define(CanvasRenderingContext2D.prototype,Symbol.toStringTag,{value:'CanvasRenderingContext2D',configurable:true});
  return {CanvasRenderingContext2D,reset};
})
