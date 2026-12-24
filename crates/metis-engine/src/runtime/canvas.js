((DOMException, ElementType, dom, namedColors) => {
  'use strict';
  const contexts = new WeakMap(), canvases = new WeakMap();
  const apply = Reflect.apply, getMethod = WeakMap.prototype.get, setMethod = WeakMap.prototype.set;
  const get = (map, key) => apply(getMethod, map, [key]);
  const set = (map, key, value) => apply(setMethod, map, [key, value]);
  const Bytes = Uint8ClampedArray;
  const {floor, ceil, min, max, round, abs} = Math;
  const finite = Number.isFinite, define = Object.defineProperty;
  const MAX_PIXELS = 262144, MAX_LIVE_PIXELS = 1048576, MAX_SAVED = 256;
  const identity = () => [1,0,0,1,0,0];
  // Drawing state that is only remembered: nothing but rectangles and image data is drawn.
  const remembered = {
    strokeStyle:'#000000', globalAlpha:1, globalCompositeOperation:'source-over',
    lineWidth:1, lineCap:'butt', lineJoin:'miter', miterLimit:10, lineDashOffset:0,
    font:'10px sans-serif', textAlign:'start', textBaseline:'alphabetic', direction:'ltr',
    shadowBlur:0, shadowColor:'rgba(0, 0, 0, 0)', shadowOffsetX:0, shadowOffsetY:0,
    imageSmoothingEnabled:true, imageSmoothingQuality:'low', filter:'none',
    letterSpacing:'0px', wordSpacing:'0px', fontKerning:'auto', textRendering:'auto',
  };
  const fresh = () => ({color:[0,0,0,255], style:null, matrix:identity(), dash:[], values:{__proto__:null,...remembered}});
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
    state.drawing = fresh();
    state.saved = [];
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
  function allocate(state, width, height) {
    if (state.pixels) return;
    const count = pixelCount(width, height);
    if (allocated + count > MAX_LIVE_PIXELS) throw new DOMException('Document canvas limit exceeded', 'QuotaExceededError');
    state.pixels = new Bytes(count * 4);
    state.width = width; state.height = height;
    allocated += count;
  }
  function paint(context, clear, x, y, w, h) {
    const state = stateOf(context);
    x = +x; y = +y; w = +w; h = +h;
    const [a,b,c,d,e,f] = state.drawing.matrix;
    // A turned or skewed rectangle, or one filled with a gradient, is not drawn.
    if (b !== 0 || c !== 0 || (!clear && state.drawing.style)) return;
    x = a * x + e; w = a * w; y = d * y + f; h = d * h;
    if (!finite(x) || !finite(y) || !finite(w) || !finite(h) || w === 0 || h === 0) return;
    const width = dimension(state.canvas, 'width'), height = dimension(state.canvas, 'height');
    if (state.pixels && (state.width !== width || state.height !== height)) reset(state.canvas);
    const left = max(0, min(x, x + w)), right = min(width, max(x, x + w));
    const top = max(0, min(y, y + h)), bottom = min(height, max(y, y + h));
    if (left >= right || top >= bottom || (clear && !state.pixels)) return;
    allocate(state, width, height);
    const pixels = state.pixels, source = state.drawing.color;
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
    get fillStyle() { const {drawing} = stateOf(this); return drawing.style ?? serializeColor(drawing.color); }
    set fillStyle(value) {
      const {drawing} = stateOf(this);
      if (value instanceof CanvasGradient || value instanceof CanvasPattern) { drawing.style = value; return; }
      const next = color(value);
      if (next) { drawing.color = next; drawing.style = null; }
    }
    save() {
      const state = stateOf(this), {saved, drawing} = state;
      if (saved.length < MAX_SAVED) saved[saved.length] = {
        color:[...drawing.color], style:drawing.style, matrix:[...drawing.matrix],
        dash:[...drawing.dash], values:{__proto__:null,...drawing.values},
      };
    }
    restore() {
      const state = stateOf(this), {saved} = state;
      if (!saved.length) return;
      state.drawing = saved[saved.length - 1];
      saved.length -= 1;
    }
    reset() { reset(stateOf(this).canvas); }
    isContextLost() { stateOf(this); return false; }
    getContextAttributes() { stateOf(this); return {alpha:true,colorSpace:'srgb',desynchronized:false,willReadFrequently:false}; }
    getTransform() { const [a,b,c,d,e,f] = stateOf(this).drawing.matrix; return {a,b,c,d,e,f,is2D:true,isIdentity:a===1&&!b&&!c&&d===1&&!e&&!f}; }
    setTransform(a,b,c,d,e,f) {
      const {drawing} = stateOf(this);
      const next = typeof a === 'object' && a ? [a.a??1,a.b??0,a.c??0,a.d??1,a.e??0,a.f??0] : arguments.length ? [a,b,c,d,e,f] : identity();
      if (next.every(n => finite(+n))) drawing.matrix = next.map(Number);
    }
    resetTransform() { stateOf(this).drawing.matrix = identity(); }
    transform(a,b,c,d,e,f) {
      const {drawing} = stateOf(this), [g,h,i,j,k,l] = drawing.matrix;
      const next = [g*a+i*b, h*a+j*b, g*c+i*d, h*c+j*d, g*e+i*f+k, h*e+j*f+l];
      if (next.every(finite)) drawing.matrix = next;
    }
    translate(x,y) { this.transform(1,0,0,1,+x,+y); }
    scale(x,y) { this.transform(+x,0,0,+y,0,0); }
    rotate(angle) { const c = Math.cos(+angle), s = Math.sin(+angle); this.transform(c,s,-s,c,0,0); }
    setLineDash(segments) {
      const {drawing} = stateOf(this), dash = Array.from(segments).slice(0,64).map(Number);
      if (dash.every(n => finite(n) && n >= 0)) drawing.dash = dash.length % 2 ? [...dash,...dash] : dash;
    }
    getLineDash() { return [...stateOf(this).drawing.dash]; }
    createLinearGradient(x0,y0,x1,y1) { stateOf(this); return dom.create(CanvasGradient.prototype); }
    createRadialGradient(x0,y0,r0,x1,y1,r1) { stateOf(this); return dom.create(CanvasGradient.prototype); }
    createConicGradient(angle,x,y) { stateOf(this); return dom.create(CanvasGradient.prototype); }
    createPattern(image,repetition) { stateOf(this); return dom.create(CanvasPattern.prototype); }
    measureText(text) {
      const {drawing} = stateOf(this);
      const size = min(1000, +(/(\d+(?:\.\d+)?)px/.exec(drawing.values.font)?.[1] ?? 10));
      const width = dom.string(text).length * size * 0.55;
      return {width, actualBoundingBoxLeft:0, actualBoundingBoxRight:width,
        actualBoundingBoxAscent:size*0.8, actualBoundingBoxDescent:size*0.2,
        fontBoundingBoxAscent:size*0.9, fontBoundingBoxDescent:size*0.25,
        emHeightAscent:size*0.8, emHeightDescent:size*0.2, hangingBaseline:size*0.8, alphabeticBaseline:0, ideographicBaseline:-size*0.2};
    }
    createImageData(w,h) {
      stateOf(this);
      if (typeof w === 'object' && w) ({width:w, height:h} = w);
      w = abs(+w >> 0); h = abs(+h >> 0);
      if (!w || !h) throw new DOMException('Empty canvas region', 'IndexSizeError');
      return {data:new Bytes(pixelCount(w,h) * 4),width:w,height:h,colorSpace:'srgb'};
    }
    putImageData(image,x,y) {
      const state = stateOf(this);
      if (arguments.length < 3) throw new TypeError('putImageData requires three arguments');
      const {data,width:w,height:h} = image;
      x = +x >> 0; y = +y >> 0;
      if (!(data instanceof Bytes) || data.length !== w * h * 4) throw new TypeError('putImageData requires image data');
      const width = dimension(state.canvas, 'width'), height = dimension(state.canvas, 'height');
      if (state.pixels && (state.width !== width || state.height !== height)) reset(state.canvas);
      if (x >= width || y >= height || x + w <= 0 || y + h <= 0) return;
      allocate(state, width, height);
      for (let row = max(y,0); row < min(y+h,height); row++) {
        for (let col = max(x,0); col < min(x+w,width); col++) {
          const to = (row * width + col) * 4, from = ((row-y)*w + col-x)*4;
          for (let ch = 0; ch < 4; ch++) state.pixels[to+ch] = data[from+ch];
        }
      }
    }
    isPointInPath() { stateOf(this); return false; }
    isPointInStroke() { stateOf(this); return false; }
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
  for (const key of Object.keys(remembered)) define(CanvasRenderingContext2D.prototype,key,{
    enumerable:true,configurable:true,
    get(){return stateOf(this).drawing.values[key];},
    set(value){
      const {values} = stateOf(this).drawing, kind = typeof remembered[key];
      if (kind === 'number') { const n = +value; if (finite(n)) values[key] = n; }
      else if (kind === 'boolean') values[key] = !!value;
      else if (typeof value === 'string' && value.length <= 256) values[key] = value;
      else if (key === 'strokeStyle' && (value instanceof CanvasGradient || value instanceof CanvasPattern)) values[key] = value;
    },
  });
  // Accepted so that a page drawing a chart or a code goes on running: these leave the pixels alone.
  const undrawn = ['beginPath','closePath','moveTo','lineTo','rect','roundRect','arc','arcTo','ellipse',
    'bezierCurveTo','quadraticCurveTo','fill','stroke','clip','strokeRect','fillText','strokeText',
    'drawImage','drawFocusIfNeeded','scrollPathIntoView'];
  for (const key of undrawn) define(CanvasRenderingContext2D.prototype,key,{
    writable:true,configurable:true,value:{[key](){stateOf(this);}}[key],
  });
  class CanvasGradient {
    constructor() { throw new TypeError('Illegal constructor'); }
    addColorStop(offset,value) {
      offset = +offset;
      if (!(offset >= 0 && offset <= 1)) throw new DOMException('Color stop offset is outside 0 to 1', 'IndexSizeError');
      if (!color(value)) throw new DOMException('Color stop color cannot be read', 'SyntaxError');
    }
  }
  class CanvasPattern {
    constructor() { throw new TypeError('Illegal constructor'); }
    setTransform() {}
  }
  class Path2D {
    constructor(path) {}
    addPath() {}
  }
  for (const key of ['closePath','moveTo','lineTo','rect','roundRect','arc','arcTo','ellipse','bezierCurveTo','quadraticCurveTo'])
    define(Path2D.prototype,key,{writable:true,configurable:true,value:{[key](){}}[key]});
  // The pixels are never handed out as a file; these answer as a canvas that cannot be encoded.
  define(ElementType.prototype,'toDataURL',{writable:true,configurable:true,value:function toDataURL(){check(this);return 'data:,';}});
  define(ElementType.prototype,'toBlob',{writable:true,configurable:true,value:function toBlob(callback){
    check(this);
    if (typeof callback !== 'function') throw new TypeError('toBlob requires a callback');
    setTimeout(() => callback(null), 0);
  }});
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
        state = {canvas:this,context,pixels:null,drawing:fresh(),saved:[]};
        set(canvases,this,state);set(contexts,context,state);reset(this);
      }
      return state.context;
    },
  });
  define(CanvasRenderingContext2D.prototype,Symbol.toStringTag,{value:'CanvasRenderingContext2D',configurable:true});
  return {CanvasRenderingContext2D,CanvasGradient,CanvasPattern,Path2D,reset};
})
