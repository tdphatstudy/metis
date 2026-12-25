((DOMException, compileSelector) => {
  'use strict';
  const MAX_TEXT = 65_536, MAX_VALUE = 4096, MAX_DECLARATIONS = 512;
  const styles = new WeakMap(), states = new WeakMap();
  const lower = value => value.replace(/[A-Z]/g, c => c.toLowerCase());
  const trim = value => value.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
  const domString = value => { if (typeof value === 'symbol') throw new TypeError('Cannot convert a Symbol to DOMString'); return String(value); };
  function byteLength(value) {
    let bytes = 0;
    for (const c of value) { const point = c.codePointAt(0); bytes += point < 0x80 ? 1 : point < 0x800 ? 2 : point < 0x10000 ? 3 : 4; }
    return bytes;
  }
  const over = (value, maximum) => value.length > maximum || byteLength(value) > maximum;
  function quota(value, maximum, label) {
    if (over(value, maximum)) throw new RangeError(label + ' limit');
  }
  const sides = ['top', 'right', 'bottom', 'left'];
  const shorthands = new Map([
    ['margin', sides.map(side => 'margin-' + side)],
    ['padding', sides.map(side => 'padding-' + side)],
    ['gap', ['row-gap', 'column-gap']],
    ['inset', sides],
    ['overflow', ['overflow-x', 'overflow-y']],
    ['background', ['background-color']],
    ['border', sides.flatMap(side => ['width', 'style', 'color'].map(part => 'border-' + side + '-' + part))],
    ...sides.map(side => ['border-' + side, ['width', 'style', 'color'].map(part => 'border-' + side + '-' + part)]),
    ...['width', 'style', 'color'].map(part => ['border-' + part, sides.map(side => 'border-' + side + '-' + part)]),
  ]);
  const supported = new Set(('display visibility white-space color background-color grid-template-columns flex-direction column-gap row-gap font-weight font-size box-sizing width min-width max-width height min-height max-height content line-height direction opacity position').split(' '));
  // Known CSS that only the layout engine reads, or nothing here does. Its values are kept as
  // written: a script that changes one property must not strip the others from the element.
  const kept = new Set(('top right bottom left z-index float clear order cursor transform transform-origin transform-style transform-box translate scale rotate perspective perspective-origin backface-visibility filter backdrop-filter mix-blend-mode isolation will-change contain contain-intrinsic-size content-visibility container container-name container-type clip clip-path resize zoom appearance all '
    + 'overflow-x overflow-y overflow-wrap overflow-anchor overscroll-behavior overscroll-behavior-x overscroll-behavior-y scroll-behavior scroll-margin scroll-margin-top scroll-padding scroll-padding-top scroll-snap-type scroll-snap-align scroll-snap-stop scrollbar-width scrollbar-color scrollbar-gutter touch-action pointer-events user-select '
    + 'flex flex-grow flex-shrink flex-basis flex-flow flex-wrap align-items align-content align-self justify-content justify-items justify-self place-items place-content place-self '
    + 'grid grid-area grid-template grid-template-rows grid-template-areas grid-auto-flow grid-auto-rows grid-auto-columns grid-row grid-row-start grid-row-end grid-column grid-column-start grid-column-end grid-gap grid-row-gap grid-column-gap columns column-count column-width column-rule column-span column-fill break-inside break-before break-after page-break-inside page-break-before page-break-after orphans widows '
    + 'text-align text-align-last text-transform text-decoration text-decoration-line text-decoration-color text-decoration-style text-decoration-thickness text-underline-offset text-indent text-overflow text-shadow text-wrap text-rendering text-orientation letter-spacing word-spacing word-break word-wrap hyphens line-break line-clamp tab-size vertical-align writing-mode unicode-bidi quotes '
    + 'font font-family font-style font-variant font-variant-numeric font-stretch font-feature-settings font-variation-settings font-kerning font-optical-sizing font-display list-style list-style-type list-style-position list-style-image '
    + 'background-image background-position background-position-x background-position-y background-size background-repeat background-attachment background-clip background-origin background-blend-mode border-radius border-top-left-radius border-top-right-radius border-bottom-left-radius border-bottom-right-radius border-image border-collapse border-spacing box-shadow outline outline-width outline-style outline-color outline-offset caption-side empty-cells table-layout '
    + 'margin-inline margin-inline-start margin-inline-end margin-block margin-block-start margin-block-end padding-inline padding-inline-start padding-inline-end padding-block padding-block-start padding-block-end inset-inline inset-inline-start inset-inline-end inset-block inset-block-start inset-block-end inline-size block-size min-inline-size min-block-size max-inline-size max-block-size border-inline border-block border-inline-start border-inline-end border-block-start border-block-end border-start-start-radius border-start-end-radius border-end-start-radius border-end-end-radius '
    + 'transition transition-property transition-duration transition-delay transition-timing-function transition-behavior animation animation-name animation-duration animation-delay animation-timing-function animation-iteration-count animation-direction animation-fill-mode animation-play-state animation-timeline view-transition-name offset-path object-fit object-position image-rendering aspect-ratio accent-color caret-color color-scheme forced-color-adjust print-color-adjust '
    + 'mask mask-image mask-size mask-position mask-repeat fill fill-opacity fill-rule stroke stroke-width stroke-opacity stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stop-color stop-opacity counter-reset counter-increment counter-set shape-outside anchor-name position-anchor position-area field-sizing interpolate-size '
    + '-webkit-line-clamp -webkit-box-orient -webkit-box-flex -webkit-box-align -webkit-box-pack -webkit-text-fill-color -webkit-text-stroke -webkit-text-stroke-width -webkit-text-stroke-color -webkit-text-size-adjust text-size-adjust -webkit-font-smoothing -moz-osx-font-smoothing -webkit-tap-highlight-color -webkit-overflow-scrolling -webkit-user-select -webkit-user-drag -webkit-app-region -webkit-appearance -webkit-transform -webkit-transition -webkit-animation -webkit-filter -webkit-backdrop-filter -webkit-background-clip -webkit-box-shadow -webkit-mask -webkit-mask-image -webkit-mask-size -webkit-mask-position -webkit-mask-repeat -webkit-touch-callout').split(' '));
  for (const [name, longhands] of shorthands) { supported.add(name); for (const longhand of longhands) supported.add(longhand); }
  const namedColors = new Set(('aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen transparent currentcolor').split(' '));
  const borderStyles = new Set(['none', 'hidden', 'solid', 'dashed', 'dotted', 'double']);
  const wideKeywords = new Set(['inherit', 'initial', 'unset', 'revert', 'revert-layer']);
  const custom = name => /^--[-_a-zA-Z0-9\u0080-\uFFFF]+$/.test(name);
  function property(value) {
    const name = domString(value);
    if (custom(name)) { quota(name, 128, 'CSS property name'); return name; }
    const normalized = lower(name);
    return supported.has(normalized) || kept.has(normalized) ? normalized : null;
  }
  function cssIdentifier(source) {
    let result = '';
    for (let i = 0; i < source.length; i++) {
      const c = source[i];
      if (c !== '\\') { result += c; continue; }
      if (++i >= source.length || /[\r\n\f]/.test(source[i])) return null;
      let digits = '';
      while (i < source.length && digits.length < 6 && /[0-9a-fA-F]/.test(source[i])) digits += source[i++];
      if (digits) {
        const point = parseInt(digits, 16);
        result += point === 0 || point > 0x10FFFF || (point >= 0xD800 && point <= 0xDFFF) ? '\uFFFD' : String.fromCodePoint(point);
        if (/[\t\n\f\r ]/.test(source[i] || '')) continue;
        i--;
      } else result += source[i];
    }
    return property(result);
  }
  // Token boundaries are retained while comments/whitespace are normalized.
  // Semicolons, colons and bangs inside strings or blocks remain value data.
  function valueTokens(source, allowImportant) {
    if (over(source, MAX_VALUE)) return null;
    source = source.replace(/\r\n?|\f/g, '\n').replace(/\0/g, '\uFFFD');
    let value = '', quote = null, escaped = false, pendingSpace = false;
    const stack = [], words = []; let wordStart = 0, bang = -1, hasVar = false;
    const finishWord = () => { if (wordStart < value.length) words.push(value.slice(wordStart)); wordStart = value.length; };
    for (let i = 0; i < source.length; i++) {
      const c = source[i];
      if (quote) {
        if (escaped && c === '\n') { value = value.slice(0, -1); escaped = false; continue; }
        if (!escaped && /[\r\n\f]/.test(c)) return null;
        value += c;
        if (escaped) escaped = false;
        else if (c === '\\') escaped = true;
        else if (c === quote) quote = null;
        continue;
      }
      if (c === '/' && source[i + 1] === '*') {
        const end = source.indexOf('*/', i + 2);
        i = end < 0 ? source.length : end + 1;
        pendingSpace = true; continue;
      }
      if (/[\t\n\f\r ]/.test(c)) { pendingSpace = true; continue; }
      if (pendingSpace && value.length) {
        if (!stack.length) finishWord();
        value += ' '; wordStart = stack.length ? wordStart : value.length;
      }
      pendingSpace = false;
      if (c === '\\') {
        value += c;
        if (++i >= source.length || /[\r\n\f]/.test(source[i])) return null;
        value += source[i]; continue;
      }
      if (c === '"' || c === "'") { quote = c; value += c; continue; }
      if (c === '(' || c === '[' || c === '{') {
        if (c === '(' && /(?:^|[^-_a-zA-Z0-9])var$/i.test(value)) hasVar = true;
        stack.push(c === '(' ? ')' : c === '[' ? ']' : '}');
        if (stack.length >= 16) throw new RangeError('CSS value nesting limit');
      } else if (c === ')' || c === ']' || c === '}') {
        if (stack.pop() !== c) return null;
      } else if (!stack.length && c === ';') return null;
      else if (!stack.length && c === '!') { if (bang >= 0) return null; bang = value.length; }
      value += c;
    }
    if (quote || stack.length || escaped) return null;
    finishWord();
    let priority = '';
    if (bang >= 0) {
      if (!allowImportant || !/^![\t\n\f\r ]*important$/i.test(value.slice(bang))) return null;
      value = trim(value.slice(0, bang)); priority = 'important';
      // Re-tokenize only the bounded value, never interpret it as source code.
      const parsed = valueTokens(value, false);
      if (!parsed) return null;
      return {...parsed, priority};
    }
    if (over(value, MAX_VALUE)) return null;
    return {value, words, hasVar, priority};
  }
  function color(value) {
    value = lower(value);
    if (namedColors.has(value) || /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(value)) return true;
    if (/^(?:oklch|oklab|lch|lab|hwb|color|color-mix|light-dark)\(.+\)$/.test(value)) return true;
    const match = /^(rgba?|hsla?)\((.*)\)$/.exec(value);
    if (!match) return false;
    const parts = match[2].split(/[, /]+/).filter(Boolean);
    if (parts.length < 3 || parts.length > 4 || !parts.every(part => /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:%|deg)?$/.test(part))) return false;
    return match[1].startsWith('rgb') ? parts.every(part => !part.endsWith('deg')) : parts[1].endsWith('%') && parts[2].endsWith('%');
  }
  function length(value, negative = false, percentage = true) {
    if (/^(?:calc|min|max|clamp|env)\(.+\)$/i.test(value)) return true;
    return (negative ? /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?(?:[a-z]+|%)?$/i : /^\+?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?(?:[a-z]+|%)?$/i).test(value)
      && (!/[a-z]$/i.test(value) || /\d(?:px|em|rem|ch|ex|ic|lh|rlh|cap|[sld]?v(?:w|h|min|max|i|b)|cq(?:w|h|i|b|min|max)|pt|pc|in|cm|mm|q)$/i.test(value))
      && (percentage || !value.endsWith('%')) && (/[a-z%]$/i.test(value) || Number(value) === 0);
  }
  const borderWidth = value => ['thin','medium','thick'].includes(lower(value)) || length(value, false, false);
  function four(values) {
    if (!values.length || values.length > 4) return null;
    return values.length === 1 ? Array(4).fill(values[0]) : values.length === 2 ? [values[0],values[1],values[0],values[1]] : values.length === 3 ? [values[0],values[1],values[2],values[1]] : values;
  }
  function expand(name, parsed) {
    const {value, words, hasVar} = parsed;
    if (custom(name)) return [[name, value]];
    if (!value) return null;
    const scope = shorthands.get(name);
    if (hasVar) return [[name, value]];
    if (wideKeywords.has(lower(value))) return scope ? scope.map(part => [part, value]) : [[name, value]];
    if (name === 'margin' || name === 'padding' || /^border-(width|style|color)$/.test(name)) {
      const validate = name === 'margin' ? word => word === 'auto' || length(word, true) : name === 'padding' ? word => length(word) : name === 'border-width' ? borderWidth : name === 'border-style' ? word => borderStyles.has(lower(word)) : color;
      const values = four(words);
      return values && values.every(validate) ? scope.map((part, index) => [part, values[index]]) : null;
    }
    if (name === 'border' || /^border-(top|right|bottom|left)$/.test(name)) {
      const components = [null, null, null];
      for (const word of words) {
        const part = borderWidth(word) ? 0 : borderStyles.has(lower(word)) ? 1 : color(word) ? 2 : -1;
        if (part < 0 || components[part] !== null) return null;
        components[part] = word;
      }
      if (!words.length) return null;
      const values = components.map((part, index) => part ?? ['medium','none','currentcolor'][index]);
      return scope.map((part, index) => [part, values[index % 3]]);
    }
    if (name === 'gap') return words.length > 0 && words.length <= 2 && words.every(word => lower(word) === 'normal' || length(word)) ? [[scope[0],words[0]],[scope[1],words[1] ?? words[0]]] : null;
    if (name === 'inset') { const values = four(words); return values && scope.map((part, index) => [part, values[index]]); }
    if (name === 'overflow') return words.length <= 2 ? [[scope[0],words[0]],[scope[1],words[1] ?? words[0]]] : null;
    if (name === 'background') return [color(value) ? ['background-color', value] : [name, value]];
    if (kept.has(name)) return [[name, value]];
    let valid = false;
    if (name === 'color' || name.endsWith('-color')) valid = color(value);
    else if (/^border-.*-width$/.test(name)) valid = borderWidth(value);
    else if (/^border-.*-style$/.test(name)) valid = borderStyles.has(lower(value));
    else if (name.startsWith('margin-')) valid = lower(value) === 'auto' || length(value, true);
    else if (name.startsWith('padding-')) valid = length(value);
    else if (name.endsWith('-gap')) valid = lower(value) === 'normal' || length(value);
    else if (name === 'box-sizing') valid = ['content-box','border-box'].includes(lower(value));
    else if (name === 'content') valid = /^(?:normal|none|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')$/i.test(value);
    else if (name === 'direction') valid = /^(?:rtl|ltr)$/i.test(value);
    else if (name === 'opacity') valid = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)%?$/.test(value);
    else if (name === 'position') valid = /^(?:static|relative|absolute|fixed|sticky|-webkit-sticky)$/i.test(value);
    else if (name === 'line-height') valid = length(value) || /^(?:normal|\+?(?:\d+(?:\.\d*)?|\.\d+))$/i.test(value);
    else if (['width','height','min-width','max-width','min-height','max-height'].includes(name)) valid = length(value) || /^\+?(?:\d+(?:\.\d*)?|\.\d+)(?:vw|vh)$/i.test(value) || (name.startsWith('max-') ? ['none','min-content','max-content','fit-content'] : ['auto','min-content','max-content','fit-content']).includes(lower(value));
    else if (name === 'display') valid = ['none','block','inline','inline-block','flex','inline-flex','grid','inline-grid','contents','table','inline-table','table-row','table-cell','table-row-group','table-header-group','table-footer-group','table-column','table-column-group','table-caption','list-item','flow-root','ruby','-webkit-box','-webkit-inline-box','-webkit-flex'].includes(lower(value));
    else if (name === 'visibility') valid = ['visible','hidden','collapse'].includes(lower(value));
    else if (name === 'white-space') valid = ['normal','pre','pre-wrap','pre-line','nowrap','break-spaces'].includes(lower(value));
    else if (name === 'font-size') valid = /^(?:[+]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?:px|pt|pc|in|cm|mm|q|em|rem|vw|%)|0|xx-small|x-small|small|medium|large|x-large|xx-large|xxx-large|larger|smaller)$/i.test(value);
    else if (name === 'font-weight') valid = ['normal','bold','bolder','lighter'].includes(lower(value)) || /^(?:[1-9]\d{0,2}|1000)$/.test(value);
    else if (name === 'flex-direction') valid = ['row','row-reverse','column','column-reverse'].includes(lower(value));
    else if (name === 'grid-template-columns') valid = lower(value) === 'none' || words.every(word => /^\d+(?:\.\d+)?fr$/i.test(word) || length(word) || /^(?:(?:minmax|repeat|fit-content)\(.+\)|auto|min-content|max-content|subgrid|masonry|\[.*\])$/i.test(word));
    return valid ? [[name, value]] : null;
  }
  const scope = name => shorthands.get(name) || [name];
  function properties(records) {
    const names = new Set();
    for (const record of records.values()) for (const name of scope(record.name)) names.add(name);
    if (names.size > MAX_DECLARATIONS) throw new RangeError('CSS declaration limit');
    return [...names];
  }
  function winner(records, name) {
    if (name.startsWith('--')) return records.get(name) || null;
    let selected = null;
    for (const record of records.values()) if (scope(record.name).includes(name) && (!selected || selected.priority !== 'important' || record.priority === 'important')) selected = record;
    return selected;
  }
  function apply(records, name, parsed, api = false) {
    const expanded = expand(name, parsed);
    if (!expanded) return false;
    const affected = scope(name);
    if (api) for (const record of [...records.values()]) if (affected.includes(record.name) || (shorthands.has(record.name) && scope(record.name).every(part => affected.includes(part)))) records.delete(record.name);
    for (const [part, value] of expanded) {
      const previous = records.get(part) || winner(records, part);
      if (!api && previous?.priority === 'important' && parsed.priority !== 'important') continue;
      records.delete(part); records.set(part, {name:part, value, priority:parsed.priority});
    }
    if (api) compact(records);
    return true;
  }
  function compact(records) {
    for (const record of [...records.values()]) if (scope(record.name).every(part => winner(records, part) !== record)) records.delete(record.name);
    properties(records);
  }
  function withoutComments(text) {
    let output = '';
    for (let i = 0; i < text.length; i++) {
      if (text[i] === '\\' && i + 1 < text.length) { output += text[i] + text[++i]; continue; }
      if (text[i] === '/' && text[i + 1] === '*') { const end = text.indexOf('*/', i + 2); output += ' '; if (end < 0) break; i = end + 1; }
      else output += text[i];
    }
    return output;
  }
  function parse(text) {
    quota(text, MAX_TEXT, 'CSS text');
    text = text.replace(/\r\n?|\f/g, '\n').replace(/\0/g, '\uFFFD');
    quota(text, MAX_TEXT, 'CSS text');
    const records = new Map(); let start = 0, colon = -1, quote = null, escaped = false, invalid = false, declarations = 0, skipBlock = false;
    const stack = [];
    function declaration(end) {
      const chunk = trim(withoutComments(text.slice(start, end)));
      if (!chunk) return;
      if (++declarations > MAX_DECLARATIONS) throw new RangeError('CSS declaration limit');
      if (invalid || colon < start) return;
      const rawName = trim(withoutComments(text.slice(start, colon)));
      const name = cssIdentifier(rawName);
      if (!name) return;
      const parsed = valueTokens(text.slice(colon + 1, end), true);
      if (parsed) apply(records, name, parsed);
    }
    for (let i = 0; i <= text.length; i++) {
      const c = text[i];
      if (quote) {
        if (escaped) escaped = false;
        else if (c === '\\') escaped = true;
        else if (c === quote) quote = null;
        else if (c === undefined || /[\r\n\f]/.test(c)) { invalid = true; quote = null; }
        if (c !== undefined) continue;
      }
      if (c === '/' && text[i + 1] === '*') { const end = text.indexOf('*/', i + 2); i = end < 0 ? text.length - 1 : end + 1; continue; }
      if (c === '\\') { i++; continue; }
      if (c === '"' || c === "'") { quote = c; continue; }
      if (c === '(' || c === '[' || c === '{') { if (c === '{' && !stack.length && colon < start) skipBlock = true; stack.push(c === '(' ? ')' : c === '[' ? ']' : '}'); if (stack.length >= 16) throw new RangeError('CSS declaration nesting limit'); }
      else if (c === ')' || c === ']' || c === '}') { if (stack.pop() !== c) invalid = true; if (!stack.length && skipBlock) { start = i + 1; colon = -1; invalid = false; skipBlock = false; } }
      else if (c === ':' && !stack.length && colon < start) colon = i;
      else if ((c === ';' && !stack.length) || c === undefined) {
        if (stack.length) invalid = true;
        declaration(i); start = i + 1; colon = -1; invalid = false;
      }
    }
    compact(records);
    return records;
  }
  function serialize(records) {
    const text = [...records.values()].map(record => record.name + ': ' + record.value + (record.priority ? ' !important' : '') + ';').join(' ');
    quota(text, MAX_TEXT, 'CSS text'); return text;
  }
  function stateOf(value) { const state = states.get(value); if (!state) throw new TypeError('Illegal CSSStyleDeclaration invocation'); return state; }
  function read(state) {
    if (state.compute) return state.compute();
    const raw = state.node.getAttribute('style') || '';
    if (raw !== state.raw) { const records = parse(raw); state.raw = raw; state.records = records; }
    return state.records;
  }
  function writable(state) { if (state.compute) throw new DOMException('Computed style is read-only','NoModificationAllowedError'); }
  function commit(state, records) {
    writable(state);
    const raw = serialize(records); state.node.setAttribute('style', raw); state.raw = raw; state.records = records;
  }
  function getValue(records, name) {
    if (!name) return '';
    const parts = scope(name), values = parts.map(part => winner(records, part));
    if (values.some(value => !value)) return '';
    const pending = values[0];
    if (shorthands.has(pending.name)) return pending.name === name && values.every(value => value === pending) ? pending.value : '';
    if (values.some(value => shorthands.has(value.name)) || values.some(value => value.priority !== values[0].priority)) return '';
    if (!shorthands.has(name)) return values[0].value;
    const strings = values.map(value => value.value);
    if (wideKeywords.has(lower(strings[0])) && strings.every(value => value === strings[0])) return strings[0];
    if (['margin','padding','border-width','border-style','border-color'].includes(name)) {
      if (strings[3] === strings[1]) { strings.pop(); if (strings[2] === strings[0]) { strings.pop(); if (strings[1] === strings[0]) strings.pop(); } }
      return strings.join(' ');
    }
    if (name === 'gap') return strings[0] === strings[1] ? strings[0] : strings.join(' ');
    if (name === 'border') return values.every((value, index) => value.value === strings[index % 3]) ? strings.slice(0, 3).join(' ') : '';
    return strings.join(' ');
  }
  function valueOf(state, name) {
    const value = getValue(read(state), name);
    if (value !== '' || !state.lookup || !name) return value;
    if (!shorthands.has(name)) return state.lookup(name);
    return getValue(new Map(scope(name).map(part => [part, {name:part, value:valueOf(state, part), priority:''}])), name);
  }
  function setProperty(state, name, value, priority) {
    writable(state);
    if (!name) return;
    const records = new Map(read(state));
    if (value === '') { remove(records, name); commit(state, records); return; }
    if (priority !== '' && lower(priority) !== 'important') return;
    const parsed = valueTokens(value, false);
    if (!parsed) return;
    parsed.priority = lower(priority);
    if (apply(records, name, parsed, true)) commit(state, records);
  }
  function remove(records, name) {
    const affected = scope(name);
    // One side of `padding: var(--x)` cannot be taken out of it; it stays until the whole is replaced.
    for (const record of [...records.values()]) if (affected.includes(record.name) || (shorthands.has(record.name) && scope(record.name).every(part => affected.includes(part)))) records.delete(record.name);
  }
  class CSSStyleDeclaration {
    constructor() { throw new TypeError('Illegal constructor'); }
    get cssText() { const state=stateOf(this); return state.compute ? '' : serialize(read(state)); }
    set cssText(value) { const state = stateOf(this); writable(state); commit(state, parse(value === null ? '' : domString(value))); }
    get length() { return properties(read(stateOf(this))).length; }
    get parentRule() { stateOf(this); return null; }
    item(index) { if (!arguments.length) throw new TypeError('item requires an index'); if (typeof index === 'bigint') throw new TypeError('Cannot convert BigInt to index'); return properties(read(stateOf(this)))[Number(index) >>> 0] || ''; }
    getPropertyValue(name) { if (!arguments.length) throw new TypeError('getPropertyValue requires a property'); return valueOf(stateOf(this), property(name)); }
    getPropertyPriority(name) { if (!arguments.length) throw new TypeError('getPropertyPriority requires a property'); name = property(name); if (!name) return ''; const records = read(stateOf(this)); return scope(name).every(part => winner(records, part)?.priority === 'important') ? 'important' : ''; }
    setProperty(name, value, priority = '') { if (arguments.length < 2) throw new TypeError('setProperty requires property and value'); name = property(name); value = value === null ? '' : domString(value); priority = domString(priority); setProperty(stateOf(this), name, value, priority); }
    removeProperty(name) { if (!arguments.length) throw new TypeError('removeProperty requires a property'); const state = stateOf(this); writable(state); name = property(name); if (!name) return ''; const records = new Map(read(state)), value = getValue(records, name); remove(records, name); commit(state, records); return value; }
    *[Symbol.iterator]() { for (let index = 0; index < this.length; index++) yield this.item(index); }
  }
  Object.defineProperty(CSSStyleDeclaration.prototype, Symbol.toStringTag, {value:'CSSStyleDeclaration', configurable:true});
  function namedProperty(key) {
    if (typeof key !== 'string') return null;
    if (key === 'cssFloat') return 'float';
    if (/^webkit[A-Z]/.test(key)) key = 'W' + key.slice(1);
    if (key.startsWith('--')) return property(key);
    return property(key.replace(/[A-Z]/g, c => '-' + lower(c)));
  }
  const index = key => typeof key === 'string' && /^(?:0|[1-9]\d*)$/.test(key) && Number(key) < 0xFFFFFFFF;
  function declaration(state) {
    const target = Object.create(CSSStyleDeclaration.prototype);
    const style = new Proxy(target, {
      get(target, key, receiver) {
        if (Reflect.has(target, key)) return Reflect.get(target, key, receiver);
        if (index(key)) return properties(read(state))[Number(key)];
        const name = namedProperty(key); return name ? valueOf(state, name) : undefined;
      },
      set(target, key, value, receiver) {
        if (Reflect.has(target, key)) return Reflect.set(target, key, value, receiver);
        if (index(key)) return false;
        const name = namedProperty(key);
        if (name) { setProperty(state, name, value === null ? '' : domString(value), ''); return true; }
        return Reflect.set(target, key, value, receiver);
      },
      has(target, key) { return Reflect.has(target, key) || (index(key) ? Number(key) < properties(read(state)).length : namedProperty(key) !== null); },
      ownKeys(target) { return [...new Set([...properties(read(state)).map((_, i) => String(i)), ...Reflect.ownKeys(target)])]; },
      getOwnPropertyDescriptor(target, key) { if (index(key)) { const value = properties(read(state))[Number(key)]; return value === undefined ? undefined : {value, configurable:true, enumerable:true, writable:false}; } return Reflect.getOwnPropertyDescriptor(target, key); },
      defineProperty(target, key, descriptor) { return index(key) || namedProperty(key) ? false : Reflect.defineProperty(target, key, descriptor); },
      deleteProperty(target, key) { return index(key) ? false : Reflect.deleteProperty(target, key); },
      preventExtensions() { return false; },
    });
    states.set(style, state); states.set(target, state); return style;
  }
  function getStyle(node) {
    let style = styles.get(node);
    if (!style) {
      style = declaration({node, raw:null, records:new Map()});
      styles.set(node,style);
    }
    return style;
  }
  function declarations(raw){
    try { return parse(raw); }
    catch(error) { if(error instanceof RangeError)return new Map(); throw error; }
  }
  // Use the same parser and quotas as element.style. Only single declaration
  // conditions and selectors recognized by the DOM query engine are supported.
  function supports(name, value) {
    if (!arguments.length) throw new TypeError('CSS.supports requires a condition');
    name = domString(name);
    const pair = arguments.length > 1;
    if (pair) value = domString(value);
    if (name.length > MAX_VALUE) return false;
    try {
      if (!pair) {
        let condition = trim(name);
        if (condition.startsWith('selector(') && condition.endsWith(')')) {
          compileSelector(condition.slice(9, -1));
          return true;
        }
        if (condition.startsWith('(') && condition.endsWith(')'))
          condition = trim(condition.slice(1, -1));
        const colon = condition.indexOf(':');
        if (colon < 1) return false;
        name = trim(condition.slice(0, colon));
        value = condition.slice(colon + 1);
      }
      const key = pair ? property(name) : cssIdentifier(name);
      const parsed = key && valueTokens(value, false);
      return !!(parsed && expand(key, parsed));
    } catch (error) {
      if (error instanceof RangeError || error instanceof DOMException) return false;
      throw error;
    }
  }
  function escape(value) {
    if (!arguments.length) throw new TypeError('CSS.escape requires an identifier');
    const text = domString(value);
    quota(text, MAX_TEXT, 'CSS identifier');
    let result = '';
    for (let i = 0; i < text.length; i++) {
      const code = text.charCodeAt(i);
      const digit = code >= 48 && code <= 57;
      if (code === 0) result += '\uFFFD';
      else if (code < 32 || code === 127 || (digit && (i === 0 || (i === 1 && text[0] === '-'))))
        result += '\\' + code.toString(16) + ' ';
      else if (code >= 128 || digit || code === 95 || (code === 45 && text.length > 1)
               || (code >= 65 && code <= 90) || (code >= 97 && code <= 122))
        result += text[i];
      else result += '\\' + text[i];
    }
    return result;
  }
  const CSS = {escape, supports};
  Object.defineProperty(CSS, Symbol.toStringTag, {value:'CSS', configurable:true});
  return {getStyle,CSSStyleDeclaration,computed:(compute,lookup)=>declaration({compute,lookup}),declarations,CSS};
})
