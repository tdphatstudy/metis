((DOMException, attribute, defined, states, isElement, nodes, elements, anchor, beside, hollow, version) => {
  'use strict';
  const lower = text => text.replace(/[A-Z]/g, c => c.toLowerCase());
  const space = c => c !== undefined && /[\t\n\f\r ]/.test(c);
  const nameStart = c => c !== undefined && /[A-Za-z_\u0080-\uFFFF]/.test(c);
  const nameChar = c => nameStart(c) || (c !== undefined && /[0-9-]/.test(c));
  const words = text => text.split(/[\t\n\f\r ]+/).filter(Boolean);
  const apply=Reflect.apply, indexOf=String.prototype.indexOf, charCodeAt=String.prototype.charCodeAt;
  function wordBoundary(text,index) {
    const code=apply(charCodeAt,text,[index]);
    return code===32 || code===9 || code===10 || code===12 || code===13;
  }
  function hasWord(text,word) {
    if(!text || !word)return false;
    let start=0;
    for(;;) {
      start=apply(indexOf,text,[word,start]);
      if(start<0)return false;
      const end=start+word.length;
      if((start===0 || wordBoundary(text,start-1)) &&
         (end===text.length || wordBoundary(text,end)))return true;
      start=end;
    }
  }
  const syntax = () => { throw new DOMException('Invalid selector', 'SyntaxError'); };
  const unsupported = feature => { throw new DOMException('Selector feature unsupported: ' + feature, 'NotSupportedError'); };
  // Nothing is pointed at or held in a terminal, so a selector that needs it finds nothing.
  const impossible = ['hover', 'active', 'visited', 'fullscreen', 'autofill'];
  const never = complex => complex.parts.some(part => part.tests.some(test => test.never));
  const cache = new Map(), sources = new Map(), places = new WeakMap();
  // HTML's value-matching list; explicit i/s flags override these defaults.
  const insensitive = new Set(('accept accept-charset align alink axis bgcolor charset checked clear codetype color compact declare defer dir direction disabled enctype face frame hreflang http-equiv lang language link media method multiple nohref noresize noshade nowrap readonly rel rev rules scope scrolling selected shape target text type valign valuetype vlink').split(' '));

  function preprocess(text) {
    return Array.from(text, c => c === '\0' || (c.charCodeAt(0) >= 0xD800 && c.charCodeAt(0) <= 0xDFFF && c.length === 1) ? '\uFFFD' : c).join('').replace(/\r\n?|\f/g, '\n');
  }
  class Parser {
    constructor(source, budget, depth = 0) {
      if (depth > 16) throw new RangeError('Selector nesting limit');
      this.source = source; this.i = 0; this.budget = budget; this.depth = depth;
    }
    charge() { if (++this.budget.tokens > 1024) throw new RangeError('Selector complexity limit'); }
    comments() {
      while (this.source.slice(this.i, this.i + 2) === '/*') {
        const end = this.source.indexOf('*/', this.i + 2);
        this.i = end < 0 ? this.source.length : end + 2;
      }
    }
    whitespace() {
      let found = false;
      for (;;) {
        this.comments();
        if (!space(this.source[this.i])) return found;
        found = true; this.i++;
      }
    }
    escape(string = false) {
      this.i++;
      if (this.i >= this.source.length) syntax();
      const c = this.source[this.i];
      if (c === '\n') { if (!string) syntax(); this.i++; return ''; }
      if (/[0-9a-fA-F]/.test(c)) {
        let digits = '';
        while (digits.length < 6 && this.i < this.source.length && /[0-9a-fA-F]/.test(this.source[this.i])) digits += this.source[this.i++];
        if (space(this.source[this.i])) this.i++;
        const value = parseInt(digits, 16);
        return value === 0 || value > 0x10FFFF || (value >= 0xD800 && value <= 0xDFFF) ? '\uFFFD' : String.fromCodePoint(value);
      }
      this.i++; return c;
    }
    startsName() {
      const c = this.source[this.i], next = this.source[this.i + 1];
      return nameStart(c) || c === '\\' || (c === '-' && (nameStart(next) || next === '-' || next === '\\'));
    }
    identifier() {
      if (!this.startsName()) syntax();
      let value = '';
      while (this.i < this.source.length) {
        const c = this.source[this.i];
        if (c === '\\') value += this.escape();
        else if (nameChar(c)) { value += c; this.i++; }
        else break;
      }
      return value;
    }
    string() {
      const quote = this.source[this.i++]; let value = '';
      while (this.i < this.source.length) {
        const c = this.source[this.i];
        if (c === quote) { this.i++; return value; }
        if (c === '\n') syntax();
        if (c === '\\') value += this.escape(true);
        else { value += c; this.i++; }
      }
      syntax();
    }
    attribute() {
      this.i++; this.whitespace();
      if (this.source[this.i] === '|' || this.source[this.i] === '*') unsupported('attribute namespaces');
      const name = lower(this.identifier()); this.whitespace();
      if (this.source[this.i] === ']') { this.i++; return {match: node => attribute(node,name)!==null}; }
      let operator = this.source[this.i++];
      if (operator !== '=') {
        if (!['~','|','^','$','*'].includes(operator) || this.source[this.i++] !== '=') syntax();
        operator += '=';
      }
      this.whitespace();
      const c = this.source[this.i];
      let value = c === '"' || c === "'" ? this.string() : this.identifier();
      this.whitespace(); let flag = null;
      if (this.source[this.i] !== ']') {
        flag = lower(this.identifier());
        if (flag !== 'i' && flag !== 's') syntax();
        this.whitespace();
      }
      if (this.source[this.i++] !== ']') syntax();
      const fold = flag === 'i' || (flag === null && insensitive.has(name));
      if (fold) value = lower(value);
      return {match: node => {
        let actual = attribute(node,name);
        if (actual === null) return false;
        if (fold) actual = lower(actual);
        switch (operator) {
          case '=': return actual === value;
          case '~=': return !/[\t\n\f\r ]/.test(value) && hasWord(actual,value);
          case '|=': return actual === value || actual.startsWith(value + '-');
          case '^=': return value !== '' && actual.startsWith(value);
          case '$=': return value !== '' && actual.endsWith(value);
          case '*=': return value !== '' && actual.includes(value);
        }
        return false;
      }};
    }
    arguments() {
      this.i++; const start = this.i; let level = 1, quote = null;
      while (this.i < this.source.length) {
        const c = this.source[this.i];
        if (c === '\\') { this.escape(quote !== null); continue; }
        if (quote) { if (c === quote) quote = null; else if (c === '\n') syntax(); this.i++; continue; }
        if (c === '"' || c === "'") { quote = c; this.i++; continue; }
        if (this.source.slice(this.i, this.i + 2) === '/*') { this.comments(); continue; }
        if (c === '(' && ++level > 16) throw new RangeError('Selector nesting limit');
        if (c === ')' && --level === 0) { const value = this.source.slice(start, this.i); this.i++; return value; }
        this.i++;
      }
      syntax();
    }
    logical(source, forgiving) {
      const parsed = []; const splitter = new Parser(source, this.budget, this.depth + 1);
      let start = 0, level = 0, quote = null;
      for (let i = 0; i <= source.length; i++) {
        const c = source[i];
        if (c === '\\') { splitter.i = i; splitter.escape(quote !== null); i = splitter.i - 1; continue; }
        if (quote) { if (c === quote) quote = null; continue; }
        if (c === '"' || c === "'") { quote = c; continue; }
        if (source.slice(i, i + 2) === '/*') { splitter.i = i; splitter.comments(); i = splitter.i - 1; continue; }
        if (c === '(' || c === '[') level++;
        if (c === ')' || c === ']') level--;
        if ((c === ',' && level === 0) || i === source.length) {
          try { parsed.push(...new Parser(source.slice(start, i), this.budget, this.depth + 1).list()); }
          catch (error) { if (!forgiving || !(error instanceof DOMException) || error.name !== 'SyntaxError') throw error; }
          start = i + 1;
        }
      }
      return parsed;
    }
    nth(name, source) {
      let filter = null;
      const of = /[\t\n\f\r ]+of[\t\n\f\r ]+/i.exec(source);
      if (of) {
        if (name.endsWith('of-type')) syntax();
        filter = this.logical(source.slice(of.index + of[0].length), false);
        source = source.slice(0, of.index);
      }
      source = lower(source.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '')); let a = 0n, b = 0n;
      if (source === 'odd') { a = 2n; b = 1n; }
      else if (source === 'even') a = 2n;
      else if (/^[+-]?\d+$/.test(source)) b = BigInt(source);
      else {
        const formula = /^([+-]?\d*)n(?:[\t\n\f\r ]*([+-])[\t\n\f\r ]*(\d+))?$/.exec(source);
        if (!formula) syntax();
        a = formula[1] === '' || formula[1] === '+' ? 1n : formula[1] === '-' ? -1n : BigInt(formula[1]);
        if (formula[3]) b = BigInt(formula[2] + formula[3]);
      }
      const id = ++this.budget.positions, type = name.endsWith('of-type'), last = name.startsWith('nth-last');
      return {late: 1, match: (node, scope, state) => {
        beside(node);
        const parent = node.parentNode || node;
        let positions;
        if (filter) {
          positions = (state.positions ??= new WeakMap()).get(parent);
          if (!positions) { positions = new Map(); state.positions.set(parent, positions); }
        } else {
          // Places among all siblings are the same for every selector until the tree changes.
          const now = version();
          let known = places.get(parent);
          if (known?.version !== now) places.set(parent, known = {version: now, positions: new Map()});
          positions = known.positions;
        }
        const key = filter ? id : type ? node.tag : '';
        let group = positions.get(key);
        if (!group) {
          const siblings = node.parentNode ? elements(node.parentNode) : [node];
          const selected = siblings.filter(sibling => (!type || sibling.tag === node.tag) && (!filter || matchList(sibling, filter, scope, state)));
          group = {indices: new Map(selected.map((sibling, index) => [sibling, index + 1])), length: selected.length};
          positions.set(key, group);
        }
        let index = group.indices.get(node);
        if (index === undefined) return false;
        if (last) index = group.length - index + 1;
        const difference = BigInt(index) - b;
        return a === 0n ? difference === 0n : difference % a === 0n && difference / a >= 0n;
      }};
    }
    pseudo() {
      this.i++;
      if (this.source[this.i] === ':') unsupported('pseudo-elements');
      const name = lower(this.identifier());
      if (this.source[this.i] === '(') {
        const source = this.arguments();
        if (['not','is','where'].includes(name)) {
          const list = this.logical(source, name !== 'not');
          return {late: Math.max(0, ...list.map(complex => Math.max(...complex.parts.map(part => part.tests.at(-1).late ?? 0)))), virtual: name !== 'not', never: name !== 'not' && list.every(never), match: (node, scope, state) => name === 'not' ? !matchList(node, list, scope, state) : matchList(node, list, scope, state)};
        }
        if (['nth-child','nth-last-child','nth-of-type','nth-last-of-type'].includes(name)) return this.nth(name, source);
        if (name === 'has') return this.has(source);
        if (['lang','dir','host','host-context','state','nth-col','nth-last-col'].includes(name)) unsupported(':' + name + '()');
        syntax();
      }
      if (name === 'scope') return {virtual: true, match: (node, scope) => node === scope};
      if (name === 'defined') return {match: node => defined(node)};
      if (name === 'root') return {match: node => node.parentNode?.nodeType === 9};
      // Keep interoperable :empty behavior: nonempty text, including whitespace,
      // affects emptiness, while comments and processing instructions do not.
      if (name === 'empty') return {match: node => hollow(node) || !nodes(node).some(child => child.nodeType === 1 || ((child.nodeType === 3 || child.nodeType === 4) && child.text.length > 0))};
      if (['first-child','last-child','only-child','first-of-type','last-of-type','only-of-type'].includes(name)) {
        const type = name.endsWith('of-type');
        const first = !name.startsWith('last'), last = !name.startsWith('first');
        // The outermost sibling that counts is this one.
        const outermost = (node, siblings, step) => {
          for (let i = step > 0 ? 0 : siblings.length - 1; i >= 0 && i < siblings.length; i += step)
            if (siblings[i] === node) return true;
            else if (isElement(siblings[i]) && (!type || siblings[i].tag === node.tag)) return false;
          return false;
        };
        return {late: 1, match: node => {
          beside(node);
          const parent = node.parentNode;
          if (!parent) return true;
          const siblings = nodes(parent);
          return (!first || outermost(node, siblings, 1)) && (!last || outermost(node, siblings, -1));
        }};
      }
      if (Object.hasOwn(states,name)) return {match: states[name], never: impossible.includes(name)};
      if (['has','lang','dir','host','valid','invalid','user-valid','user-invalid','in-range','out-of-range','read-only','read-write','default','playing','paused'].includes(name)) unsupported(':' + name);
      syntax();
    }
    compound() {
      const tests = []; this.comments();
      if (this.source[this.i] === '*') { this.i++; tests.push({match: () => true}); }
      else if (this.startsName()) {
        const name=this.identifier(),folded=lower(name);
        tests.push({match:name===folded?node=>node.tag===name:node=>node.namespaceURI==='http://www.w3.org/1999/xhtml' && node.ownerDocument?.contentType==='text/html'?node.tag===folded:node.tag===name});
      }
      if (this.source[this.i] === '|') unsupported('type namespaces');
      for (;;) {
        this.comments(); const c = this.source[this.i];
        if (c === '#' || c === '.') {
          this.i++; const value = this.identifier();
          const validClass = !/[\t\n\f\r ]/.test(value);
          tests.push({match: c === '#' ? node => attribute(node,'id') === value : node => validClass && hasWord(attribute(node,'class'),value)});
        } else if (c === '[') tests.push(this.attribute());
        else if (c === ':') tests.push(this.pseudo());
        else break;
        this.charge();
      }
      if (!tests.length) syntax();
      this.charge();
      // What looks at the siblings of an element, or through the tree below it, comes last.
      const early = tests.filter(test => !test.late);
      const ordered = [...early, ...tests.filter(test => test.late).sort((a, b) => a.late - b.late)];
      ordered.early = early.length;
      return ordered;
    }
    // `:has(> a, + b)`: a selector that starts from the element itself.
    has(source) {
      if (this.budget.inside) syntax();
      this.budget.inside = true;
      let list;
      try { list = new Parser(source, this.budget, this.depth + 1).list(true); }
      finally { this.budget.inside = false; }
      if (list.every(never)) return {never: true, match: () => false};
      const id = ++this.budget.positions;
      return {late: 2, match: (node, scope, state) => {
        let known = (state.has ??= new WeakMap()).get(node);
        if (!known) { known = new Map(); state.has.set(node, known); }
        let found = known.get(id);
        if (found === undefined) {
          let witness = null;
          for (let i = 0; i < list.length && !witness; i++) witness = leads(node, list[i], scope);
          anchor(node, list, witness, scope);
          known.set(id, found = !!witness);
        }
        return found;
      }};
    }
    list(relative = false) {
      const list = []; this.whitespace();
      for (;;) {
        const parts = [];
        if (relative) {
          let relation = ' ';
          if ('>+~'.includes(this.source[this.i] ?? ' ')) { relation = this.source[this.i++]; this.whitespace(); }
          parts.push({tests: Object.assign([{virtual: true, match: (node, scope, state) => node === state.anchor}], {early: 1}), relation: null}, {tests: this.compound(), relation});
        } else parts.push({tests: this.compound(), relation: null});
        for (;;) {
          const separated = this.whitespace(), c = this.source[this.i];
          if (c === undefined || c === ',') break;
          let relation = ' ';
          if (c === '>' || c === '+' || c === '~') { relation = c; this.i++; this.whitespace(); }
          else if (!separated) syntax();
          parts.push({tests: this.compound(), relation});
        }
        list.push({id: ++this.budget.complexes, parts});
        if (this.i === this.source.length) return list;
        if (this.source[this.i++] !== ',') syntax();
        this.whitespace();
      }
    }
  }
  function matchSome(node, tests, from, to, scope, state) {
    for (let i = from; i < to; i++) if (!tests[i].match(node, scope, state)) return false;
    return true;
  }
  function matchComplex(node, complex, index, scope, state) {
    if (!node) return false;
    const part = complex.parts[index];
    if (!isElement(node) && !(node === scope && node.nodeType === 11 && part.tests.every(test => test.virtual))) return false;
    const {tests} = part, {early} = tests;
    // Most candidates already fail here; only the ones that go on to walk the tree are remembered.
    if (!matchSome(node, tests, 0, early, scope, state)) return false;
    if (index === 0) return matchSome(node, tests, early, tests.length, scope, state);
    let memo = (state.memo ??= new WeakMap()).get(node);
    const key = complex.id * 4096 + index;
    if (memo?.has(key)) return memo.get(key);
    let result = true;
    if (part.relation === '+' || part.relation === '~') beside(node);
    {
      if (part.relation === '>') result = matchComplex(node.parentNode, complex, index - 1, scope, state);
      else if (part.relation === '+') result = matchComplex(node.previousElementSibling, complex, index - 1, scope, state);
      else {
        let previous = part.relation === '~' ? node.previousElementSibling : node.parentNode;
        result = false;
        while (previous) {
          if (matchComplex(previous, complex, index - 1, scope, state)) { result = true; break; }
          previous = part.relation === '~' ? previous.previousElementSibling : previous.parentNode;
        }
      }
    }
    result &&= matchSome(node, tests, early, tests.length, scope, state);
    if (!memo) { memo = new Map(); state.memo.set(node, memo); }
    memo.set(key, result); return result;
  }
  // The first of these elements, or of what is in them, that completes a selector starting at
  // `state.anchor`.
  function search(first, complex, scope, state) {
    const last = complex.parts.length - 1, pending = [...first].reverse();
    while (pending.length) {
      const node = pending.pop();
      if (matchComplex(node, complex, last, scope, state)) return node;
      const children = elements(node);
      for (let i = children.length - 1; i >= 0; i--) pending.push(children[i]);
    }
    return null;
  }
  // The element below `anchor`, or after it, that completes a selector starting there.
  function leads(anchor, complex, scope) {
    const state = {memo: null, positions: null, anchor}, relation = complex.parts[1].relation;
    if (relation !== '+' && relation !== '~') return search(elements(anchor), complex, scope, state);
    for (let next = anchor.nextElementSibling; next; next = next.nextElementSibling) {
      const found = search([next], complex, scope, state);
      if (found) return found;
    }
    return null;
  }
  // The same, looking only at `changed` and what is in it.
  function leadsWithin(anchor, list, changed, scope) {
    const state = {memo: null, positions: null, anchor}, first = changed === anchor ? elements(changed) : [changed];
    return list.some(complex => search(first, complex, scope, state));
  }
  function matchList(node, list, scope, state) {
    for (let i = 0; i < list.length; i++) if (matchComplex(node, list[i], list[i].parts.length - 1, scope, state)) return true;
    return false;
  }
  // In CSS the end of the text closes whatever is still open: `[class^="a"` is a selector.
  function close(source) {
    let open = '', quote = '';
    for (let i = 0; i < source.length; i++) {
      const c = source[i];
      if (c === '\\') { if (++i === source.length) return source; }
      else if (quote) { if (c === quote) quote = ''; }
      else if (c === '"' || c === "'") quote = c;
      else if (c === '[' || c === '(') open = (c === '[' ? ']' : ')') + open;
      else if (c === ']' || c === ')') { if (open[0] !== c) return source; open = open.slice(1); }
      if (open.length > 64) return source;
    }
    return source + quote + open;
  }
  function compile(text) {
    if (typeof text === 'symbol') throw new TypeError('Cannot convert a Symbol to DOMString');
    text = String(text);
    if (text.length > 16384) throw new RangeError('Selector length limit');
    let source = sources.get(text);
    if (source === undefined) {
      source = preprocess(text);
      if (sources.size >= 256) sources.delete(sources.keys().next().value);
      sources.set(text, source);
    }
    let list = cache.get(source);
    if (!list) {
      const parse = text => new Parser(text, {tokens: 0, positions: 0, complexes: 0}).list();
      try {
        try { list = parse(source); }
        catch (error) {
          const closed = close(source);
          if (closed === source) throw error;
          list = parse(closed);
        }
      } catch (error) {
        if (error instanceof DOMException && error.name === 'SyntaxError') throw new DOMException('Invalid selector: ' + source.slice(0, 96), 'SyntaxError');
        throw error;
      }
      if (cache.size >= 256) cache.delete(cache.keys().next().value);
      cache.set(source, list);
    }
    if (list.every(never)) return () => () => false;
    return scope => {
      const state = {memo: null, positions: null};
      return node => matchList(node, list, scope, state);
    };
  }
  return {compile, hasWord, leadsWithin, lower, words};
})
